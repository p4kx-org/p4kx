# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

<#
.SYNOPSIS
Binds manual checkpoints to the admitted packages and the native worker's actual source and inputs.
#>
function New-P4kxMsiSyncTrace {
    param([string]$Task, [string]$Diagnostics, [string]$Target)
    $admissionPath = Join-Path $Task 'comparison-inputs.json'
    $admission = Get-Content -LiteralPath $admissionPath -Raw | ConvertFrom-Json -AsHashtable
    $inputs = Get-Content -LiteralPath (Join-Path $Diagnostics 'diagnostic-inputs.json') -Raw | ConvertFrom-Json -AsHashtable
    $sources = Get-Content -LiteralPath (Join-Path $Diagnostics 'diagnostic-sources.json') -Raw | ConvertFrom-Json -AsHashtable
    foreach ($record in @($admission,$inputs,$sources)) {
        if ($record.revision -cne $env:GITHUB_SHA -or $record.run -cne $env:GITHUB_RUN_ID -or
            $record.attempt -cne $env:GITHUB_RUN_ATTEMPT -or $record.target -cne $Target) { throw 'MSI checkpoint input identity differs.' }
    }
    if ($admission.leg -cne 'synchronous' -or $inputs.role -cne 'native-msi-diagnostic-inputs' -or
        $sources.role -cne 'native-msi-diagnostic-sources') { throw 'MSI checkpoint source roles differ.' }
    $binding = [ordered]@{
        admission_sha256 = (Get-FileHash -LiteralPath $admissionPath).Hash.ToLowerInvariant()
        inventory_sha256 = $admission.manifests[$Target]
        worker_sha256 = ($sources.sources | Where-Object name -CEQ 'check-msi.ps1').sha256
        msi_sha256 = ($inputs.inputs | Where-Object role -CEQ 'Msi').sha256
        registry_fixture_sha256 = ($inputs.inputs | Where-Object role -CEQ 'RegistryFixture').sha256
    }
    foreach ($value in $binding.Values) {
        if ($value -isnot [string] -or $value -cnotmatch '^[0-9a-f]{64}\z') { throw 'MSI checkpoint lacks a unique source digest.' }
    }
    return @{directory=(Join-Path $Task 'sync-markers'); binding=$binding; target=$Target; sequence=0; failed=$false}
}

<#
.SYNOPSIS
Requires the provider's acknowledgement of this exact marker before returning.
#>
function Send-P4kxMsiSyncMarker {
    param($Trace, [string]$Phase, [ValidateSet('begin','end','error')][string]$Status,
        [ValidateRange(1,15000)][int]$TimeoutMilliseconds=15000, [int]$ClientPid=0)
    if ($Trace.failed) { throw 'The manual MSI trace stopped after its first failed confirmation.' }
    $Trace.sequence++
    $sequence = $Trace.sequence
    $identity = [ordered]@{
        schema=1; role='native-msi-sync-marker'; leg='synchronous'; revision=$env:GITHUB_SHA
        run=$env:GITHUB_RUN_ID; attempt=$env:GITHUB_RUN_ATTEMPT; target=$Trace.target
        sequence=$sequence; phase=$Phase; status=$Status; utc_ms=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); binding=$Trace.binding
        native_completion_unproven=$true; mutation_authority=$false
    }
    if ($ClientPid -gt 0) { $identity.client_pid = $ClientPid }
    $stem = Join-Path $Trace.directory ('{0:d2}' -f $sequence)
    try {
        $limit = [Math]::Min($TimeoutMilliseconds,(Get-P4kxMsiRemainingBudget $env:P4KX_MSI_WORKER_DEADLINE_UTC))
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $bytes = [Text.Encoding]::UTF8.GetBytes(($identity | ConvertTo-Json -Depth 4 -Compress))
        $digest = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()
        [IO.File]::WriteAllBytes("$stem.tmp",$bytes)
        [IO.File]::Move("$stem.tmp","$stem.request.json")
        while ($clock.ElapsedMilliseconds -lt $limit) {
            if ([IO.File]::Exists("$stem.ack.json")) {
                $ack = Get-Content -LiteralPath "$stem.ack.json" -Raw | ConvertFrom-Json -AsHashtable
                if ($ack.Count -ne 5 -or $ack.role -cne 'native-msi-sync-ack' -or ($ack.sequence -isnot [long] -and
                    $ack.sequence -isnot [int]) -or $ack.sequence -ne $sequence -or
                    $ack.request_sha256 -cne $digest -or $ack.artifact_digest -cne $digest -or
                    $ack.artifact_id -isnot [string] -or $ack.artifact_id -cnotmatch '^[1-9][0-9]{0,17}\z') {
                    throw "MSI checkpoint confirmation differs for $Phase/$Status."
                }
                if ($clock.ElapsedMilliseconds -ge $limit) { break }
                if ($Phase -ceq 'feature-noop' -and $Status -ceq 'end') {
                    try { [IO.File]::Move("$stem.ack.json","$stem.consumed.json") }
                    catch { Write-Warning 'The local no-op acknowledgement consumption marker could not be preserved.' }
                }
                return
            }
            if ([IO.File]::Exists("$stem.failed")) { throw "MSI checkpoint publication failed for $Phase/$Status." }
            Start-Sleep -Milliseconds 50
        }
        throw "MSI checkpoint confirmation timed out for $Phase/$Status."
    } catch { $Trace.failed=$true; throw }
}

<#
.SYNOPSIS
Runs the native operation after its confirmed entry marker and preserves native failures.
#>
function Invoke-P4kxMsiSyncOperation {
    param($Trace, [string]$Phase, [scriptblock]$Operation)
    Send-P4kxMsiSyncMarker $Trace $Phase begin
    try { & $Operation } catch {
        $primary = $_.Exception
        if ($Trace.failed) { throw }
        try { Send-P4kxMsiSyncMarker $Trace $Phase error } catch {
            throw [AggregateException]::new('Native operation and marker delivery failed.',[Exception[]]@($primary,$_.Exception))
        }
        throw
    }
    Send-P4kxMsiSyncMarker $Trace $Phase end
}
