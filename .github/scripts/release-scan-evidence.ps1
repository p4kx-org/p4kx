$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')
. (Join-Path $PSScriptRoot 'evidence-scalars.ps1')

function Get-P4kxReleaseScanAssets([string]$AssetDirectory, [string]$Version) {
    $contract = Get-P4kxPlatformContract
    foreach ($row in $contract.targets) {
        foreach ($package in $row.packages) {
            $name = Get-P4kxAssetName -Target $row.target -Version $Version -Package $package
            $file = Get-Item -LiteralPath (Join-Path $AssetDirectory $name) -ErrorAction Stop
            if ($file.PSIsContainer -or $file.Length -le 0 -or ![StringComparer]::Ordinal.Equals($file.Name, $name)) {
                throw "The required native scan asset '$name' is not an exact non-empty file."
            }
            $file
        }
    }
}

function Test-P4kxScanInteger($Value) {
    return ($Value -is [int] -or $Value -is [long]) -and $Value -ge 0
}

function Assert-P4kxScanFields([Text.Json.JsonElement]$Element, [string[]]$Expected) {
    if ($Element.ValueKind -ne [Text.Json.JsonValueKind]::Object) {
        throw 'VirusTotal evidence requires a JSON object for the receipt and each package report.'
    }
    $names = @($Element.EnumerateObject() | ForEach-Object { $_.Name })
    if (!(Test-P4kxEvidenceStringSet $names $Expected)) {
        throw 'VirusTotal evidence has missing, duplicate or unexpected fields.'
    }
}

function Assert-P4kxReleaseScanEvidence(
    [string]$EvidencePath,
    [string]$AssetDirectory,
    [string]$Version,
    [string]$Revision,
    [string]$RunId
) {
    $assets = @(Get-P4kxReleaseScanAssets $AssetDirectory $Version)
    if ($Revision -cnotmatch '\A(?:[0-9a-f]{40}|[0-9a-f]{64})\z' -or $RunId -cnotmatch '\A[1-9][0-9]*\z') {
        throw 'Release scan verification requires the exact source revision and workflow run.'
    }
    $file = Get-Item -LiteralPath $EvidencePath -ErrorAction Stop
    $json = [IO.File]::ReadAllText($file.FullName, [Text.UTF8Encoding]::new($false, $true))
    $ordinal = [StringComparer]::Ordinal
    $rows = [Collections.Generic.Dictionary[string, string]]::new($ordinal)
    $document = $null
    try {
        $document = [Text.Json.JsonDocument]::Parse($json, [Text.Json.JsonDocumentOptions]::new())
        $evidence = $document.RootElement
        Assert-P4kxScanFields $evidence @('schema', 'version', 'revision', 'run_id', 'rows')
        $reports = $evidence.GetProperty('rows')
        if ($evidence.GetProperty('schema').GetInt32() -ne 1 -or
            !$ordinal.Equals($evidence.GetProperty('version').GetString(), $Version) -or
            !$ordinal.Equals($evidence.GetProperty('revision').GetString(), $Revision) -or
            !$ordinal.Equals($evidence.GetProperty('run_id').GetString(), $RunId) -or
            $reports.GetArrayLength() -ne $assets.Count) {
            throw 'VirusTotal evidence does not cover the exact release version, source, run and native package set.'
        }
        foreach ($row in $reports.EnumerateArray()) {
            Assert-P4kxScanFields $row @('name', 'sha256', 'engines', 'flagged')
            $name = $row.GetProperty('name').GetString()
            $sha256 = $row.GetProperty('sha256').GetString()
            $engines = $row.GetProperty('engines').GetInt64()
            $flagged = $row.GetProperty('flagged').GetInt64()
            if (!$name -or !(Test-P4kxEvidenceSha256 $sha256) -or
                $engines -le 0 -or $flagged -lt 0 -or $flagged -gt $engines -or
                !$rows.TryAdd($name, $sha256)) {
                throw 'VirusTotal evidence contains an invalid or duplicate package report.'
            }
        }
    } catch [Text.Json.JsonException], [InvalidOperationException], [FormatException] {
        throw "VirusTotal evidence contains invalid JSON or field types. $($_.Exception.Message)"
    } finally {
        if ($null -ne $document) { $document.Dispose() }
    }
    foreach ($asset in $assets) {
        if (-not $rows.ContainsKey($asset.Name)) {
            throw "VirusTotal evidence is missing the exact package '$($asset.Name)'."
        }
        $digest = (Get-FileHash -LiteralPath $asset.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        if (!$ordinal.Equals($rows[$asset.Name], $digest)) {
            throw "VirusTotal evidence does not identify the exact bytes of '$($asset.Name)'."
        }
    }
}
