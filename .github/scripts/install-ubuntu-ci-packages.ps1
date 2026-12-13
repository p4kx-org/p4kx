[CmdletBinding()]
param(
    [Parameter(Mandatory)][string[]]$Packages,
    [switch]$IncludeRecommended,
    [switch]$IncludeSourceIndexes
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$sourceList = '/etc/apt/sources.list.d/ubuntu.sources'

function Enable-UbuntuSourceIndexes {
    param([string]$Path)

    $original = Get-Content -LiteralPath $Path -Raw
    # Match one field line without consuming the blank line between deb822 stanzas.
    $field = '(?m)^Types:[ \t]*(?<types>[^\r\n]*?)[ \t]*(?=\r?$)'
    $entries = [regex]::Matches($original, $field)
    if (!$entries.Count) { throw 'Missing Types field in the native Ubuntu sources.' }
    foreach ($entry in $entries) {
        if ($entry.Groups['types'].Value -cnotmatch '^deb(?:[ \t]+deb-src)?$|^deb-src[ \t]+deb$') {
            throw 'Each Ubuntu runner stanza must list deb with optional deb-src in Types.'
        }
    }
    $updated = [regex]::Replace($original, '(?m)^Types:[ \t]*deb[ \t]*(?=\r?$)', 'Types: deb deb-src')
    if ($original -ceq $updated) { return }
    $temporary = Join-Path $env:RUNNER_TEMP 'p4kx-ubuntu.sources'
    Set-Content -LiteralPath $temporary -Value $updated -NoNewline -Encoding utf8NoBOM
    sudo install --mode=0644 $temporary $Path
    if ($LASTEXITCODE -ne 0) { throw "Ubuntu source configuration failed with exit $LASTEXITCODE." }
}

if ($IncludeSourceIndexes) {
    Write-Host 'Enabling Ubuntu source indexes for the native package build.'
    Enable-UbuntuSourceIndexes $sourceList
}
$options = @(
    '-o', "Dir::Etc::SourceList=$sourceList"
    '-o', 'Dir::Etc::SourceParts=-'
    '-o', 'Acquire::Retries=2'
    '-o', 'Acquire::http::Timeout=30'
    '-o', 'Acquire::https::Timeout=30'
)
$maximumRefreshAttempts = 3
$retryDelaySeconds = 15
for ($attempt = 1; $attempt -le $maximumRefreshAttempts; $attempt++) {
    Write-Host "Ubuntu APT index refresh $attempt/$maximumRefreshAttempts started."
    sudo apt-get @options update --error-on=any --no-list-cleanup
    $refreshExit = $LASTEXITCODE
    if ($refreshExit -eq 0) {
        Write-Host "Ubuntu APT index refresh $attempt/$maximumRefreshAttempts succeeded."
        break
    }
    if ($attempt -eq $maximumRefreshAttempts) {
        throw "Ubuntu APT index refresh failed after $maximumRefreshAttempts attempts with exit $refreshExit."
    }
    $delay = $retryDelaySeconds * $attempt
    Write-Warning "Ubuntu APT index refresh $attempt/$maximumRefreshAttempts failed with exit $refreshExit. Retrying in $delay seconds."
    Start-Sleep -Seconds $delay
}

$installOptions = @('--yes')
if (!$IncludeRecommended) { $installOptions += '--no-install-recommends' }
Write-Host "Ubuntu APT install starting for $($Packages.Count) requested packages."
sudo apt-get @options install @installOptions @Packages
if ($LASTEXITCODE -ne 0) { throw "Ubuntu package installation failed with exit $LASTEXITCODE." }
Write-Host 'Ubuntu APT install succeeded.'
