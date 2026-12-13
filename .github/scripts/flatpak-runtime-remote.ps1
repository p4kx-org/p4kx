# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'linux-package-contract.ps1')
. (Join-Path $PSScriptRoot 'package-source-revision.ps1')
. (Join-Path $PSScriptRoot 'pinned-download.ps1')

function Assert-P4kxFlathubDescriptor {
    param([string]$Path, $Settings)

    $file = Get-Item -LiteralPath $Path
    $lines = [IO.File]::ReadAllLines($file.FullName)
    if ($file.LinkType -or $lines.Count -ne 4 -or $lines[0] -cne '[Flatpak Repo]' -or
        $lines[1] -cne 'Title=Flathub' -or $Settings.runtime_repository -cne 'https://dl.flathub.org/repo/' -or
        $lines[2] -cne "Url=$($Settings.runtime_repository)" -or $lines[3] -cnotmatch '^GPGKey=([A-Za-z0-9+/]+={0,2})$') {
        throw 'Expected the minimal HTTPS Flathub descriptor with exactly one public key field.'
    }
    $key = [Convert]::FromBase64String($Matches[1])
    $digest = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($key)).ToLowerInvariant()
    if ($digest -cne $Settings.runtime_key_sha256 -or $Settings.runtime_key_fingerprint -cnotmatch '^[A-F0-9]{40}$') {
        throw 'Flathub public signing key differs from the Linux package contract.'
    }
}

function Get-P4kxFlathubDescriptor {
    $root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../..'))
    $relative = 'packaging/linux/flathub.flatpakrepo'
    $path = Join-Path $root $relative
    $settings = (Get-P4kxLinuxPackaging).flatpak
    Assert-P4kxFlathubDescriptor $path $settings
    return @{path=$path; relative=$relative; root=$root; settings=$settings}
}

function Get-P4kxFlathubBundleUrl {
    param($Descriptor)

    $revision = Get-P4kxPackageSourceRevision
    $committed = Invoke-P4kxLinuxTool git @('-C', $Descriptor.root, 'rev-parse', '--verify', "${revision}:$($Descriptor.relative)")
    $local = Invoke-P4kxLinuxTool git @('-C', $Descriptor.root, 'hash-object', '--no-filters', '--', $Descriptor.relative)
    if ($committed -cne $local) { throw 'Flathub descriptor bytes differ from the package source revision.' }
    return "https://raw.githubusercontent.com/p4kx-org/p4kx/$revision/$($Descriptor.relative)"
}

function Assert-P4kxPublishedFlathubDescriptor {
    param([Parameter(Mandatory)][string]$Directory)

    $descriptor = Get-P4kxFlathubDescriptor
    $url = Get-P4kxFlathubBundleUrl $descriptor
    $digest = (Get-FileHash -LiteralPath $descriptor.path -Algorithm SHA256).Hash.ToLowerInvariant()
    Save-P4kxPinnedDownload $url $digest (Join-Path $Directory 'published.flatpakrepo')
    Write-Host "Verified the public Flatpak runtime descriptor at $url (SHA-256 $digest)."
}

function Register-P4kxFlathubRemote {
    param($Descriptor)

    $names = @(Invoke-P4kxLinuxTool flatpak @('remotes', '--user', '--show-disabled', '--columns=name'))
    if ($names -cnotcontains 'flathub') {
        Invoke-P4kxLinuxTool flatpak @('remote-add', '--user', 'flathub', $Descriptor.path) | Out-Null
    }
    Assert-P4kxFlathubRemote $Descriptor
}

function Assert-P4kxFreshFlatpakUser {
    $remotes = Invoke-P4kxLinuxTool flatpak @('remotes', '--user', '--show-disabled', '--columns=name')
    $runtimes = Invoke-P4kxLinuxTool flatpak @('list', '--user', '--runtime', '--columns=ref')
    if (-not $env:FLATPAK_USER_DIR -or ($remotes -join '').Trim() -or ($runtimes -join '').Trim()) {
        throw 'First bundle installation requires an isolated user profile without remotes or runtimes.'
    }
}

function Assert-P4kxFlathubRemote {
    param($Descriptor)

    $directory = $env:FLATPAK_USER_DIR
    if (-not $directory) {
        $data = if ($env:XDG_DATA_HOME) { $env:XDG_DATA_HOME } else { Join-Path $HOME '.local/share' }
        $directory = Join-Path $data 'flatpak'
    }
    $repo = "--repo=$(Join-Path $directory 'repo')"
    $expected = @{url=$Descriptor.settings.runtime_repository; 'gpg-verify'='true'; 'gpg-verify-summary'='true'}
    foreach ($name in $expected.Keys) {
        $value = @(Invoke-P4kxLinuxTool ostree @($repo, 'config', 'get', ('remote "flathub".' + $name)))
        if ($value.Count -ne 1 -or $value[0] -cne $expected[$name]) {
            throw "The existing Flathub remote has an unexpected $name setting."
        }
    }
    $keys = @(Invoke-P4kxLinuxTool ostree @($repo, 'remote', 'gpg-list-keys', 'flathub') |
        Where-Object { $_ -cmatch '^Key:' })
    if ($keys.Count -ne 1 -or $keys[0] -cne "Key: $($Descriptor.settings.runtime_key_fingerprint)") {
        throw 'Expected exactly the pinned Flathub primary signing key in the runtime remote.'
    }
}
