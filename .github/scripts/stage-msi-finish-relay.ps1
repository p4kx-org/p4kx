param(
    [Parameter(Mandatory)][string]$TaskDirectory,
    [switch]$SynchronousTrace
)

$ErrorActionPreference = 'Stop'
$source = Join-Path $PSScriptRoot '../actions/msi-finish-relay'
$relay = Join-Path $TaskDirectory 'finish-relay'
$null = New-Item -ItemType Directory -Path $relay
$files = @('package.json','package-lock.json')
if ($SynchronousTrace) {
    Copy-Item -LiteralPath (Join-Path $source '../msi-sync-trace/publisher.mjs') -Destination $relay
} else {
    $files += @('relay.mjs','lifecycle-activity.mjs','activity-relay.mjs','msi-engine-activity.mjs',
        'msi-native-client-activity.mjs','msi-native-client-probe.ps1')
}
foreach ($file in $files) {
    Copy-Item -LiteralPath (Join-Path $source $file) -Destination $relay
}
npm ci --prefix $relay --ignore-scripts --no-audit --no-fund
if ($LASTEXITCODE -ne 0) { throw 'Finish evidence relay dependencies could not be staged.' }
