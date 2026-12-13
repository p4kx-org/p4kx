$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')
$contract = Get-P4kxPlatformContract
$source = $contract | ConvertTo-Json -Depth 10

foreach ($mutation in @(
    { param($c) $c.targets = @($c.targets | Select-Object -Skip 1) },
    { param($c) $c.targets[1] = $c.targets[0] },
    { param($c) $c.targets[0].target = 'aarch64-unknown-linux-gnu' },
    { param($c) $c.targets[0].packages = @('msi', 'deb') },
    { param($c) $c.packages.msi = '../outside.msi' },
    { param($c) $c.version = 2 },
    { param($c) $c.packages.dmg = '.MSI' },
    { param($c) ($c.targets | Where-Object os -CEQ 'macos').mach_cpu_type = 0x01000007 },
    { param($c) ($c.targets | Where-Object os -CEQ 'macos').deployment_target = '14.0' },
    { param($c) ($c.targets | Where-Object os -CEQ 'macos').runner_os = 'Darwin' },
    { param($c) ($c.targets | Where-Object os -CEQ 'macos').packages = @('tar-gz') }
)) {
    $changed = $source | ConvertFrom-Json
    & $mutation $changed
    $rejected = $false
    try { ConvertFrom-P4kxPlatformContract -Json ($changed | ConvertTo-Json -Depth 10) | Out-Null } catch { $rejected = $true }
    if (-not $rejected) { throw 'Invalid platform contract was accepted.' }
}

$expected = @{
    'x86_64-pc-windows-msvc' = 'windows-x86_64'
    'aarch64-pc-windows-msvc' = 'windows-aarch64'
    'x86_64-unknown-linux-gnu' = 'linux-x86_64'
    'aarch64-unknown-linux-gnu' = 'linux-aarch64'
    'aarch64-apple-darwin' = 'macos-aarch64'
}
$names = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::Ordinal)
foreach ($row in $contract.targets) {
    $prefix = "P4KX-0.5.2-$($expected[$row.target])"
    foreach ($package in $row.packages) {
        $name = Get-P4kxAssetName -Target $row.target -Version '0.5.2' -Package $package
        if ($name -cne "$prefix$($contract.packages.$package)" -or !$names.Add($name)) {
            throw "Unexpected or duplicate package '$name'."
        }
    }
}
if ($names.Count -ne 13) { throw 'Required native package matrix is incomplete.' }
$macos = & (Join-Path $PSScriptRoot 'read-platform-matrix.ps1') -Os macos | ConvertFrom-Json
if (@($macos.include).Count -ne 1 -or $macos.include[0].target -cne 'aarch64-apple-darwin' -or
    $macos.include[0].runner -cne 'macos-26' -or $macos.include[0].count -ne 1 -or
    ($macos.include[0].partitions -join ',') -cne '1') {
    throw 'The Apple Silicon build runner must execute the complete native test suite in one partition.'
}
$current = Get-P4kxCurrentPlatform
$other = $contract.targets | Where-Object target -CNE $current.target | Select-Object -First 1
$rejected = $false
try { Assert-P4kxNativeHost -Platform $other } catch { $rejected = $true }
if (-not $rejected) { throw 'A foreign native host target was accepted.' }
Write-Output 'PASS: platform mutations, thirteen unique package identities and foreign-host rejection.'
