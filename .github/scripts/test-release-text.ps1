param(
    [Parameter(Mandatory)][hashtable]$Assembly,
    [Parameter(Mandatory)][string]$Scan,
    [Parameter(Mandatory)][string]$Changes,
    [Parameter(Mandatory)][string]$ScanText
)

$ErrorActionPreference = 'Stop'
$files = @(
    $Assembly.OutputNotesPath
    $Assembly.OutputReleaseBodyPath
    Join-Path $Assembly.AssetDirectory 'SHA256SUMS.txt'
    Join-Path $Assembly.AssetDirectory 'SHA3-512SUMS.txt'
)
$assembler = Join-Path $PSScriptRoot 'assemble-release.ps1'
$expected = @{}
foreach ($separator in "`n", "`r`n") {
    Set-Content -LiteralPath $Assembly.NotesPath -Value ($Changes.Replace("`n", $separator)) -NoNewline -Encoding utf8NoBOM
    Set-Content -LiteralPath $Scan -Value ("$ScanText`n`nSynthetic scan result.".Replace("`n", $separator)) -NoNewline -Encoding utf8NoBOM
    & $assembler @Assembly -VirusTotalNotePath $Scan | Out-Null
    foreach ($file in $files) {
        $bytes = [IO.File]::ReadAllBytes($file)
        $text = [Text.UTF8Encoding]::new($false, $true).GetString($bytes)
        if ($text.StartsWith([char]0xfeff) -or $text.Contains("`r") -or !$text.EndsWith("`n") -or $text.EndsWith("`n`n")) {
            throw "Expected UTF-8 without BOM, LF separators and one final newline in '$file'."
        }
        $hash = (Get-FileHash -LiteralPath $file).Hash
        if ($expected.ContainsKey($file) -and $hash -cne $expected[$file]) {
            throw "Input line endings changed '$file'."
        }
        $expected[$file] = $hash
    }
}
