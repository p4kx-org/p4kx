param([ValidateSet('windows', 'linux', 'macos')][string]$Os)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')
$contract = Get-P4kxPlatformContract
$include = @(foreach ($row in $contract.targets) {
    if ($Os -and $row.os -ne $Os) { continue }
    $count = switch ($row.target) {
        'x86_64-pc-windows-msvc' { 4 }
        'aarch64-apple-darwin' { 1 }
        default { 2 }
    }
    [ordered]@{
        target = $row.target
        runner = $row.runner
        os = $row.os
        arch = $row.arch
        partitions = @(1..$count)
        count = $count
    }
})
$matrix = @{ include = $include } | ConvertTo-Json -Depth 8 -Compress
if ($env:GITHUB_OUTPUT) {
    $outputs = @("matrix=$matrix")
    if (-not $Os -or $Os -eq 'macos') {
        $macos = @{ include = @($include | Where-Object os -CEQ 'macos') } | ConvertTo-Json -Depth 8 -Compress
        $outputs += "macos-matrix=$macos"
    }
    if (-not $Os) {
        $nonMacos = @{ include = @($include | Where-Object os -CNE 'macos') } | ConvertTo-Json -Depth 8 -Compress
        $outputs += "non-macos-matrix=$nonMacos"
    }
    $outputs | Add-Content -LiteralPath $env:GITHUB_OUTPUT -Encoding utf8NoBOM
}
$matrix
