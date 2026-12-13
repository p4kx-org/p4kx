# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

<#
.SYNOPSIS
Creates synthetic files with the names emitted by both Windows producers.
#>
function New-P4kxSyntheticWindowsInputs {
    param([string]$Directory, [string]$Target, [string]$Version, [string]$HelperRoot=$Directory)
    $paths = @('validation/build.json', 'validation/next.msi', 'validation/adapter.json', 'validation/package-tools.json',
        'fixture/hello.txt', 'fixture/native-smoke.p4k', 'comparison/p4kx-msi-registry-fixture.exe',
        'msi-helper/payload/p4kx-msi-path.exe', 'msi-helper/payload/p4kx-msi-helper.json',
        'msi-helper/payload/p4kx-msi-helper.cdx.json', 'msi-helper/payload/p4kx-msi-helper-NOTICE.txt')
    if ($Target -ceq 'x86_64-pc-windows-msvc') { $paths += 'comparison/P4K-Extractor-0.2.0-x86_64.msi' }
    foreach ($kind in 'msi', 'portable-zip') {
        $paths += 'package/' + (Get-P4kxAssetName -Target $Target -Version $Version -Package $kind)
    }
    $prefix = Get-P4kxAssetPrefix (Get-P4kxPlatform $Target) $Version
    foreach ($app in 'p4kx', 'p4kx-gui', 'p4kx-mcp') {
        $paths += "package/$prefix-$app.cdx.json"
    }
    foreach ($relative in $paths) {
        $root = if ($relative.StartsWith('msi-helper/', [StringComparison]::Ordinal)) { $HelperRoot } else { $Directory }
        $path = Join-Path $root $relative
        [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))
        [IO.File]::WriteAllText($path, $relative)
    }
    return $paths
}
