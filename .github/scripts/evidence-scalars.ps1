# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

function Test-P4kxEvidenceObject($Value) {
    return $Value -is [Collections.IDictionary] -or $Value -is [System.Management.Automation.PSCustomObject]
}

function ConvertFrom-P4kxEvidenceJson {
    param([Parameter(Mandatory)][string]$Text, [switch]$AsHashtable, [int]$Depth=1024, [switch]$PreserveDates)
    # ConvertFrom-Json discards earlier occurrences of a repeated property.
    $settings = [Newtonsoft.Json.Linq.JsonLoadSettings]::new()
    $settings.DuplicatePropertyNameHandling = [Newtonsoft.Json.Linq.DuplicatePropertyNameHandling]::Error
    try { $null = [Newtonsoft.Json.Linq.JToken]::Parse($Text, $settings) }
    catch [Newtonsoft.Json.JsonException] { throw 'Invalid or duplicate JSON properties in evidence.' }
    $options = @{AsHashtable=$AsHashtable; Depth=$Depth; NoEnumerate=$true}
    if ($PreserveDates) { $options.DateKind = 'String' }
    ConvertFrom-Json -InputObject $Text @options
}

function Read-P4kxEvidenceObject {
    param([Parameter(Mandatory)][string]$Path, [switch]$PreserveDates)
    $receipt = ConvertFrom-P4kxEvidenceJson (Get-Content -LiteralPath $Path -Raw) -PreserveDates:$PreserveDates
    if (!(Test-P4kxEvidenceObject $receipt)) { throw "Expected an evidence object in $Path." }
    return $receipt
}

function Test-P4kxEvidenceStringSet {
    param($Values, [string[]]$Expected)
    if ($Values -isnot [array] -or $Values.Count -ne $Expected.Count) { return $false }
    $remaining = [Collections.Generic.HashSet[string]]::new($Expected, [StringComparer]::Ordinal)
    foreach ($value in $Values) {
        if ($value -isnot [string] -or !$remaining.Remove($value)) { return $false }
    }
    return $remaining.Count -eq 0
}

function Test-P4kxEvidenceInteger($Value) {
    return $Value -is [int] -or $Value -is [long] -or $Value -is [uint16] -or
        $Value -is [uint32] -or $Value -is [uint64] -or $Value -is [int16] -or
        $Value -is [byte] -or $Value -is [sbyte]
}

function Test-P4kxEvidenceSha256($Value) {
    return $Value -is [string] -and $Value -cmatch '\A[0-9a-f]{64}\z'
}

function Test-P4kxEvidenceNames($Entries, [string]$Field, [string[]]$Expected) {
    if ($Entries -isnot [array] -or $Entries.Count -ne $Expected.Count) { return $false }
    $remaining = [Collections.Generic.HashSet[string]]::new($Expected, [StringComparer]::Ordinal)
    foreach ($entry in $Entries) {
        if (!(Test-P4kxEvidenceObject $entry) -or $entry.$Field -isnot [string] -or !$remaining.Remove($entry.$Field)) {
            return $false
        }
    }
    return $remaining.Count -eq 0
}
