$ErrorActionPreference = 'Stop'

function Invoke-P4kxMacDmgTool {
    param(
        [Parameter(Mandatory)][string[]]$Arguments,
        [Parameter(Mandatory)][string]$RetryError,
        [int[]]$RetryDelays = @(0, 500, 1000),
        [string]$RetryPrelude,
        [scriptblock]$BeforeRetry
    )

    $PSNativeCommandUseErrorActionPreference = $false
    $tool = '/usr/bin/hdiutil'
    for ($index = 0; $index -lt $retryDelays.Count; $index++) {
        $delay = $retryDelays[$index]
        if ($delay -gt 0) {
            Start-Sleep -Milliseconds $delay
            if ($null -ne $BeforeRetry) { & $BeforeRetry }
        }

        $output = @(& $tool @Arguments 2>&1)
        $exitCode = $LASTEXITCODE
        $output | Out-Host
        if ($exitCode -eq 0) { return }

        $lastLine = if ($output.Count -gt 0) { $output[-1] }
        if ($exitCode -ne 1 -or $lastLine -isnot [Management.Automation.ErrorRecord] -or
            [string]$lastLine -cne $RetryError -or $index -eq $retryDelays.Count - 1) {
            throw "macOS tool '$tool' failed with exit $exitCode."
        }
        if ($RetryPrelude) {
            $errors = @($output | Where-Object { $_ -is [Management.Automation.ErrorRecord] })
            if ($errors.Count -gt 2 -or ($errors.Count -eq 2 -and [string]$errors[0] -cne $RetryPrelude)) {
                throw "macOS tool '$tool' failed with exit $exitCode."
            }
        }
    }
}

function New-P4kxMacDmgImage {
    param(
        [Parameter(Mandatory)][string]$ImageRoot,
        [Parameter(Mandatory)][string]$TaskDirectory,
        [Parameter(Mandatory)][string]$Dmg
    )

    $unsigned = Join-Path $TaskDirectory 'unsigned.dmg'
    if ([IO.Path]::Exists($unsigned)) { throw 'Refusing to overwrite an existing unsigned DMG.' }
    $payload = Get-ChildItem -LiteralPath $ImageRoot -File -Force -Recurse | Measure-Object -Property Length -Sum
    $apfsOverheadMiB = 64
    $sizeMiB = [Math]::Ceiling($payload.Sum / 1MB) + $apfsOverheadMiB
    Invoke-P4kxMacDmgTool `
        -Arguments @('create', '-srcfolder', $ImageRoot, '-size', "${sizeMiB}m", '-volname', 'P4KX', '-fs', 'APFS', '-format', 'UDZO', $unsigned) `
        -RetryError 'hdiutil: create failed - Resource busy' `
        -BeforeRetry { [IO.File]::Delete($unsigned) }
    [IO.File]::Move($unsigned, $Dmg, $false)
}

function Write-P4kxMacDmgOpenFiles {
    param([Parameter(Mandatory)][string]$Dmg)

    if (!$IsMacOS) { return }
    $PSNativeCommandUseErrorActionPreference = $false
    try {
        $records = @(& /usr/sbin/lsof -nP -Fpc -- $Dmg 2>&1)
        $status = $LASTEXITCODE
        $holders = @($records | Where-Object { $_ -is [string] -and $_ -cmatch '\A(p[0-9]+|c[\w. -]+)\z' })
        Write-Host "DMG open-file sample (lsof exit $status, PID and command): $($holders -join ' ')"
    } catch {
        Write-Warning "Could not sample open DMG handles: $($_.Exception.Message)"
    }
}

function Get-P4kxVerifiedMacDmgHash {
    param([Parameter(Mandatory)][string]$Dmg)

    $before = (Get-FileHash -LiteralPath $Dmg -Algorithm SHA256).Hash.ToLowerInvariant()
    $prelude = 'hdiutil: verify: unable to recognize "{0}" as a disk image. (Resource temporarily unavailable)' -f $Dmg
    $retryDelays = @(0, 500, 1000, 2000, 4000, 8000)
    Invoke-P4kxMacDmgTool -Arguments @('verify', $Dmg) `
        -RetryError 'hdiutil: verify failed - Resource temporarily unavailable' `
        -RetryPrelude $prelude -RetryDelays $retryDelays `
        -BeforeRetry { Write-P4kxMacDmgOpenFiles -Dmg $Dmg }
    $after = (Get-FileHash -LiteralPath $Dmg -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($after -cne $before) { throw 'DMG bytes changed during verification.' }
    Write-Host "hdiutil verified DMG SHA-256 $after"
    return $after
}
