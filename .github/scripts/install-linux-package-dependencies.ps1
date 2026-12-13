param([switch]$Build)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'linux-package-installation.ps1')
. (Join-Path $PSScriptRoot 'linux-runtime-host-evidence.ps1')
$platform = Get-P4kxCurrentPlatform
Assert-P4kxDisposableLinuxRunner $platform
$null = ConvertFrom-P4kxLinuxOsRelease (Get-Content -LiteralPath '/etc/os-release' -Raw)
if ($Build -and $env:GITHUB_ACTIONS -ceq 'true') {
    Assert-P4kxPublishedFlathubDescriptor -Directory $env:P4KX_PACKAGE_TASK
}
$packages = @(
    'binutils', 'dbus-x11', 'flatpak', 'fuse3', 'libasound2t64', 'libegl1', 'libgl1',
    'libvulkan1', 'libx11-6', 'libxcursor1', 'libxi6', 'libxrandr2', 'libxkbcommon0',
    'libxkbcommon-x11-0', 'libwayland-client0', 'libwayland-cursor0', 'libwayland-egl1',
    'mesa-vulkan-drivers', 'ostree', 'xauth', 'xdg-desktop-portal', 'xdg-desktop-portal-gtk', 'xvfb'
)
if ($Build) {
    $packages += @('appstream', 'desktop-file-utils', 'dpkg-dev', 'flatpak-builder', 'gzip', 'libasound2-dev', 'librsvg2-common', 'lintian', 'patchelf', 'zstd')
}
& (Join-Path $PSScriptRoot 'install-ubuntu-ci-packages.ps1') -Packages $packages -IncludeSourceIndexes:$Build
$drivers = @(Get-ChildItem -LiteralPath '/usr/share/vulkan/icd.d' -Filter 'lvp_icd*.json' -File)
if ($drivers.Count -ne 1) { throw 'Native Mesa software adapter ICD is unavailable or ambiguous.' }
if ($env:GITHUB_ENV) {
    "VK_DRIVER_FILES=$($drivers[0].FullName)" >> $env:GITHUB_ENV
    'XDG_CURRENT_DESKTOP=GNOME' >> $env:GITHUB_ENV
}
