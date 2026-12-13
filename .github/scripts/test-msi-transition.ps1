# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

<#
.SYNOPSIS
Checks native MSI admission and transition recording with inert bundles and simulated installed snapshots.
#>
param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-transition.ps1')
. (Join-Path $PSScriptRoot 'msi-comparison-inputs.ps1')
. (Join-Path $PSScriptRoot 'windows-package-input-fixtures.ps1')

<#
.SYNOPSIS
Requires the intended validation error for each corrupted input.
#>
function Assert-Rejected([scriptblock]$Action, [string]$Message) {
    try { & $Action }
    catch {
        if ($_.Exception.Message -cne $Message) { throw }
        return
    }
    throw "Expected rejection with '$Message'."
}

<#
.SYNOPSIS
Seals an inert Windows producer with matching portable metadata.
#>
function New-TestBundle([string]$Target) {
    $bundle = Join-Path $env:P4KX_WINDOWS_INPUTS "windows-build-$Target"
    $null = New-P4kxSyntheticWindowsInputs $bundle $Target $env:VERSION
    $zip = Join-Path $bundle ('package/' + (Get-P4kxAssetName $Target $env:VERSION 'portable-zip'))
    $build = @{
        target=$Target; version=$env:VERSION; revision=$env:GITHUB_SHA
        archive_sha256=(Get-FileHash -LiteralPath $zip).Hash.ToLowerInvariant()
        binaries=@(foreach ($name in 'p4kx.exe','p4kx-gui.exe','p4kx-mcp.exe') {
            @{name=$name; sha256=('b' * 64)}
        })
    }
    $metadata = Join-Path $bundle 'validation/build.json'
    $build | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $metadata
    Write-P4kxWindowsInputInventory $bundle $Target $env:VERSION
    return @{
        root=$bundle; platform=(Get-P4kxPlatform -Target $Target); build=$build; metadata=$metadata; zip=$zip
        msi="$bundle/package/$(Get-P4kxAssetName $Target $env:VERSION 'msi')"
        next="$bundle/validation/next.msi"
    }
}

<#
.SYNOPSIS
Checks native admission across attempts and rejects substitutions.
#>
function Test-NativeAdmission($Native, $Other) {
    $env:GITHUB_RUN_ATTEMPT = '2'
    $manifest = Join-Path $Native.root 'windows-package-inputs.json'
    $actual = Read-P4kxMsiProducer $Native.platform $Native.msi $Native.next
    if ($actual.manifest -cne (Get-FileHash $manifest).Hash.ToLowerInvariant() -or $actual.attempt -cne '1' -or
        $actual.archive -cne $Native.zip -or $actual.archive_sha256 -cne $Native.build.archive_sha256 -or
        ($actual.binaries.name -join ',') -cne ($Native.build.binaries.name -join ',')) {
        throw 'Native admission lost producer identity across attempts.'
    }
    $replacement = Read-P4kxMsiProducer $Other.platform $Other.msi
    if ($replacement.archive -cne $Other.zip) { throw 'The replacement used the host producer.' }

    $wrongPath = 'The MSI invocation differs from the admitted native bundle.'
    $copy = Copy-Item -LiteralPath $Native.msi -Destination $env:P4KX_PACKAGE_TASK -PassThru
    Assert-Rejected { Read-P4kxMsiProducer $Native.platform $copy.FullName $Native.next } $wrongPath
    Assert-Rejected { Read-P4kxMsiProducer $Native.platform $Native.msi $Other.next } $wrongPath
    $saved = $env:P4KX_WINDOWS_INPUTS
    $env:P4KX_WINDOWS_INPUTS = $env:P4KX_PACKAGE_TASK
    Assert-Rejected { Read-P4kxMsiProducer $Native.platform $Native.msi } $wrongPath
    $env:P4KX_WINDOWS_INPUTS = $saved

    $raw = [IO.File]::ReadAllBytes($Native.next)
    Set-Content -LiteralPath $Native.next 'changed'
    Assert-Rejected { Read-P4kxMsiProducer $Native.platform $Native.msi $Native.next } 'Native package digest differs for validation/next.msi'
    [IO.File]::WriteAllBytes($Native.next, $raw)
    foreach ($key in 'version','target','revision','archive_sha256') {
        $invalid = $Native.build.Clone()
        $invalid[$key] = $Other.build[$key] + '-wrong'
        $invalid | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $Native.metadata
        Write-P4kxWindowsInputInventory $Native.root $env:P4KX_TARGET $env:VERSION
        Assert-Rejected { Read-P4kxMsiProducer $Native.platform $Native.msi $Native.next } 'The native producer, version, revision or ZIP differs.'
    }
    $Native.build | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $Native.metadata
    Write-P4kxWindowsInputInventory $Native.root $env:P4KX_TARGET $env:VERSION
}

<#
.SYNOPSIS
Binds both CPU bundles to the selected comparison and its source run.
#>
function Test-ComparisonAdmission($Native, $Other) {
    $env:MSI_COMPARISON_SOURCE_RUN = $env:GITHUB_RUN_ID
    $env:GITHUB_RUN_ID = '456'
    $env:GITHUB_RUN_ATTEMPT = '1'
    $path = Join-Path $env:P4KX_PACKAGE_TASK 'comparison-inputs.json'
    $record = @{
        run=$env:GITHUB_RUN_ID; attempt=$env:GITHUB_RUN_ATTEMPT; revision=$env:GITHUB_SHA
        producer_run=$env:MSI_COMPARISON_SOURCE_RUN; target=$env:P4KX_TARGET; manifests=@{}
    }
    foreach ($inputBundle in $Native,$Other) {
        $target = $inputBundle.platform.target
        Write-P4kxMsiComparisonInventory $inputBundle.root $target $env:MSI_COMPARISON_SOURCE_RUN $env:VERSION
        $manifest = Join-Path $inputBundle.root 'msi-comparison-inputs.json'
        $record.manifests[$target] = (Get-FileHash $manifest).Hash.ToLowerInvariant()
    }
    $readNative = { Read-P4kxMsiProducer $Native.platform $Native.msi $Native.next }
    foreach ($leg in 'observed','synchronous') {
        $record.leg = $leg
        $env:MSI_COMPARISON_LEG = $leg
        $record | ConvertTo-Json | Set-Content -LiteralPath $path
        $actual = & $readNative
        $replacement = Read-P4kxMsiProducer $Other.platform $Other.msi
        if ($actual.manifest -cne $record.manifests[$env:P4KX_TARGET] -or
            $replacement.manifest -cne $record.manifests[$Other.platform.target]) {
            throw "Comparison selected the wrong producer for $leg."
        }
    }
    foreach ($key in 'run','attempt','revision','producer_run','target','leg') {
        $invalid = $record.Clone()
        $invalid[$key] += '-wrong'
        $invalid | ConvertTo-Json | Set-Content -LiteralPath $path
        Assert-Rejected $readNative "MSI comparison differs at $key."
    }
    $alternate = New-Item -ItemType Directory -Path (Join-Path $env:P4KX_PACKAGE_TASK 'alternate')
    $env:P4KX_PACKAGE_TASK = $alternate.FullName
    $invalid = $record.Clone()
    $invalid.run = '789'
    $invalid | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $alternate.FullName 'comparison-inputs.json')
    Assert-Rejected $readNative 'MSI comparison differs at run.'
    $env:P4KX_PACKAGE_TASK = Split-Path -Parent $path

    $record.manifests[$Other.platform.target] = $record.manifests[$env:P4KX_TARGET]
    $record | ConvertTo-Json | Set-Content -LiteralPath $path
    Assert-Rejected { Read-P4kxMsiProducer $Other.platform $Other.msi } 'Comparison bundle changed.'
    $env:MSI_COMPARISON_SOURCE_RUN = '999'
    Assert-Rejected $readNative 'Native package identity differs for producer_run.'
    $env:MSI_COMPARISON_SOURCE_RUN = $null
    Assert-Rejected $readNative 'Invalid MSI comparison identity.'
    $env:MSI_COMPARISON_SOURCE_RUN = $record.producer_run
    $env:MSI_COMPARISON_LEG = 'unknown'
    Assert-Rejected $readNative 'Invalid MSI comparison identity.'
}

<#
.SYNOPSIS
Creates a complete installed state for one synthetic CPU.
#>
function New-TestSnapshot([string]$Target, [string]$Digest) {
    return @{
        schema=1; target=$Target; folder_acl_sha256=('a' * 64)
        shortcut=@{target='p4kx-gui.exe'; working_directory='.'; arguments=''; acl_sha256=('b' * 64)}
        files=@(foreach ($name in 'p4kx-distribution.json','p4kx-gui.exe','p4kx-mcp.exe','p4kx.exe','windows-runtime.json') {
            @{name=$name; sha256=$Digest; acl_sha256=('c' * 64)}
        })
    }
}

<#
.SYNOPSIS
Rejects missing, ambiguous or malformed runtime evidence at the callback boundary.
#>
function Test-InvalidExercise($Context, $Rows, $Params) {
    $valid = @{runtime='cli-mcp'; runtime_sha256=('a' * 64)}
    $countError = 'Expected exactly one MSI runtime result.'
    Assert-Rejected { Add-P4kxMsiTransition $Context $Rows 'empty' $Params {} } $countError
    Assert-Rejected { Add-P4kxMsiTransition $Context $Rows 'multiple' $Params { $valid; $valid } } $countError
    Assert-Rejected {
        Add-P4kxMsiTransition $Context $Rows 'extra' $Params { $valid + @{unexpected=$true} }
    } 'Missing or unexpected MSI evidence field.'
    Assert-Rejected {
        Add-P4kxMsiTransition $Context $Rows 'missing' $Params { @{runtime='cli-mcp'} }
    } 'Missing or unexpected MSI evidence field.'
    foreach ($badMode in 'state-only','CLI-MCP','executed',@('cli-mcp')) {
        Assert-Rejected {
            Add-P4kxMsiTransition $Context $Rows 'bad-mode' $Params { @{runtime=$badMode; runtime_sha256=$valid.runtime_sha256} }
        } 'Invalid MSI runtime mode.'
    }
    foreach ($badHash in $null,('A' * 64),('a' * 63),(('a' * 64) + [char]10),@('a' * 64)) {
        Assert-Rejected {
            Add-P4kxMsiTransition $Context $Rows 'bad-hash' $Params { @{runtime='cli-mcp'; runtime_sha256=$badHash} }
        } 'Invalid installed state digest.'
    }
}

<#
.SYNOPSIS
Checks transition recording with independent snapshots for each capture.
#>
function Test-Transitions([string]$Native, [string]$Other) {
    function Get-P4kxMsiInstalledState($Source, $Platform) {
        $Source.reads++
        if ($Source.fail) { throw 'Capture failed.' }
        return ($Source.current | ConvertTo-Json -Depth 5 | ConvertFrom-Json -AsHashtable)
    }
    $rows = [Collections.Generic.List[object]]::new()
    $fixture = @{reads=0; calls=@(); current=(New-TestSnapshot $Native ('d' * 64))}
    $context = New-P4kxMsiPhaseContext $root $Native
    $params = @{Source=$fixture; Platform=@{target=$Native}}
    $full = @{runtime='cli-mcp-gui'; runtime_sha256=('a' * 64)}
    $headless = [ordered]@{runtime='cli-mcp'; runtime_sha256=('b' * 64)}
    $run = {
        param($Name)
        $fixture.calls += $Name
        if ($Name -ceq 'installed') { return $full }
        return $headless
    }
    Add-P4kxMsiTransition $context $rows 'installed' $params $run
    $fixture.current = New-TestSnapshot $Other ('e' * 64)
    $params.Platform.target = $Other
    Add-P4kxMsiTransition $context $rows 'amd64-compatibility-install' $params
    $params.Platform.target = $Native
    $fixture.current = New-TestSnapshot $Native ('d' * 64)
    Add-P4kxMsiTransition $context $rows 'native-replacement' $params $run
    if ($fixture.reads -ne 5 -or ($fixture.calls -join ',') -cne 'installed,native-replacement' -or
        ($rows.phase -join ',') -cne 'installed,amd64-compatibility-install,native-replacement' -or
        ($rows.runtime -join ',') -cne 'cli-mcp-gui,state-only,cli-mcp' -or
        $rows[0].runtime_sha256 -cne $full.runtime_sha256 -or $rows[2].runtime_sha256 -cne $headless.runtime_sha256 -or
        !$rows[1].Contains('runtime_sha256') -or $null -ne $rows[1].runtime_sha256 -or
        ($rows.state.target -join ',') -cne "$Native,$Other,$Native") {
        throw 'Transition capture, exercise or per-CPU identity differs.'
    }
    $before = ConvertTo-Json -InputObject $rows -Depth 7
    Test-InvalidExercise $context $rows $params
    Assert-Rejected { Add-P4kxMsiTransition $context $rows 'exercise' $params { throw 'Exercise failed.' } } 'Exercise failed.'
    Assert-Rejected { Add-P4kxMsiTransition $context $rows 'post-read' $params { $fixture.fail=$true; $headless } } 'Capture failed.'
    $fixture.fail=$false
    Assert-Rejected {
        Add-P4kxMsiTransition $context $rows 'changed' $params { $fixture.current.files[0].sha256='f' * 64; $headless }
    } 'Installed MSI file 0 differs at sha256.'
    $fixture.current = New-TestSnapshot $Other ('e' * 64)
    $params.Platform.target = $Other
    $fixture.current.folder_acl_sha256 = 'f' * 64
    Assert-Rejected { Add-P4kxMsiTransition $context $rows 'before' $params $run } 'MSI directory permissions changed.'
    $events = @(Get-Content -LiteralPath $context.journal | ConvertFrom-Json)
    $ends = @($events | Where-Object status -CEQ 'end' | ForEach-Object phase)
    $errors = @($events | Where-Object status -CEQ 'error' | ForEach-Object phase)
    if ($context.active.Count -or 'state/installed/after-runtime' -cnotin $ends -or
        'state/native-replacement/after-runtime' -cnotin $ends -or 'state/changed/after-runtime' -cnotin $errors -or
        'state/amd64-compatibility-install/check' -cnotin $ends -or 'state/amd64-compatibility-install/after-runtime' -cin $ends -or
        'state/post-read/after-runtime' -cnotin $errors -or 'state/before/check' -cnotin $errors) {
        throw 'Transition journal lost a check, failure or execution boundary.'
    }
    if ($fixture.calls.Count -ne 2 -or (ConvertTo-Json -InputObject $rows -Depth 7) -cne $before) {
        throw 'A rejected transition ran prematurely or changed the recorded evidence.'
    }
}

$root = (New-Item -ItemType Directory -Path $Directory).FullName
$settings = @{
    GITHUB_SHA=('a' * 40); GITHUB_RUN_ID='123'; GITHUB_RUN_ATTEMPT='1'; VERSION='0.5.0'
    P4KX_TARGET='aarch64-pc-windows-msvc'; P4KX_PACKAGE_TASK=$root; P4KX_WINDOWS_INPUTS=(Join-Path $root 'native inputs')
    MSI_COMPARISON_LEG=$null; MSI_COMPARISON_SOURCE_RUN=$null
}
$savedEnvironment = @{}
try {
    foreach ($key in $settings.Keys) {
        $savedEnvironment[$key] = [Environment]::GetEnvironmentVariable($key)
        [Environment]::SetEnvironmentVariable($key, $settings[$key])
    }
    $native = New-TestBundle $env:P4KX_TARGET
    $other = New-TestBundle 'x86_64-pc-windows-msvc'
    Test-NativeAdmission $native $other
    Test-ComparisonAdmission $native $other
    Test-Transitions $native.platform.target $other.platform.target
    Write-Host 'MSI producer admission and transition checks passed.'
} finally {
    foreach ($key in $savedEnvironment.Keys) {
        [Environment]::SetEnvironmentVariable($key, $savedEnvironment[$key])
    }
}
