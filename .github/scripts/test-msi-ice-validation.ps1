# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param([Parameter(Mandatory)][string]$Directory)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
. (Join-Path $PSScriptRoot 'msi-ice-validation.ps1')

$work = (New-Item -ItemType Directory -Path $Directory).FullName
$msi = Join-Path $work 'P4KX [x64].msi'
$prefix = "$msi : error WIX0204: ICE64: The directory"
$suffix = 'is in the user profile but is not listed in the RemoveFile table.'
$app = "$prefix APPLICATIONFOLDER $suffix"
$parent = "$prefix UserPrograms $suffix"
$warning = "$msi : warning WIX1076: ICE91: Per-user directory."
$pair = @($app, $parent)

function Invoke-FixtureWix {
    if (($args -join '|') -cne "msi|validate|-acceptEula|wix7|-intermediatefolder|$work|$msi") {
        throw 'The complete WiX validation command is required.'
    }
    $global:LASTEXITCODE = $FixtureCode
    $FixtureLines
}

function Assert-IceResult([int]$FixtureCode, [string[]]$FixtureLines, [bool]$Accept) {
    try {
        $messages = @(Invoke-P4kxMsiIceValidation Invoke-FixtureWix $work $msi 3>&1 6>&1)
    } catch {
        if ($Accept -or $_.Exception.Message -cnotmatch '^(Unexpected WiX validation diagnostic|WiX validation failed)') { throw }
        if ($LASTEXITCODE -ne $FixtureCode) { throw 'Rejected validation lost its native exit code.' }
        return
    }
    if (!$Accept) { throw "Unexpected acceptance of exit $FixtureCode with $FixtureLines" }
    if ($LASTEXITCODE -ne 0) { throw 'The Actions footer would reject an accepted result.' }
    foreach ($line in $FixtureLines) {
        if ($line -and $line -cnotin [string[]]$messages) { throw 'WiX diagnostic was hidden.' }
    }
    $reviewed = @($messages | Where-Object { $_ -is [Management.Automation.WarningRecord] })
    if ($reviewed.Count -ne [int]($FixtureCode -eq 204)) { throw 'Incorrect ICE64 acknowledgement.' }
}

$previous = $global:LASTEXITCODE
try {
    Assert-IceResult 0 @() $true
    Assert-IceResult 0 @($warning) $true
    Assert-IceResult 204 @($parent, '', $warning, $app) $true
    Assert-IceResult 0 $pair $false
    Assert-IceResult 0 @('unrecognized output') $false
    Assert-IceResult 1 $pair $false
    Assert-IceResult 204 @() $false
    Assert-IceResult 204 (@('unrecognized output') + $pair) $false
    Assert-IceResult 204 @($app) $false
    Assert-IceResult 204 @($parent) $false
    Assert-IceResult 204 @($app, $app) $false
    Assert-IceResult 204 @($parent, $app.Replace('APPLICATIONFOLDER', 'ApplicationFolder')) $false
    Assert-IceResult 204 @($parent, $app.Replace($msi, "$msi.other")) $false
    Assert-IceResult 204 @($parent, $app.Replace('WIX0204', 'WIX0205')) $false
    Assert-IceResult 204 @($parent, "$app extra") $false
    foreach ($extra in @(
        $app, $parent, "$prefix Other $suffix", $app.Replace('ICE64:', 'ICE65:'),
        $app.Replace('WIX0204', 'WIX0001'), $warning.Replace('ICE91', 'ICE64'),
        $warning.Replace($msi, "$msi.other"), "$warning : error WIX0204: ICE64: Other",
        'unexpected output'
    )) {
        Assert-IceResult 204 ($pair + $extra) $false
    }
} finally {
    $global:LASTEXITCODE = $previous
}
'PASS: complete ICE command, exact package-bound diagnostics, visible acknowledgement and native exit handling.'
