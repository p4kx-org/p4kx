[CmdletBinding()]
param(
    [Parameter(Mandatory)][string[]]$Packages,
    [switch]$IncludeRecommended
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$sources = @(
    '-o', 'Dir::Etc::SourceList=/etc/apt/sources.list.d/ubuntu.sources'
    '-o', 'Dir::Etc::SourceParts=-'
)
$maximumRefreshAttempts = 3
$retryDelaySeconds = 5
for ($attempt = 1; $attempt -le $maximumRefreshAttempts; $attempt++) {
    sudo apt-get @sources update --no-list-cleanup
    $refreshExit = $LASTEXITCODE
    if ($refreshExit -eq 0) { break }
    if ($attempt -eq $maximumRefreshAttempts) {
        throw "Ubuntu APT index refresh failed after $maximumRefreshAttempts attempts with exit $refreshExit."
    }
    Write-Warning "Ubuntu APT index refresh attempt $attempt failed with exit $refreshExit. Retrying."
    Start-Sleep -Seconds ($retryDelaySeconds * $attempt)
}

$installOptions = @('--yes')
if (!$IncludeRecommended) { $installOptions += '--no-install-recommends' }
sudo apt-get @sources install @installOptions @Packages
if ($LASTEXITCODE -ne 0) { throw "Ubuntu package installation failed with exit $LASTEXITCODE." }
