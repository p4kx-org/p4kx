# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

<#
.SYNOPSIS
Runs every ICE after the compiled folder bindings have passed their independent checks.
#>
function Invoke-P4kxMsiIceValidation {
    param(
        [Parameter(Mandatory)][string]$Wix,
        [Parameter(Mandatory)][string]$ValidationWork,
        [Parameter(Mandatory)][string]$OutputPath
    )
    $ErrorActionPreference = 'Stop'
    $PSNativeCommandUseErrorActionPreference = $false
    $package = [IO.Path]::GetFullPath($OutputPath)
    $lines = @(& $Wix msi validate -acceptEula wix7 -intermediatefolder $ValidationWork $package 2>&1)
    $code = $LASTEXITCODE
    foreach ($line in $lines) { Write-Host $line.ToString() }

    # ICE64 compares directory identifiers directly and cannot follow uninstall-only properties.
    $validationFailure = 204
    $expected = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($id in 'APPLICATIONFOLDER', 'UserPrograms') {
        $null = $expected.Add("$package : error WIX0204: ICE64: The directory $id is in the user profile but is not listed in the RemoveFile table.")
    }
    $warning = '\A' + [regex]::Escape($package) + ' : warning WIX[0-9]{4}: ICE(?!64:)[0-9]+: (?!.*: error WIX)[^\r\n]+\z'
    foreach ($line in $lines) {
        $text = $line.ToString()
        if ($text.Length -eq 0) { continue }
        if ($line -is [string] -and $text -cmatch $warning) { continue }
        if ($code -eq $validationFailure -and $expected.Remove($text)) { continue }
        throw "Unexpected WiX validation diagnostic (exit $code)."
    }
    if ($code -eq 0) { return }
    if ($code -ne $validationFailure -or $expected.Count) {
        throw "WiX validation failed with exit $code without the exact pair of reviewed ICE64 diagnostics."
    }
    Write-Warning 'Accepted only the two ICE64 diagnostics for APPLICATIONFOLDER and UserPrograms. Native rollback and uninstall checks remain mandatory.'
    # The Actions PowerShell footer propagates the last native exit code.
    $global:LASTEXITCODE = 0
}
