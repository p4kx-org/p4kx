# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param(
    [Parameter(Mandatory)][string]$Directory,
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$Revision,
    [Parameter(Mandatory)][string]$Target
)

$ErrorActionPreference = 'Stop'
$validator = Join-Path $PSScriptRoot 'check-release-matrix.ps1'
foreach ($case in @(
    @{ file="$target-runtime.json"; edit={ param($v) ,@($v) }; error='native runtime object' },
    @{ file="$target-p4kx.cdx.json"; edit={ param($v) $v.specVersion = '1.4'; $v }; error='CycloneDX 1.5' },
    @{ file="$target-p4kx.cdx.json"; edit={
        param($v)
        $v.PSObject.Properties.Remove('specVersion')
        $v | Add-Member -NotePropertyName 'specversion' -NotePropertyValue '1.5' -PassThru
    }; error="exact field 'specVersion'" },
    @{ file="$target-p4kx.cdx.json"; edit={ param($v) $v.version = '1'; $v }; error='positive document version' },
    @{ file="$target-p4kx.cdx.json"; edit={ param($v) $v | Add-Member serialNumber 'bad' -Force -PassThru }; error='invalid serial number' },
    @{ file="$target-p4kx.cdx.json"; edit={ param($v) ,@($v) }; error='native component metadata' },
    @{ file="$target-p4kx.cdx.json"; edit={ param($v) $v.metadata.component.version=@(); $v }; error='native component metadata' },
    @{ file="$target-p4kx.cdx.json"; edit={ param($v) $v.metadata.component.name='other'; $v }; error='native component metadata' },
    @{ file="$target-p4kx.cdx.json"; edit={ param($v) $v.metadata.properties[2].value='embedded-msi-helper'; $v }; error='repeated identity property' },
    @{ file="$target-p4kx.cdx.json"; edit={ param($v) $v.metadata.properties[0].value=@($target); $v }; error='repeated identity property' },
    @{ file="$target-p4kx.cdx.json"; edit={ param($v) $v.metadata.properties+=@($v.metadata.properties[0]); $v }; error='repeated identity property' }
)) {
    $path = Join-Path $Directory "P4KX-$version-$($case.file)"
    $original = Get-Content -LiteralPath $path -Raw
    try {
        $changed = & $case.edit ($original | ConvertFrom-Json)
        ConvertTo-Json -InputObject $changed -Depth 64 | Set-Content -LiteralPath $path -Encoding utf8NoBOM
        try {
            & $validator -AssetDirectory $Directory -Version $version -Revision $revision | Out-Null
        } catch {
            if ($_.Exception.Message -cnotmatch $case.error) { throw }
            continue
        }
        throw "Accepted malformed native metadata in $path ($($case.error))."
    } finally {
        Set-Content -LiteralPath $path -Value $original -Encoding utf8NoBOM -NoNewline
    }
}
