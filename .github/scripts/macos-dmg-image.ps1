$ErrorActionPreference = 'Stop'

function Invoke-P4kxMacDmgTool {
    param(
        [Parameter(Mandatory)][string[]]$Arguments,
        [Parameter(Mandatory)][string]$RetryError,
        [scriptblock]$BeforeRetry
    )

    $PSNativeCommandUseErrorActionPreference = $false
    $tool = '/usr/bin/hdiutil'
    $retryDelays = @(0, 500, 1000)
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
    Invoke-P4kxMacDmgTool `
        -Arguments @('create', '-srcfolder', $ImageRoot, '-volname', 'P4KX', '-fs', 'APFS', '-format', 'UDZO', $unsigned) `
        -RetryError 'hdiutil: create failed - Resource busy' `
        -BeforeRetry { [IO.File]::Delete($unsigned) }
    [IO.File]::Move($unsigned, $Dmg, $false)
}

function Assert-P4kxMacDmgImage {
    param([Parameter(Mandatory)][string]$Dmg)

    Invoke-P4kxMacDmgTool -Arguments @('verify', $Dmg) `
        -RetryError 'hdiutil: verify failed - Resource temporarily unavailable'
}
