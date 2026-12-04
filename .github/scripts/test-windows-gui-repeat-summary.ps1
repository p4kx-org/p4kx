# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

<#
.SYNOPSIS
Checks the external report against the producer format and interrupted or inconsistent sequences.
#>
param([string]$Directory = $env:RUNNER_TEMP)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-gui-repeat-driver.ps1')
$scriptPath = Join-Path $PSScriptRoot 'windows-gui-repeat-summary.ps1'
$root = Join-Path $Directory ("gui-summary-" + [guid]::NewGuid().ToString('N'))
$artifacts = Join-Path $root 'observations'
$null = New-Item -ItemType Directory -Path $artifacts
$environment = @{
    GITHUB_RUN_ID='321'; GITHUB_RUN_ATTEMPT='2'; GITHUB_SHA=('a' * 40)
    GITHUB_STEP_SUMMARY=(Join-Path $root 'summary.md')
}

function New-Sequence($Target, $Architecture, $Mode, $Image, $Digest) {
    $id = @{
        revision=$env:GITHUB_SHA; run=$env:GITHUB_RUN_ID; attempt=$env:GITHUB_RUN_ATTEMPT
        job='gui-repeat'; target=$Target; mode=$Mode; graphics=Get-P4kxGuiGraphics $Mode
        os_version='10.0.26100.0'; process_arch=$Architecture; image_os='win25'; image_version=$Image
        package=@{
            version='0.5.0'; producer_attempt='1'; manifest_sha256=('1'*64)
            archive_sha256=$Digest; gui_sha256=('2'*64); payload_sha256=('3'*64)
        }
    }
    foreach ($index in 1..5) {
        foreach ($phase in 'before','after') {
            $folder = Join-Path $artifacts "windows-gui-repeat-2-$Target-$Mode-$index-$phase"
            $null = New-Item -ItemType Directory -Path $folder
            $result = if ($phase -eq 'after') {
                @{status='completed';stage='exit';requested_utc=[DateTimeOffset]::UtcNow.ToString('o');launched=$true;exit_code=0;elapsed_ms=25}
            }
            Write-P4kxGuiObservation (Join-Path $folder "$index-$phase.json") $id $index $phase $result
        }
    }
}

function Assert-Summary([bool]$Success, [string[]]$Expected, [string]$InputRoot=$artifacts) {
    [IO.File]::WriteAllText($env:GITHUB_STEP_SUMMARY,'')
    $passed = $true
    $output = [Collections.Generic.List[string]]::new()
    try { & $scriptPath -Directory $InputRoot | ForEach-Object { $output.Add($_) } }
    catch { $passed = $false; $output.Add($_.Exception.Message) }
    $summary = [IO.File]::ReadAllText($env:GITHUB_STEP_SUMMARY)
    if ($passed -ne $Success -or !$summary -or "$output $summary".Contains('private-fixture')) {
        throw "Wrong status, missing summary or leaked artifact data. $output"
    }
    foreach ($token in $Expected) {
        if (!$summary.Contains($token)) { throw "Missing diagnostic '$token'. $summary" }
    }
}

function Test-Invalid([scriptblock]$Change) {
    $copy = $original | ConvertFrom-Json -AsHashtable -DateKind String
    & $Change $copy
    [IO.File]::WriteAllText($file,($copy | ConvertTo-Json -Compress -Depth 6))
    Assert-Summary $false @('invalid 5-after','Arm64 packages same')
}

$saved = @{}
try {
    foreach ($key in $environment.Keys) {
        $saved[$key] = [Environment]::GetEnvironmentVariable($key)
        [Environment]::SetEnvironmentVariable($key,$environment[$key])
    }
    Assert-Summary $false @('missing 1-before','missing 5-after') (Join-Path $root 'absent')
    foreach ($mode in 'default','dx12','visual') {
        New-Sequence 'x86_64-pc-windows-msvc' X64 $mode 'private-fixture' ('4'*64)
        $image = if ($mode -eq 'visual') { '20261204.2' } else { '20261204.1' }
        New-Sequence 'aarch64-pc-windows-msvc' Arm64 $mode $image ('5'*64)
    }
    Assert-Summary $true @('X64 packages same, images same','Arm64 packages same, images different','5 (25 ms)')
    $folder = Join-Path $artifacts 'windows-gui-repeat-2-x86_64-pc-windows-msvc-visual-5-after'
    $file = Join-Path $folder '5-after.json'
    $original = [IO.File]::ReadAllText($file)
    Test-Invalid { param($v) $v.identity.run='322' }
    Test-Invalid { param($v) $v.identity.attempt='1' }
    Test-Invalid { param($v) $v.identity.revision='b'*40 }
    Test-Invalid { param($v) $v.identity.target='aarch64-pc-windows-msvc' }
    Test-Invalid { param($v) $v.identity.graphics.WGPU_DX12_PRESENTATION_SYSTEM=$null }
    Test-Invalid { param($v) $v.index=4 }
    Test-Invalid { param($v) $v.result.exit_code=17 }
    Test-Invalid { param($v) $v.result.launched='true' }
    Test-Invalid { param($v) $v.result.stage='private-fixture' }
    Test-Invalid { param($v) $v.identity.image_version='https://private-fixture' }
    Test-Invalid { param($v) $v.identity.package.producer_attempt='3' }
    Test-Invalid { param($v) $v.identity.package.gui_sha256='6'*64 }
    Test-Invalid { param($v) $v.observed_utc='2000-01-01T00:00:00.0000000+00:00' }
    foreach ($bad in 'private-fixture',('x'*4097),('{"schema":1,'+$original.Substring(1))) {
        [IO.File]::WriteAllText($file,$bad)
        Assert-Summary $false @('invalid 5-after')
    }
    $failure = $original | ConvertFrom-Json -AsHashtable -DateKind String
    $failure.result.status='failed'
    $failure.result.stage='output-eof'
    [IO.File]::WriteAllText($file,($failure | ConvertTo-Json -Compress -Depth 6))
    Assert-Summary $false @('failed 5 at output-eof','exit 0) | 4 (25 ms)')
    $held = Join-Path $root 'held'
    Move-Item -LiteralPath $folder -Destination $held
    Assert-Summary $false @('missing 5-after','4 (25 ms)')
    Move-Item -LiteralPath $held -Destination $folder
    [IO.File]::WriteAllText($file,$original)
    $extra = New-Item -ItemType Directory -Path (Join-Path $artifacts 'private-fixture')
    Assert-Summary $false @('Unexpected artifacts')
    Move-Item -LiteralPath $extra.FullName -Destination $held
    foreach ($item in (Get-ChildItem -LiteralPath $artifacts -Filter '*-visual-*' | Where-Object Name -like '*-x86_64-*')) {
        $path = (Get-ChildItem -LiteralPath $item.FullName).FullName
        $text = [IO.File]::ReadAllText($path).Replace(('4'*64),('7'*64))
        [IO.File]::WriteAllText($path,$text)
    }
    Assert-Summary $false @('X64 packages different')
} finally {
    foreach ($key in $saved.Keys) { [Environment]::SetEnvironmentVariable($key,$saved[$key]) }
}
