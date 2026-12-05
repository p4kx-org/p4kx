# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param(
    [Parameter(Mandatory)][string]$Directory,
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$Target
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')
$work = Join-Path $Directory 'macos-merge'
$null = New-Item -ItemType Directory -Path $work
$name = "P4KX-$Version-$Target-runtime.json"
$dmg = Get-P4kxAssetName -Target $Target -Version $Version -Package dmg
Copy-Item -LiteralPath (Join-Path $Directory $dmg) -Destination $work
$minimum = Get-Content -LiteralPath (Join-Path $Directory $name) -Raw | ConvertFrom-Json -NoEnumerate
$package = $minimum.package_smokes[0]
$current = $package.current_hosted_smoke
$package.PSObject.Properties.Remove('current_hosted_smoke')
$merge = Join-Path $PSScriptRoot 'merge-macos-package-runtime.ps1'
$arguments = @{ Target=$Target; Version=$Version; AssetDirectory=$work; EvidenceDirectory=$work }
$inputs = @{ minimum=$minimum; current=$current }
$prior = @{}
foreach ($key in 'GITHUB_SHA','GITHUB_SERVER_URL','GITHUB_REPOSITORY','GITHUB_RUN_ID') {
    $prior[$key] = [Environment]::GetEnvironmentVariable($key)
}
try {
    $env:GITHUB_SHA = $minimum.revision
    $env:GITHUB_SERVER_URL = 'https://github.com'
    $env:GITHUB_REPOSITORY = 'p4kx-org/p4kx'
    $env:GITHUB_RUN_ID = $minimum.workflow_run.Split('/')[-1]
    foreach ($role in $inputs.Keys) {
        ConvertTo-Json -InputObject $inputs[$role] -Depth 32 |
            Set-Content -LiteralPath (Join-Path $work "$role.json") -Encoding utf8NoBOM
    }
    & $merge @arguments
    $output = Join-Path $work $name
    $digest = (Get-FileHash -LiteralPath $output).Hash
    foreach ($role in $inputs.Keys) {
        $path = Join-Path $work "$role.json"
        $original = Get-Content -LiteralPath $path -Raw
        "[$original]" | Set-Content -LiteralPath $path -Encoding utf8NoBOM
        $expected = if ($role -ceq 'minimum') { 'version or scope' } else { 'current macOS hosted package smoke is required' }
        $rejected = $false
        try { & $merge @arguments } catch {
            if ($_.Exception.Message -cnotmatch $expected) { throw }
            $rejected = $true
        }
        if (!$rejected -or (Get-FileHash -LiteralPath $output).Hash -cne $digest) {
            throw "An array around the $role receipt must fail before replacing the merged file."
        }
        $original | Set-Content -LiteralPath $path -Encoding utf8NoBOM -NoNewline
    }
} finally {
    foreach ($key in $prior.Keys) { [Environment]::SetEnvironmentVariable($key, $prior[$key]) }
}
