# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param(
    [Parameter(Mandatory)][string]$Target,
    [Parameter(Mandatory)][string]$Version
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')
. (Join-Path $PSScriptRoot 'pinned-download.ps1')
. (Join-Path $PSScriptRoot 'binary-machine.ps1')

$releases = @{
    '0.9.151' = @{
        'x86_64-pc-windows-msvc' = @{
            asset = 'windows'
            digest = 'ba35ee0ce14ace65cd8c7aaa9613adb7d2644b0fe3866e85131eb4c269786efb'
        }
        'aarch64-pc-windows-msvc' = @{
            asset = 'windows-arm'
            digest = '753c190857e280bdb8f8bfd72989335b913b894cda0914c8b40a01703fa27b94'
        }
    }
}
$platform = Get-P4kxPlatform -Target $Target
$release = $releases[$Version]
if ($platform.os -cne 'windows' -or $null -eq $release -or !$release.ContainsKey($platform.target)) {
    throw "No pinned Windows cargo-nextest $Version archive for $Target."
}
$pin = $release[$platform.target]

if (!$env:RUNNER_TEMP -or ![IO.Path]::IsPathFullyQualified($env:RUNNER_TEMP)) {
    throw 'Windows cargo-nextest requires an absolute RUNNER_TEMP directory.'
}
$runnerTemp = Get-Item -LiteralPath $env:RUNNER_TEMP
if ($runnerTemp -isnot [IO.DirectoryInfo]) { throw 'RUNNER_TEMP must be a directory.' }
$cargoHome = if ($env:CARGO_HOME) {
    [IO.Path]::GetFullPath($env:CARGO_HOME, (Get-Location).Path)
} else {
    Join-Path ([Environment]::GetFolderPath('UserProfile')) '.cargo'
}
$bin = Join-Path $cargoHome 'bin'
$stageName = 'p4kx-nextest-' + [guid]::NewGuid().ToString('N')
$stage = New-Item -ItemType Directory -Path (Join-Path $runnerTemp.FullName $stageName)

try {
    $archive = Join-Path $stage.FullName 'nextest.zip'
    Save-P4kxPinnedDownload "https://get.nexte.st/$Version/$($pin.asset)" $pin.digest $archive
    $name = 'cargo-nextest.exe'
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    try {
        if ($zip.Entries.Count -ne 1 -or $zip.Entries[0].FullName -cne $name) {
            throw 'The verified cargo-nextest archive must contain one root executable.'
        }
    } finally { $zip.Dispose() }

    $expanded = Join-Path $stage.FullName 'expanded'
    Expand-Archive -LiteralPath $archive -DestinationPath $expanded
    $source = Join-Path $expanded $name
    if ((Get-ImageMachine -Path $source -Os windows) -ne $platform.pe_machine) {
        throw "The cargo-nextest executable does not match $Target."
    }

    $null = [IO.Directory]::CreateDirectory($bin)
    [IO.File]::Copy($source, (Join-Path $bin $name), $true)
    if ($env:GITHUB_PATH) { Add-Content -LiteralPath $env:GITHUB_PATH -Value $bin -Encoding utf8NoBOM }
    Write-Host "Installed cargo-nextest $Version for $Target."
} finally {
    $stagingDirectory = Get-Item -LiteralPath $stage.FullName
    if ($stagingDirectory.Parent.FullName -ine $runnerTemp.FullName -or $stagingDirectory.Name -cne $stageName -or
        $stagingDirectory.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) {
        throw 'The cargo-nextest staging directory changed before cleanup.'
    }
    Remove-Item -LiteralPath $stagingDirectory.FullName -Recurse -Force
}
