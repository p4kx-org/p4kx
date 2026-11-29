$ErrorActionPreference = 'Stop'

function Assert-P4kxMacDmgImage {
    param([Parameter(Mandatory)][string]$Dmg)

    $PSNativeCommandUseErrorActionPreference = $false
    $tool = '/usr/bin/hdiutil'
    $transient = 'hdiutil: verify failed - Resource temporarily unavailable'
    $retryDelays = @(0, 500, 1000)
    for ($index = 0; $index -lt $retryDelays.Count; $index++) {
        $delay = $retryDelays[$index]
        if ($delay -gt 0) { Start-Sleep -Milliseconds $delay }

        $output = @(& $tool verify $Dmg 2>&1)
        $exitCode = $LASTEXITCODE
        $output | Out-Host
        if ($exitCode -eq 0) { return }

        $lastLine = if ($output.Count -gt 0) { $output[-1] }
        if ($exitCode -ne 1 -or $lastLine -isnot [Management.Automation.ErrorRecord] -or
            [string]$lastLine -cne $transient -or $index -eq $retryDelays.Count - 1) {
            throw "macOS tool '$tool' failed with exit $exitCode."
        }
    }
}
