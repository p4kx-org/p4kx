$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'macos-dmg-image.ps1')

function /usr/bin/hdiutil {
    $attempt = $script:fixture.attempts++
    if ($args.Count -ne 2 -or $args[0] -cne 'verify' -or $args[1] -cne $script:fixture.dmg -or
        $attempt -ge $script:fixture.responses.Count) {
        throw 'Unexpected DMG verification invocation.'
    }
    $response = $script:fixture.responses[$attempt]
    $global:LASTEXITCODE = $response.exitCode
    $response.stdout
    foreach ($line in $response.lines) {
        Write-Error -Message $line -ErrorAction Continue
    }
}

function Start-Sleep {
    param([int]$Milliseconds)
    $script:fixture.delays.Add($Milliseconds)
}

function Out-Host {
    param([Parameter(ValueFromPipeline)]$InputObject)
    process { $script:fixture.output.Add([string]$InputObject) }
}

$dmg = 'path with spaces/fixture.dmg'
$success = @{ exitCode = 0; lines = @() }
$busy = @{
    exitCode = 1
    lines = @(
        ('hdiutil: verify: unable to recognize "{0}" as a disk image. (Resource temporarily unavailable)' -f $dmg)
        'hdiutil: verify failed - Resource temporarily unavailable'
    )
}
$checksum = @{ exitCode = 1; lines = @('hdiutil: verify: checksum is INVALID') }
$otherExitWithBusy = @{ exitCode = 13; lines = $busy.lines }
$busyBeforeChecksum = @{ exitCode = 1; lines = @($busy.lines[-1], $checksum.lines[0]) }
$checksumBeforeBusy = @{ exitCode = 1; lines = @($checksum.lines[0], $busy.lines[-1]) }
$busyAtWrongPath = @{ exitCode = 1; lines = @($busy.lines[0].Replace($dmg, 'unrelated.dmg'), $busy.lines[-1]) }
$emptyFailure = @{ exitCode = 1; lines = @() }
$fakeBusy = @{ exitCode = 1; lines = @(); stdout = $busy.lines[-1] }
$cases = @(
    @{ name = 'clean'; responses = @($success); delays = @() }
    @{ name = 'transient'; responses = @($busy, $success); delays = @(500) }
    @{ name = 'transient twice'; responses = @($busy, $busy, $success); delays = @(500, 1000) }
    @{ name = 'recovers after the observed three failures'; responses = @($busy, $busy, $busy, $success); delays = @(500, 1000, 2000) }
    @{ name = 'exhausted'; responses = @($busy, $busy, $busy, $busy, $busy, $busy); delays = @(500, 1000, 2000, 4000, 8000); failure = 1 }
    @{ name = 'checksum failure'; responses = @($checksum); delays = @(); failure = 1 }
    @{ name = 'different exit'; responses = @($otherExitWithBusy); delays = @(); failure = 13 }
    @{ name = 'checksum after busy'; responses = @($busyBeforeChecksum); delays = @(); failure = 1 }
    @{ name = 'checksum before busy'; responses = @($checksumBeforeBusy); delays = @(); failure = 1 }
    @{ name = 'busy for a different file'; responses = @($busyAtWrongPath); delays = @(); failure = 1 }
    @{ name = 'other failure'; responses = @($emptyFailure); delays = @(); failure = 1 }
    @{ name = 'busy on stdout'; responses = @($fakeBusy); delays = @(); failure = 1 }
)

$originalExitCode = Get-Variable -Name LASTEXITCODE -Scope Global -ErrorAction SilentlyContinue
$hadExitCode = $null -ne $originalExitCode
$valueBeforeTest = if ($hadExitCode) { $originalExitCode.Value }
try {
    foreach ($case in $cases) {
        $script:fixture = @{
            dmg = $dmg
            responses = $case.responses
            attempts = 0
            delays = [Collections.Generic.List[int]]::new()
            output = [Collections.Generic.List[string]]::new()
        }
        $failure = $null
        try { Assert-P4kxMacDmgImage -Dmg $script:fixture.dmg }
        catch { $failure = $_ }

        if ($script:fixture.attempts -ne $case.responses.Count -or
            ($script:fixture.delays -join ',') -cne ($case.delays -join ',')) {
            throw "Wrong verification attempts or delays for $($case.name)."
        }
        $expectedOutput = $case.responses | ForEach-Object { $_.stdout; $_.lines }
        if (($script:fixture.output -join '|') -cne ($expectedOutput -join '|')) {
            throw "The verification output was lost for $($case.name)."
        }
        if ($case.failure) {
            if ($null -eq $failure -or $failure.Exception.Message -cne "macOS tool '/usr/bin/hdiutil' failed with exit $($case.failure).") {
                throw "The native verification failure was lost for $($case.name)."
            }
        } elseif ($null -ne $failure) {
            throw "Verification failed for $($case.name): $failure"
        }
    }
} finally {
    if ($hadExitCode) { $global:LASTEXITCODE = $valueBeforeTest }
    else { Remove-Variable -Name LASTEXITCODE -Scope Global }
}
'macOS DMG image verification contract passed.'
