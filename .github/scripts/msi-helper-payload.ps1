$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-runtime.ps1')
. (Join-Path $PSScriptRoot 'target-sbom-document.ps1')

function Get-P4kxMsiHelperSubsystem {
    param([Parameter(Mandatory)][string]$Path)
    $stream = [IO.File]::OpenRead($Path)
    try {
        $reader = [System.Reflection.PortableExecutable.PEReader]::new($stream)
        try {
            return $reader.PEHeaders.PEHeader.Subsystem
        }
        finally { $reader.Dispose() }
    }
    finally { $stream.Dispose() }
}

function Assert-P4kxMsiHelperImports {
    param([string[]]$Imports, $Platform, [string]$SystemDirectory)
    if ($Imports.Count -eq 0 -or @($Imports | Sort-Object -Unique).Count -ne $Imports.Count) { throw 'Embedded helper imports are missing or duplicated.' }
    foreach ($name in $Imports) {
        if ($name -cnotmatch '^[a-z0-9_.-]+\.dll$' -or $name -match '^(vcruntime|msvcp|concrt|ucrtbase|msvcr|api-ms-win-crt-)') {
            throw 'The embedded helper must not require an installed or dynamically loaded C++/C runtime payload.'
        }
        if ($name -match '^(api-ms-win-|ext-ms-)') { continue }
        $system = Join-Path $SystemDirectory $name
        if (-not (Test-Path -LiteralPath $system -PathType Leaf) -or
            (Get-ImageMachine -Path $system -Os windows) -ne $Platform.pe_machine) {
            throw 'Embedded helper imports must close over native Windows system libraries.'
        }
    }
}

<#
.SYNOPSIS
Checks target-bound embedded-helper provenance without executing its native adapter.
#>
function Assert-P4kxMsiHelperPayload {
    param([string]$Directory, $Platform, [string]$Version, [string]$Revision,
        [string]$Notices, [string]$ExpectedCargoLockSha256)
    if ($ExpectedCargoLockSha256 -cnotmatch '\A[0-9a-f]{64}\z') {
        throw 'Expected Cargo.lock SHA-256 is missing or malformed.'
    }
    $inventory = Get-Content -LiteralPath (Join-Path $Directory 'p4kx-msi-helper.json') -Raw | ConvertFrom-Json -NoEnumerate
    if (!(Test-P4kxEvidenceObject $inventory) -or ![object]::Equals($inventory.cargo_lock_sha256, $ExpectedCargoLockSha256)) {
        throw 'Embedded helper Cargo.lock binding differs.'
    }
    $binary = Join-Path $Directory 'p4kx-msi-path.exe'
    if ((Get-P4kxMsiHelperSubsystem -Path $binary) -ne [System.Reflection.PortableExecutable.Subsystem]::WindowsGui) {
        throw 'The embedded MSI helper must use the Windows GUI subsystem.'
    }
    $sbomPath = Join-Path $Directory 'p4kx-msi-helper.cdx.json'
    $sbom = Get-Content -LiteralPath $sbomPath -Raw | ConvertFrom-Json -NoEnumerate
    if (!(Test-P4kxEvidenceInteger $inventory.schema_version) -or $inventory.schema_version -ne 1 -or
        ![object]::Equals($inventory.role, 'embedded-msi-helper') -or ![object]::Equals($inventory.target, $Platform.target) -or
        ![object]::Equals($inventory.binary, [IO.Path]::GetFileName($binary)) -or
        ![object]::Equals($inventory.binary_table, 'P4kxPathHelper') -or
        ![object]::Equals($inventory.notices, 'THIRD-PARTY-NOTICES.md') -or
        ![object]::Equals($inventory.version, $Version) -or ![object]::Equals($inventory.revision, $Revision) -or
        $Revision -cnotmatch '\A[0-9a-f]{40}(?:[0-9a-f]{24})?\z' -or ![object]::Equals($inventory.crt, 'static-msvc') -or
        $inventory.compiler -isnot [string] -or $inventory.compiler -cnotmatch '\Arustc [^\r\n]+' -or
        ![object]::Equals($inventory.rustflags, '-Ctarget-feature=+crt-static') -or
        !(Test-P4kxEvidenceInteger $inventory.machine) -or $inventory.machine -ne $Platform.pe_machine -or
        (Get-ImageMachine -Path $binary -Os windows) -ne $Platform.pe_machine) {
        throw 'Embedded helper CPU or build provenance differs.'
    }
    $files = @{
        sha256=$binary
        sbom_sha256=$sbomPath
        helper_notice_sha256=(Join-Path $Directory 'p4kx-msi-helper-NOTICE.txt')
        notices_sha256=$Notices
    }
    foreach ($field in $files.Keys) {
        $digest = (Get-FileHash -LiteralPath $files[$field] -Algorithm SHA256).Hash.ToLowerInvariant()
        if (![object]::Equals($inventory.$field, $digest)) { throw "Embedded helper digest differs for '$field'." }
    }
    Assert-P4kxTargetSbom $sbom 'p4kx-msi-path' $Platform.target $Version 'embedded-msi-helper'
    $entries = $sbom.metadata.component.hashes
    $hashes = @($entries | Where-Object { (Test-P4kxEvidenceObject $_) -and [object]::Equals($_.alg, 'SHA-256') })
    if ($entries -isnot [array] -or $hashes.Count -ne 1 -or ![object]::Equals($hashes[0].content, $inventory.sha256)) {
        throw 'Embedded helper SBOM does not bind its executable.'
    }
    $analyzer = Get-P4kxDumpbin $Platform (Get-P4kxVisualStudio)
    $actual = @(Get-P4kxPeDependencies $analyzer $binary | Sort-Object -Unique)
    if ($inventory.imports -isnot [array] -or $inventory.imports.Count -ne $actual.Count) {
        throw 'Embedded helper import count differs.'
    }
    $remaining = [Collections.Generic.HashSet[string]]::new([string[]]$actual, [StringComparer]::Ordinal)
    foreach ($name in $inventory.imports) {
        if ($name -isnot [string] -or !$remaining.Remove($name)) { throw 'Embedded helper import differs.' }
    }
    Assert-P4kxMsiHelperImports -Imports @($inventory.imports) -Platform $Platform -SystemDirectory (Join-Path $env:SystemRoot 'System32')
}
