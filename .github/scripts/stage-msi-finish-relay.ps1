param(
    [Parameter(Mandatory)][string]$TaskDirectory
)

$ErrorActionPreference = 'Stop'
$source = Join-Path $PSScriptRoot '../actions/msi-finish-relay'
$relay = Join-Path $TaskDirectory 'finish-relay'
$null = New-Item -ItemType Directory -Path $relay
foreach ($file in @('package.json','package-lock.json','relay.mjs','lifecycle-activity.mjs','activity-relay.mjs',
    'msi-engine-activity.mjs','msi-native-client-activity.mjs','msi-native-client-probe.ps1')) {
    Copy-Item -LiteralPath (Join-Path $source $file) -Destination $relay
}
npm ci --prefix $relay --ignore-scripts --no-audit --no-fund
if ($LASTEXITCODE -ne 0) { throw 'Finish evidence relay dependencies could not be staged.' }
