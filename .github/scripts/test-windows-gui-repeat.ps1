# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

<#
.SYNOPSIS
Exercises GUI diagnostics using inert PE fixtures and a console child.
#>
param([Parameter(Mandatory)][string]$Directory)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-gui-repeat-driver.ps1')
. (Join-Path $PSScriptRoot 'windows-package-input-fixtures.ps1')

function Assert-Repeat([bool]$Condition, [string]$Message) {
    if (!$Condition) { throw $Message }
}

function Assert-Rejected([scriptblock]$Action, [string]$Pattern) {
    try { & $Action } catch {
        if ($_.Exception.Message -notmatch $Pattern) { throw }
        return
    }
    throw "Expected rejection matching $Pattern."
}

function New-TestBundle([string]$Root) {
    $env:P4KX_PACKAGE_TASK = $Root
    $env:P4KX_WINDOWS_INPUTS = Join-Path $Root 'inputs'
    $bundle = Join-Path $env:P4KX_WINDOWS_INPUTS "windows-build-$env:P4KX_TARGET"
    $null = New-P4kxSyntheticWindowsInputs $bundle $env:P4KX_TARGET $env:VERSION
    $name = Get-P4kxAssetName $env:P4KX_TARGET $env:VERSION 'portable-zip'
    $archive = Join-Path $bundle "package/$name"
    $payload = New-Item -ItemType Directory -Path (Join-Path $Root ($name -creplace '-portable\.zip\z',''))
    $bytes = [byte[]]::new(256)
    $bytes[0]=0x4d; $bytes[1]=0x5a; $bytes[60]=128; $bytes[128]=0x50; $bytes[129]=0x45
    [BitConverter]::GetBytes([uint16]$platform.pe_machine).CopyTo($bytes,132)
    foreach ($name in 'p4kx','p4kx-gui','p4kx-mcp') {
        $bytes[200]++
        [IO.File]::WriteAllBytes((Join-Path $payload.FullName "$name.exe"),$bytes)
    }
    @{target=$env:P4KX_TARGET;package='portable-zip'} | ConvertTo-Json | Set-Content "$payload/p4kx-distribution.json"
    @{target=$env:P4KX_TARGET;redistributables=@()} | ConvertTo-Json | Set-Content "$payload/windows-runtime.json"
    Set-Content "$payload/MICROSOFT-REDISTRIBUTABLE-NOTICE.txt" 'fixture'
    [IO.File]::Delete($archive)
    [IO.Compression.ZipFile]::CreateFromDirectory($payload.FullName,$archive,[IO.Compression.CompressionLevel]::Fastest,$true)
    @{
        version=$env:VERSION; target=$env:P4KX_TARGET; revision=$env:GITHUB_SHA
        archive_sha256=(Get-FileHash $archive).Hash.ToLowerInvariant()
        binaries=@(Get-P4kxApplicationBinaryEvidence $payload.FullName $platform)
    } | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $bundle 'validation/build.json')
    Write-P4kxWindowsInputInventory $bundle $env:P4KX_TARGET $env:VERSION
    return $bundle
}

$originalFactory = ${function:New-P4kxPackageProcess}
function New-P4kxPackageProcess($Executable,$Arguments,$Directory) {
    $process = & $originalFactory -Executable $Executable -Arguments $Arguments -Directory $Directory
    $process.StartInfo.FileName = [Environment]::ProcessPath
    foreach ($arg in '-NoProfile','-NonInteractive','-File',$child,'-Mode',$expectedMode,'-ProfilePath',$Directory,'-Behavior',$behavior) {
        $process.StartInfo.ArgumentList.Add([string]$arg)
    }
    return $process
}

function Test-FiveStarts([string]$ExpectedMode) {
    $null = New-TestBundle (Join-Path $Directory $ExpectedMode)
    $root = Join-Path $env:P4KX_PACKAGE_TASK 'gui-repeat'
    foreach ($index in 1..5) {
        if ($index -eq 2) {
            & ([Environment]::ProcessPath) -NoProfile -NonInteractive -File $entry -Mode $ExpectedMode -Index $index -Phase prepare
            if ($LASTEXITCODE) { throw 'Independent preparation failed.' }
        } else {
            Invoke-P4kxGuiRepeat $ExpectedMode $index prepare
        }
        $before = Get-Content "$root/evidence/$index-before.json" -Raw | ConvertFrom-Json
        Assert-Repeat ($before.diagnostic_only -and $before.phase -ceq 'before' -and $before.index -eq $index) 'Missing admission.'
        Assert-Repeat (!(Test-Path "$root/profile-$index")) 'Preparation must not run the process.'
        Invoke-P4kxGuiRepeat $ExpectedMode $index run
        $raw = Get-Content "$root/evidence/$index-after.json" -Raw
        $after = $raw | ConvertFrom-Json
        Assert-Repeat ($raw.Length -lt 4KB -and $raw -notmatch 'private|profile-|\.exe') 'Unexpected diagnostic content.'
        Assert-Repeat ($after.identity.mode -ceq $ExpectedMode -and $after.identity.attempt -ceq '2' -and
            $after.identity.package.gui_sha256 -ceq (Get-FileHash "$root/payload/p4kx-gui.exe").Hash.ToLowerInvariant()) 'Missing package binding.'
        $backend = if ($ExpectedMode -cne 'default') { 'dx12' }
        $presentation = if ($ExpectedMode -ceq 'visual') { 'Visual' }
        Assert-Repeat ([object]::Equals($after.identity.graphics.WGPU_BACKEND,$backend) -and
            [object]::Equals($after.identity.graphics.WGPU_DX12_PRESENTATION_SYSTEM,$presentation)) 'Unexpected graphics identity.'
        Assert-Repeat ($after.phase -ceq 'after' -and $after.result.status -ceq 'completed' -and
            $after.result.launched -and $after.result.exit_code -eq 0 -and $after.result.elapsed_ms -gt 0 -and
            $after.result.requested_utc -le $after.observed_utc) 'Missing successful closure.'
        Assert-Repeat (Test-Path "$root/profile-$index/visited") 'Child used an unexpected profile.'
        Assert-Rejected { Invoke-P4kxGuiRepeat $ExpectedMode $index run } 'already recorded'
    }
}

function Test-Rejections {
    $expectedMode = 'default'
    $bundle = New-TestBundle (Join-Path $Directory 'negative')
    $root = Join-Path $env:P4KX_PACKAGE_TASK 'gui-repeat'
    Invoke-P4kxGuiRepeat default 1 prepare
    Assert-Rejected { Invoke-P4kxGuiRepeat dx12 1 run } 'observation differ'
    Assert-Rejected { Invoke-P4kxGuiRepeat default 2 prepare } 'observation is missing'
    $env:GITHUB_RUN_ATTEMPT = '3'
    Assert-Rejected { Invoke-P4kxGuiRepeat default 1 run } 'observation differ'
    $env:GITHUB_RUN_ATTEMPT = '2'
    Set-Content "$root/payload/extra.dll" 'private'
    Assert-Rejected { Invoke-P4kxGuiRepeat default 1 run } 'DLL files'
    Remove-Item -LiteralPath "$root/payload/extra.dll"
    Assert-Repeat (!(Test-Path "$root/profile-1")) 'A failed binding launched the child.'
    $behavior = 'fail'
    Assert-Rejected { Invoke-P4kxGuiRepeat default 1 run } 'nonzero'
    $after = Get-Content "$root/evidence/1-after.json" -Raw | ConvertFrom-Json
    Assert-Repeat ($after.result.status -ceq 'failed' -and $after.result.exit_code -eq 17) 'The original exit was lost.'
    Assert-Rejected { Invoke-P4kxGuiRepeat default 2 prepare } 'did not finish successfully'
    $build = Join-Path $bundle 'validation/build.json'
    $metadata = Get-Content $build -Raw | ConvertFrom-Json
    $metadata.version = '0.1.0'
    $metadata | ConvertTo-Json -Depth 4 | Set-Content $build
    Assert-Rejected { Invoke-P4kxGuiRepeat default 2 prepare } 'digest differs'
    Write-P4kxWindowsInputInventory $bundle $env:P4KX_TARGET $env:VERSION
    Assert-Rejected { Invoke-P4kxGuiRepeat default 2 prepare } 'version'
    $metadata.version = $env:VERSION
    $metadata.archive_sha256 = '0' * 64
    $metadata | ConvertTo-Json -Depth 4 | Set-Content $build
    Write-P4kxWindowsInputInventory $bundle $env:P4KX_TARGET $env:VERSION
    Assert-Rejected { Invoke-P4kxGuiRepeat default 2 prepare } 'ZIP differs'
    $metadata.archive_sha256 = (Get-FileHash "$bundle/package/*.zip").Hash.ToLowerInvariant()
    $metadata.binaries[1].sha256 = '0' * 64
    $metadata | ConvertTo-Json -Depth 4 | Set-Content $build
    Write-P4kxWindowsInputInventory $bundle $env:P4KX_TARGET $env:VERSION
    Assert-Rejected { Invoke-P4kxGuiRepeat default 2 prepare } 'differs from its producer'
}

function Test-Bounds {
    $expectedMode = 'default'
    $behavior = 'wait'
    $profilePath = Join-Path $Directory 'timeout'
    $result = @{status='failed'}
    $graphics = Get-P4kxGuiGraphics default
    Assert-Rejected { Invoke-P4kxGuiDiagnosticProcess 'inert' $profilePath $graphics $result 10000 } 'GUI exit timeout'
    Assert-Repeat (Test-Path -LiteralPath (Join-Path $profilePath 'waiting') -PathType Leaf) 'The child timed out before it entered the wait branch.'
    Assert-Repeat ($result.launched -and $result.stage -ceq 'process-wait' -and $null -eq $result.exit_code) 'Incorrect timeout state.'
    Assert-Rejected { Invoke-P4kxGuiDiagnosticProcess 'inert' $profilePath $graphics $result } 'profile must be fresh'
    $path = Join-Path $Directory 'unsafe-portable.zip'
    $zip = [IO.Compression.ZipFile]::Open($path,[IO.Compression.ZipArchiveMode]::Create)
    try { $null = $zip.CreateEntry('unsafe/../escaped') } finally { $zip.Dispose() }
    Assert-Rejected { Expand-P4kxGuiPayload $path (Join-Path $Directory 'unsafe') } 'Unexpected portable'
}

$entry = Join-Path $PSScriptRoot 'windows-gui-repeat.ps1'
$platform = Get-P4kxCurrentPlatform
if (!$IsWindows -or [IO.Path]::GetFileName([Environment]::ProcessPath) -ine 'pwsh.exe') { throw 'Run with native Windows pwsh.' }
$Directory = (New-Item -ItemType Directory -Path $Directory).FullName
$child = Join-Path $Directory 'child.ps1'
@'
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Mode,
    [Parameter(Mandatory)][string]$ProfilePath,
    [Parameter(Mandatory)][ValidateSet('succeed','fail','wait')][string]$Behavior
)
$ErrorActionPreference='Stop'
if ($env:P4KX_SMOKE_FRAMES -cne '3' -or $env:P4KX_FOLDERS_ROOT -cne $ProfilePath -or $env:GITHUB_OUTPUT) { exit 31 }
if ($Mode -ceq 'default') {
    if (Test-Path Env:WGPU_BACKEND) { exit 32 }
} elseif ($env:WGPU_BACKEND -cne 'dx12') { exit 33 }
if ($Mode -ceq 'visual') {
    if ($env:WGPU_DX12_PRESENTATION_SYSTEM -cne 'Visual') { exit 34 }
} elseif (Test-Path Env:WGPU_DX12_PRESENTATION_SYSTEM) { exit 35 }
if ($Behavior -ceq 'wait') {
    $null = New-Item -ItemType File -Path (Join-Path $ProfilePath 'waiting')
    Start-Sleep -Seconds 60
    exit 35
}
$null = New-Item -ItemType File -Path (Join-Path $ProfilePath 'visited')
[Console]::Out.Write('private' * 100000)
[Console]::Error.Write('private' * 100000)
if ($Behavior -ceq 'fail') { exit 17 }
exit 0
'@ | Set-Content -LiteralPath $child
$settings = @{
    GITHUB_ACTIONS='true'; RUNNER_ENVIRONMENT='github-hosted'; GITHUB_JOB='diagnostic'
    GITHUB_RUN_ID='43'; GITHUB_RUN_ATTEMPT='2'; GITHUB_SHA=('a'*40); GITHUB_OUTPUT='private'
    ImageOS='test'; ImageVersion='1'; P4KX_TARGET=$platform.target; VERSION='0.5.0'
    WGPU_BACKEND='unexpected'; WGPU_DX12_PRESENTATION_SYSTEM='Hwnd'
    P4KX_PACKAGE_TASK=$null; P4KX_WINDOWS_INPUTS=$null
}
$saved = @{}
$behavior = 'succeed'
try {
    foreach ($key in $settings.Keys) {
        $saved[$key] = [Environment]::GetEnvironmentVariable($key)
        [Environment]::SetEnvironmentVariable($key,$settings[$key])
    }
    Test-FiveStarts default
    Test-FiveStarts dx12
    Test-FiveStarts visual
    Assert-Repeat ($env:WGPU_BACKEND -ceq 'unexpected' -and $env:WGPU_DX12_PRESENTATION_SYSTEM -ceq 'Hwnd') 'The parent graphics environment changed.'
    Test-Rejections
    Test-Bounds
    'PASS isolated GUI diagnostic launches, identity, failure, stream and timeout checks.'
} finally {
    foreach ($key in $saved.Keys) { [Environment]::SetEnvironmentVariable($key,$saved[$key]) }
}
