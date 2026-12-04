param([Parameter(Mandatory)][string]$Directory)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'linux-elf.ps1')
. (Join-Path $PSScriptRoot 'flatpak-metadata.ps1')
. (Join-Path $PSScriptRoot 'linux-profile-preservation.ps1')
. (Join-Path $PSScriptRoot 'linux-package-installation.ps1')
. (Join-Path $PSScriptRoot 'linux-runtime-host-evidence.ps1')
. (Join-Path $PSScriptRoot 'linux-shared-libraries.ps1')
New-Item -ItemType Directory -Force -Path $Directory | Out-Null
& (Join-Path $PSScriptRoot 'test-flatpak-runtime-remote.ps1') -Directory (Join-Path $Directory 'flatpak-runtime')
$appImage = Join-Path $Directory 'P4KX package.AppImage'
$mounted = Get-P4kxAppImageLaunchers $appImage Mounted
$extracted = Get-P4kxAppImageLaunchers $appImage Extracted
$dispatch = @{'p4kx'='--cli'; 'p4kx-gui'=$null; 'p4kx-mcp'='--mcp'}
$fusePrefix = @('-u', 'APPIMAGE_EXTRACT_AND_RUN', '-u', 'TARGET_APPIMAGE', '-u', 'FUSERMOUNT_PROG', '--', $appImage)
foreach ($name in $dispatch.Keys) {
    $suffix = @($dispatch[$name] | Where-Object { $_ })
    if ($mounted[$name].executable -cne '/usr/bin/env' -or
        ($mounted[$name].prefix -join [char]0) -cne (($fusePrefix + $suffix) -join [char]0) -or
        $extracted[$name].executable -cne $appImage -or
        ($extracted[$name].prefix -join [char]0) -cne ((@('--appimage-extract-and-run') + $suffix) -join [char]0)) {
        throw "AppImage launch mode or dispatch differs for $name."
    }
}
& {
    $package = [pscustomobject]@{source_package='libffi'; source_version='3.4.6-1build1'}
    $directory = (Resolve-Path -LiteralPath $Directory).ProviderPath
    $name = 'libffi_3.4.6-1build1.dsc'
    $sha256 = 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad'
    $expectedArgs = @(
        '-o', 'Acquire::Retries=2', '-o', 'Acquire::http::Timeout=30', '-o', 'Acquire::https::Timeout=30',
        'source', '--download-only', 'libffi=3.4.6-1build1'
    ) -join [char]0
    $calls = [Collections.Generic.List[object]]::new()
    $aptSourceExit = 0
    function Invoke-P4kxAptSourceFixture {
        $calls.Add(@{directory=$PWD.ProviderPath; arguments=$args -join [char]0})
        [IO.File]::WriteAllText((Join-Path $PWD.ProviderPath $name), 'abc')
        $global:LASTEXITCODE = $aptSourceExit
    }
    Set-Alias -Name 'apt-get' -Value Invoke-P4kxAptSourceFixture
    if ((Get-Command 'apt-get').ResolvedCommand.Name -cne 'Invoke-P4kxAptSourceFixture') {
        throw 'APT source fixture did not resolve to the in-memory command.'
    }
    $caller = $PWD.ProviderPath
    $previousExitCode = $global:LASTEXITCODE
    try {
        $success = Join-Path $directory 'library-source-success'
        $sources = @(Export-P4kxLibrarySources -Packages @($package, $package) -OutputDirectory $success)
        if ($calls.Count -ne 1 -or $calls[0].directory -cne $success -or $calls[0].arguments -cne $expectedArgs -or
            $sources.Count -ne 1 -or $sources[0].name -cne $name -or $sources[0].sha256 -cne $sha256 -or $PWD.ProviderPath -cne $caller) {
            throw 'AppImage source acquisition did not request and hash one exact version with bounded APT acquisition.'
        }
        $aptSourceExit = 100
        $failed = Join-Path $directory 'library-source-failure'
        $published = [Collections.Generic.List[object]]::new()
        $failure = $null
        try {
            Export-P4kxLibrarySources -Packages @($package) -OutputDirectory $failed | ForEach-Object { $published.Add($_) }
        } catch { $failure = $_.Exception.Message }
        if ($failure -cne 'Linux package tool failed (100): apt-get' -or $published.Count -ne 0 -or
            $calls.Count -ne 2 -or $calls[1].directory -cne $failed -or $calls[1].arguments -cne $expectedArgs -or
            $PWD.ProviderPath -cne $caller) {
            throw 'Terminal APT failure did not stop AppImage source publication.'
        }
    }
    finally { $global:LASTEXITCODE = $previousExitCode }
}
$settings = Get-P4kxLinuxPackaging
$release = @('NAME="Ubuntu"', 'VERSION="24.04.5 LTS (Noble Numbat)"', 'ID=ubuntu', 'VERSION_ID="24.04"') -join [char]10
$identity = ConvertFrom-P4kxLinuxOsRelease $release
if ($identity.distribution_id -cne 'ubuntu' -or $identity.os_version_id -cne '24.04' -or
    $identity.os_version -cne '24.04.5 LTS (Noble Numbat)') {
    throw 'The native distribution evidence lost its observed value.'
}
foreach ($invalidRelease in @(
    $release.Replace('VERSION_ID="24.04"', ''),
    $release.Replace('ID=ubuntu', "ID=ubuntu$([char]10)ID=ubuntu"),
    $release.Replace('ID=ubuntu', 'ID=debian'),
    $release.Replace('VERSION_ID="24.04"', 'VERSION_ID="24.04'),
    $release.Replace('VERSION="24.04.5 LTS (Noble Numbat)"', 'VERSION="26.04 LTS"')
)) {
    $rejected = $false
    try { ConvertFrom-P4kxLinuxOsRelease $invalidRelease | Out-Null } catch { $rejected = $true }
    if (-not $rejected) { throw 'Missing, foreign, malformed or duplicate Linux os-release identity was accepted.' }
}
foreach ($mutation in @(
    { param($value) $value.flatpak.finish_args += '--filesystem=host' },
    { param($value) $value.flatpak.finish_args += '--filesystem=home:rw' },
    { param($value) $value.flatpak.finish_args += '--talk-name=org.freedesktop.Flatpak' },
    { param($value) $value.flatpak.finish_args += '--device=all' },
    { param($value) $value.flatpak.finish_args += $value.flatpak.finish_args[0] }
)) {
    $changed = $settings | ConvertTo-Json -Depth 8 | ConvertFrom-Json
    & $mutation $changed
    $rejected = $false
    try { ConvertFrom-P4kxLinuxPackaging ($changed | ConvertTo-Json -Depth 8) | Out-Null } catch { $rejected = $true }
    if (-not $rejected) { throw 'Broad or duplicate sandbox permission was accepted.' }
}
$rows = @((Get-P4kxPlatformContract).targets | Where-Object os -EQ linux)
foreach ($row in $rows) { Get-P4kxLinuxPlatform $row.target | Out-Null }
$rejected = $false
try { Get-P4kxLinuxPlatform 'x86_64-pc-windows-msvc' | Out-Null } catch { $rejected = $true }
if (-not $rejected) { throw 'Windows target was accepted for Linux packaging.' }
$section = '  [15] .text PROGBITS 0000000000000040 000040 000003 00 AX 0 0 16'
$range = Get-P4kxElfTextRange -SectionHeaders @($section)
if ((Get-P4kxElfTextRange -SectionHeaders @('', $section, '')).offset -ne $range.offset) { throw 'Blank GNU readelf header lines changed executable section selection.' }
$path = Join-Path $Directory 'section-range.fixture'
$bytes = [byte[]]::new(68)
[Text.Encoding]::ASCII.GetBytes('abc').CopyTo($bytes, 64)
[IO.File]::WriteAllBytes($path, $bytes)
$expected = 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad'
if ((Get-P4kxFileRangeHash $path $range.offset $range.length) -cne $expected) { throw 'ELF section range hash differs.' }
foreach ($headers in @(@($section, $section), @('unrelated section table'), @($section.Replace('000003', '000000')))) {
    $rejected = $false
    try { Get-P4kxElfTextRange -SectionHeaders $headers | Out-Null } catch { $rejected = $true }
    if (-not $rejected) { throw 'Invalid or ambiguous executable section was accepted.' }
}
$rejected = $false
try { Get-P4kxFileRangeHash $path 67 2 | Out-Null } catch { $rejected = $true }
if (-not $rejected) { throw 'A section beyond EOF was accepted.' }
$requirements = @(Get-P4kxGlibcRequirements @('Name: GLIBC_2.39 Flags: none', 'Name: GLIBC_2.2.5 Flags: none', 'Name: GLIBC_2.39 Flags: none'))
if (($requirements -join ',') -cne '2.39,2.2.5') { throw 'glibc versions were not ordered numerically and deduplicated.' }
Assert-P4kxGlibcBaseline $requirements '2.39'
$rejected = $false
try { Assert-P4kxGlibcBaseline @('2.40') '2.39' } catch { $rejected = $true }
if (-not $rejected) { throw 'A newer glibc ABI requirement was accepted.' }
foreach ($row in $rows) {
    $metadata = @(
        '[Application]', "name=$($settings.application_id)", "runtime=$($settings.flatpak.runtime)/$($row.unix_arch)/25.08", 'command=p4kx-gui',
        '[Context]', 'shared=network;ipc;', 'sockets=pulseaudio;wayland;x11;fallback-x11;', 'devices=dri;', 'filesystems=~/Games/star-citizen:ro;'
    )
    Assert-P4kxFlatpakMetadata $metadata $row
    foreach ($changed in @(
        ($metadata + @('[Session Bus Policy]', 'org.freedesktop.Flatpak=talk')),
        @($metadata | ForEach-Object { $_ -replace '^filesystems=.*', 'filesystems=host;' }),
        @($metadata | ForEach-Object { $_ -replace '^runtime=.*', 'runtime=org.freedesktop.Platform/foreign/25.08' }),
        @($metadata | ForEach-Object { $_ -replace '^sockets=.*', 'sockets=pulseaudio;wayland;x11;' }),
        @($metadata | ForEach-Object { $_ -replace '^sockets=.*', 'sockets=pulseaudio;wayland;fallback-x11;' }),
        @($metadata | ForEach-Object { $_ -replace '^sockets=.*', 'sockets=pulseaudio;wayland;x11;fallback-x11;ssh-auth;' }),
        ($metadata + 'devices=all;')
    )) {
        $rejected = $false
        try { Assert-P4kxFlatpakMetadata $changed $row } catch { $rejected = $true }
        if (-not $rejected) { throw 'Wrong runtime, expanded capability, noncanonical fallback or duplicate Flatpak metadata was accepted.' }
    }
}
$sentinels = @(New-P4kxProfileSentinels (Join-Path $Directory 'profile'))
Assert-P4kxProfileSentinels $sentinels
[IO.File]::AppendAllText($sentinels[0].path, 'changed')
$rejected = $false
try { Assert-P4kxProfileSentinels $sentinels } catch { $rejected = $true }
if (-not $rejected) { throw 'Changed profile/key preservation evidence was accepted.' }
if ((Get-P4kxDebianVersion '0.5.0-rc.1+build.2') -cne '0.5.0~rc.1+build.2-1') { throw 'Debian prerelease ordering or packaging revision differs.' }
$dependencies = Get-P4kxDebianDependencies @('shlibs:Depends=libc6 (>= 2.38), libasound2t64 (>= 1.0), libx11-6 (>= 1.8)')
if ($dependencies -notmatch 'libc6 \(>= 2\.39\)' -or ([regex]::Matches($dependencies, 'libx11-6')).Count -ne 1 -or
    $dependencies -notmatch 'libasound2t64 \(>= 1\.0\)' -or $dependencies -notmatch 'xdg-desktop-portal') { throw 'Debian native/dlopen dependencies differ.' }
$package = Join-Path $Directory 'package-layout'
Install-P4kxDebianLintianOverrides -PackageRoot $package
$rules = @(Get-Content -LiteralPath (Join-Path $package 'usr/share/lintian/overrides/p4kx') | Where-Object { $_.Trim() -and -not $_.TrimStart().StartsWith('#') })
if ($rules.Count -ne 1 -or $rules[0] -cne 'p4kx: initial-upload-closes-no-bugs [usr/share/doc/p4kx/changelog.Debian.gz:1]') { throw 'Upstream Debian policy rule is missing or broader than its exact tag/context.' }
'PASS: Linux target/ELF/glibc contracts, effective Flatpak policy and runtime identity, profile preservation, Debian dependencies and versioned AppImage source acquisition. No Linux application executed.'
