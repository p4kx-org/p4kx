# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param([Parameter(Mandatory)][string]$Directory)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'flatpak-runtime-remote.ps1')
. (Join-Path $PSScriptRoot 'flatpak-installed-identity.ps1')
$descriptor = Get-P4kxFlathubDescriptor
$null = New-Item -ItemType Directory -Path $Directory -Force

function Assert-Rejected {
    param([scriptblock]$Action, [string]$ExpectedFailure)
    $failure = $null
    try { & $Action | Out-Null } catch { $failure = $_.Exception.Message }
    if ($failure -notlike "*$ExpectedFailure*") { throw "Expected '$ExpectedFailure', got '$failure'." }
}

$text = Get-Content -LiteralPath $descriptor.path -Raw
$changed = Join-Path $Directory 'changed.flatpakrepo'
foreach ($invalid in @(
    $text.Replace('https://', 'http://'),
    $text.Replace('dl.flathub.org', 'example.invalid'),
    ($text + "GPGKey=YWJj`n"),
    ($text + "AuthenticatorInstall=true`n")
)) {
    Set-Content -LiteralPath $changed -Value $invalid -NoNewline
    Assert-Rejected { Assert-P4kxFlathubDescriptor $changed $descriptor.settings } 'minimal HTTPS'
}
Set-Content -LiteralPath $changed -Value ($text -creplace 'GPGKey=.*', 'GPGKey=YWJj') -NoNewline
Assert-Rejected { Assert-P4kxFlathubDescriptor $changed $descriptor.settings } 'public signing key'

function Test-RemoteRegistration {
    $calls = [Collections.Generic.List[string]]::new()
    $present = $false
    $installed = ''
    $values = @{
        url='https://dl.flathub.org/repo/'
        'gpg-verify'='true'
        'gpg-verify-summary'='true'
        keys=@("Key: $($descriptor.settings.runtime_key_fingerprint)", '  Subkey: fixture')
    }
    function Invoke-P4kxLinuxTool {
        param($Executable, $Arguments)
        $call = "$Executable $($Arguments -join ' ')"
        $calls.Add($call)
        if ($call -ceq 'flatpak list --user --runtime --columns=ref') { return $installed }
        if ($call -ceq 'flatpak remotes --user --show-disabled --columns=name') {
            if ($present) { return 'flathub' }
            return
        }
        if ($call -ceq "flatpak remote-add --user flathub $($descriptor.path)") { return }
        $repo = Join-Path $env:FLATPAK_USER_DIR 'repo'
        if ($call -ceq "ostree --repo=$repo remote gpg-list-keys flathub") { return $values.keys }
        foreach ($name in @('url', 'gpg-verify', 'gpg-verify-summary')) {
            if ($call -ceq ('ostree --repo=' + $repo + ' config get remote "flathub".' + $name)) {
                return $values[$name]
            }
        }
        throw "Unexpected remote command: $call"
    }
    Assert-P4kxFreshFlatpakUser
    $installed = 'runtime/already.installed/x86_64/stable'
    Assert-Rejected { Assert-P4kxFreshFlatpakUser } 'isolated user profile'
    $installed = ''
    Register-P4kxFlathubRemote $descriptor
    if ($calls -cnotcontains "flatpak remote-add --user flathub $($descriptor.path)") {
        throw 'Missing local descriptor registration.'
    }
    $calls.Clear()
    $present = $true
    Assert-Rejected { Assert-P4kxFreshFlatpakUser } 'isolated user profile'
    Register-P4kxFlathubRemote $descriptor
    foreach ($name in @('url', 'gpg-verify', 'gpg-verify-summary')) {
        $saved = $values[$name]
        $values[$name] = 'false'
        Assert-Rejected { Register-P4kxFlathubRemote $descriptor } "unexpected $name setting"
        $values[$name] = $saved
    }
    $values.keys += 'Key: unexpected'
    Assert-Rejected { Register-P4kxFlathubRemote $descriptor } 'primary signing key'
    $values.keys = @('Key: other')
    Assert-Rejected { Register-P4kxFlathubRemote $descriptor } 'primary signing key'
    if ($calls -cmatch '^flatpak remote-add ') { throw 'An existing remote was overwritten.' }
}

function Test-ResolvedRuntime {
    $settings = Get-P4kxLinuxPackaging
    foreach ($arch in 'x86_64', 'aarch64') {
        $platform = @{unix_arch=$arch}
        $app = $settings.application_id
        $runtime = "$($settings.flatpak.runtime)/$arch/$($settings.flatpak.runtime_branch)"
        $proof = @{flatpak=@{app_ref="app/$app/$arch/stable"; app_commit='b'*64; runtime_ref="runtime/$runtime"; runtime_commit='c'*64}}
        $installed = @{
            "--show-ref $app"=$proof.flatpak.app_ref
            "--show-runtime $app"=$runtime
            "--show-commit $app"=$proof.flatpak.app_commit
            "--show-commit runtime/$runtime"=$proof.flatpak.runtime_commit
            "--show-origin runtime/$runtime"='flathub'
        }
        function Invoke-P4kxLinuxTool {
            param($Executable, $Arguments)
            if ($Executable -cne 'flatpak' -or ($Arguments[0..2] -join ' ') -cne "info --user --arch=$arch") {
                throw 'Installed identity must only inspect the native user profile.'
            }
            return $installed[($Arguments[3..4] -join ' ')]
        }
        $null = Get-P4kxLiveFlatpakIdentity $platform $proof
        $installed["--show-origin runtime/$runtime"] = 'another-remote'
        Assert-Rejected { Get-P4kxLiveFlatpakIdentity $platform $proof } 'source identity'
        $installed["--show-origin runtime/$runtime"] = 'flathub'
        $installed["--show-commit runtime/$runtime"] = 'd'*64
        Assert-Rejected { Get-P4kxLiveFlatpakIdentity $platform $proof } 'source identity'
    }
}

function Test-BundleUrl {
    $revision = 'a' * 40
    $expected = "https://raw.githubusercontent.com/p4kx-org/p4kx/$revision/packaging/linux/flathub.flatpakrepo"
    $modified = $false
    $published = $descriptor.path
    function Get-P4kxPackageSourceRevision { return $revision }
    function Invoke-P4kxLinuxTool {
        param($Executable, $Arguments)
        if ($Executable -cne 'git') { throw 'Expected a source revision check.' }
        $call = $Arguments -join ' '
        if ($call -ceq "-C $($descriptor.root) rev-parse --verify ${revision}:$($descriptor.relative)") { return 'committed' }
        if ($call -ceq "-C $($descriptor.root) hash-object --no-filters -- $($descriptor.relative)") {
            if ($modified) { return 'dirty' }
            return 'committed'
        }
        throw "Unexpected source binding: $call"
    }
    function Invoke-WebRequest {
        param($Uri, $OutFile, $MaximumRetryCount, $ErrorAction)
        if ($Uri -cne $expected) { throw 'The published descriptor must use the immutable package revision.' }
        Copy-Item -LiteralPath $published -Destination $OutFile -Force
    }
    if ((Get-P4kxFlathubBundleUrl $descriptor) -cne $expected) { throw 'Wrong bundle URL.' }
    Assert-P4kxPublishedFlathubDescriptor -Directory $Directory 6>$null
    $modified = $true
    Assert-Rejected { Get-P4kxFlathubBundleUrl $descriptor } 'package source revision'
    $modified = $false
    $published = $changed
    Assert-Rejected { Assert-P4kxPublishedFlathubDescriptor -Directory $Directory } 'digest mismatch'
}

$previousInstallation = $env:FLATPAK_USER_DIR
try {
    $env:FLATPAK_USER_DIR = Join-Path $Directory 'user installation'
    Test-RemoteRegistration
    Test-ResolvedRuntime
    Test-BundleUrl
} finally {
    $env:FLATPAK_USER_DIR = $previousInstallation
}
'PASS: Flatpak descriptor, signed remote reuse and immutable bundle source.'
