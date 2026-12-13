param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')
. (Join-Path $PSScriptRoot 'native-evidence.ps1')
. (Join-Path $PSScriptRoot 'native-test-fixtures.ps1')
. (Join-Path $PSScriptRoot 'binary-machine.ps1')
. (Join-Path $PSScriptRoot 'linux-window-smoke-report.ps1')
New-Item -ItemType Directory -Path $Directory -Force | Out-Null
$contract = Get-P4kxPlatformContract
$revision = 'a' * 40
. (Join-Path $PSScriptRoot 'macho-test-image.ps1')
$pins = & (Join-Path $PSScriptRoot 'check-build-tools.ps1')
$compiler = ($pins | Where-Object { $_.StartsWith('rust-version=') }).Substring('rust-version='.Length)
$nextest = ($pins | Where-Object { $_.StartsWith('nextest-version=') }).Substring('nextest-version='.Length)

foreach ($row in $contract.targets) {
    $bytes = [byte[]]::new(256)
    $machine = Get-P4kxNativeMachine -Platform $row
    if ($row.os -eq 'windows') {
        [BitConverter]::GetBytes([uint16]0x5a4d).CopyTo($bytes, 0)
        [BitConverter]::GetBytes([uint32]128).CopyTo($bytes, 0x3c)
        [BitConverter]::GetBytes([uint32]0x00004550).CopyTo($bytes, 128)
        [BitConverter]::GetBytes([uint16]$machine).CopyTo($bytes, 132)
    } elseif ($row.os -ceq 'macos') {
        $bytes = New-P4kxMachOTestImage -Machine $machine
    } else {
        [BitConverter]::GetBytes([uint32]0x464c457f).CopyTo($bytes, 0)
        $bytes[4] = 2
        $bytes[5] = 1
        [BitConverter]::GetBytes([uint16]$machine).CopyTo($bytes, 18)
    }
    $path = Join-Path $Directory "$($row.target).bin"
    [IO.File]::WriteAllBytes($path, $bytes)
    if ((Get-ImageMachine -Path $path -Os $row.os) -ne $machine) { throw 'Machine identity mismatch.' }
    if ($row.os -ceq 'macos') { Test-P4kxMachOImages -Directory $Directory -Platform $row }
    $bytes[0] = 0
    [IO.File]::WriteAllBytes($path, $bytes)
    $rejected = $false
    try { Get-ImageMachine -Path $path -Os $row.os | Out-Null } catch { $rejected = $true }
    if (-not $rejected) { throw 'Malformed binary was accepted.' }

    $baseline = New-P4kxTestEvidence -Platform $row -Version '0.5.0' -Revision $revision -Compiler $compiler -Nextest $nextest
    Assert-P4kxArchiveEvidence -Metadata $baseline -Platform $row -Revision $revision -Compiler $compiler -Nextest $nextest -ArchiveHash ('b' * 64)
    Assert-P4kxRuntimeEvidence -Metadata $baseline -Platform $row -Version '0.5.0' -Revision $revision -ExpectedRunId '1'
    $decoded = $baseline | ConvertTo-Json -Depth 8 | ConvertFrom-Json
    Assert-P4kxArchiveEvidence $decoded $row $revision $compiler $nextest ('b' * 64)
    Assert-P4kxRuntimeEvidence $decoded $row '0.5.0' $revision '1'
    foreach ($mutation in @(
        { param($m) $m.version = @('0.5.0') },
        { param($m) $m.scope = $true },
        { param($m) $m.revision = @() },
        { param($m) $m.runtime = @($m.runtime) },
        { param($m) $m.runtime.gui_frames = @() },
        { param($m) $m.runtime.cli_list = @('success') },
        { param($m) $m.runtime.mcp_read = $true },
        { param($m) $m.runtime.mcp_tools = 'suc' + [char]0 + 'cess' },
        { param($m) $m.runtime | Add-Member -NotePropertyName no_audio_device -NotePropertyValue @('success') },
        { param($m) $m.device_checks = @($m.device_checks) },
        { param($m) $m.device_checks.file_dialogs = @('not_checked') },
        { param($m) $m.PSObject.Properties.Remove('workflow_attempt') },
        { param($m) $m.workflow_attempt = 1 },
        { param($m) $m.workflow_attempt = '0' },
        { param($m) $m.workflow_attempt = 'not-an-attempt' }
    )) {
        $changed = $baseline | ConvertTo-Json -Depth 8 | ConvertFrom-Json
        & $mutation $changed
        $rejected = $false
        $decoded = $changed | ConvertTo-Json -Depth 8 | ConvertFrom-Json
        try { Assert-P4kxRuntimeEvidence $decoded $row '0.5.0' $revision } catch { $rejected = $true }
        if (-not $rejected) { throw "Invalid native runtime evidence was accepted ($mutation)." }
    }
    foreach ($mutation in @(
        { param($m) $m.schema = $true },
        { param($m) $m.schema = '1' },
        { param($m) $m.schema = 1.0 },
        { param($m) $m.target = @($m.target) },
        { param($m) $m.target = 'wrong-architecture' },
        { param($m) $m.os = if ($m.os -ceq 'windows') { 'linux' } else { 'windows' } },
        { param($m) $m.arch = if ($m.arch -ceq 'amd64') { 'arm64' } else { 'amd64' } },
        { param($m) $m.PSObject.Properties.Remove('os') },
        { param($m) $m.PSObject.Properties.Remove('arch') },
        { param($m) $m.compiler_host = 'wrong-host' },
        { param($m) $m.archive_sha256 = 'd' * 64 },
        { param($m) $m.revision = 'd' * 40 },
        { param($m) $m.compiler = @() },
        { param($m) $m.archive_sha256 = @($m.archive_sha256) },
        { param($m) $m.binaries[0].sha256 = @() },
        { param($m) $m.binaries[0].sha256 += [char]10 },
        { param($m) $m.binaries[0].machine = [string]$m.binaries[0].machine },
        { param($m) $m.binaries[0].machine = $true },
        { param($m) $m.binaries[0].machine = 0 },
        { param($m) $m.binaries[0].name = @('p4kx') },
        { param($m) $m.binaries[0] = @($m.binaries[0]) },
        { param($m) $m.binaries[0].name = 'p4kx,p4kx-gui'; $m.binaries = @($m.binaries[0,2]) },
        { param($m) $m.binaries[0].name = 'p4kx-mcp' }
    )) {
        $changed = $baseline | ConvertTo-Json -Depth 8 | ConvertFrom-Json
        & $mutation $changed
        $rejected = $false
        $decoded = $changed | ConvertTo-Json -Depth 8 | ConvertFrom-Json
        try { Assert-P4kxArchiveEvidence $decoded $row $revision $compiler $nextest ('b' * 64) } catch { $rejected = $true }
        if (-not $rejected) { throw "Mismatched native archive evidence was accepted ($mutation)." }
    }
    if ($row.os -ceq 'macos') {
        foreach ($mutation in @(
            { param($m) $m.binaries[0].min_os = '26.1.0' },
            { param($m) $m.binaries[0].cpu_subtype = 2 },
            { param($m) $m.binaries[0].platform = 2 },
            { param($m) $m.build_host.os_version = '15.7.1' },
            { param($m) $m.build_host.architecture = 'x64' }
        )) {
            $changed = $baseline | ConvertTo-Json -Depth 8 | ConvertFrom-Json
            & $mutation $changed
            $rejected = $false
            try { Assert-P4kxArchiveEvidence -Metadata $changed -Platform $row -Revision $revision -Compiler $compiler -Nextest $nextest -ArchiveHash ('b' * 64) } catch { $rejected = $true }
            if (-not $rejected) { throw 'Mismatched macOS host or Mach-O archive evidence was accepted.' }
        }
        foreach ($mutation in @(
            { param($m) $m.runtime_host.os_build = 'unknown' },
            { param($m) $m.runtime.metal_adapter = 'skipped' },
            { param($m) $m.runtime.PSObject.Properties.Remove('metal_adapter') }
        )) {
            $changed = $baseline | ConvertTo-Json -Depth 8 | ConvertFrom-Json
            & $mutation $changed
            $rejected = $false
            try { Assert-P4kxRuntimeEvidence -Metadata $changed -Platform $row -Version '0.5.0' -Revision $revision } catch { $rejected = $true }
            if (-not $rejected) { throw 'Incomplete macOS native runtime evidence was accepted.' }
        }
    }
    $baseline.runtime.cli_convert = 'skipped'
    $rejected = $false
    try { Assert-P4kxRuntimeEvidence -Metadata $baseline -Platform $row -Version '0.5.0' -Revision $revision } catch { $rejected = $true }
    if (-not $rejected) { throw 'Skipped native runtime check was accepted.' }
}
function Test-P4kxPackageObjectReceipt($Recorder, $Target, $Directory, $MetadataPath, $Reference, $Smoke) {
    $packageDir = Join-Path $Directory 'native-package-receipt'
    $null = New-Item -ItemType Directory -Path $packageDir -Force
    $receipt = Join-Path $packageDir 'runtime.json'
    $expected = (Get-FileHash -LiteralPath $Reference).Hash
    $record = Get-Content -LiteralPath $MetadataPath -Raw | ConvertFrom-Json
    $package = @{ Target = $Target; PackageMetadata = $record; SmokeOutcomes = $Smoke; OutputPath = $receipt }
    & $Recorder @package | Out-Null
    if ((Get-FileHash -LiteralPath $receipt).Hash -cne $expected -or
        @(Get-ChildItem -LiteralPath $packageDir -Force).Count -ne 1 -or $record.PSObject.Properties['runtime']) {
        throw 'In-memory package evidence must produce only the equivalent final receipt and preserve its input.'
    }
    $package.SmokeOutcomes = @{} + $Smoke
    foreach ($outcome in 'skipped', @(), @('success'), $true) {
        $package.SmokeOutcomes.cli_convert = $outcome
        $rejected = $false
        try { & $Recorder @package | Out-Null } catch {
            if ($_.Exception.Message -notlike "*'cli_convert' was missing*") { throw }
            $rejected = $true
        }
        if (!$rejected -or (Get-FileHash -LiteralPath $receipt).Hash -cne $expected) {
            throw 'Incomplete in-memory package checks must leave the verified receipt untouched.'
        }
    }
}

function Test-P4kxNativeAudioReceipt($Platform, $Directory) {
    $metadata = New-P4kxTestEvidence -Platform $Platform -Version '0.5.0' -Revision $revision -Compiler $compiler -Nextest $nextest
    foreach ($field in @('runtime', 'scope', 'device_checks', 'workflow_run', 'workflow_attempt', 'runtime_host')) {
        $metadata.PSObject.Properties.Remove($field)
    }
    $metadataPath = Join-Path $Directory 'native-audio-archive.json'
    $outputPath = Join-Path $Directory 'native-audio-runtime.json'
    $metadata | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $metadataPath
    $recorder = Join-Path $PSScriptRoot 'record-native-runtime.ps1'
    $arguments = @{ Target = $Platform.target; MetadataPath = $metadataPath; OutputPath = $outputPath }
    $environment = [ordered]@{
        GITHUB_SERVER_URL = 'https://github.com'; GITHUB_REPOSITORY = 'p4kx-org/p4kx'
        GITHUB_RUN_ID = '182'; GITHUB_RUN_ATTEMPT = '3'; GITHUB_SHA = $revision
        NO_AUDIO_DEVICE_OUTCOME = 'success'
    }
    $smoke = [ordered]@{}
    foreach ($check in Get-P4kxRuntimeChecks -Platform $Platform) {
        $environment["$($check.ToUpperInvariant())_OUTCOME"] = 'success'
        $smoke[$check] = 'success'
    }
    $prior = @{}
    try {
        foreach ($name in $environment.Keys) {
            $prior[$name] = [Environment]::GetEnvironmentVariable($name)
            [Environment]::SetEnvironmentVariable($name, $environment[$name])
        }
        & $recorder @arguments -NoAudioDeviceOutcome success | Out-Null
        $result = Get-Content -LiteralPath $outputPath -Raw | ConvertFrom-Json
        Assert-P4kxRuntimeEvidence $result $Platform '0.5.0' $revision -ExpectedRunId '182'
        if ($result.runtime.no_audio_device -cne 'success' -or
            $result.device_checks.physical_audio -cne 'not_checked' -or $result.workflow_attempt -cne '3') {
            throw 'The native CI receipt does not retain the exact synthetic audio outcome.'
        }
        $goodHash = (Get-FileHash -LiteralPath $outputPath).Hash
        foreach ($outcome in @('', 'failure', 'skipped', 'cancelled', 'Success')) {
            $rejected = $false
            try { & $recorder @arguments -NoAudioDeviceOutcome $outcome | Out-Null } catch {
                if ($_.FullyQualifiedErrorId -cnotmatch '^ParameterArgumentValidationError(?:,|$)') { throw }
                $rejected = $true
            }
            if (!$rejected -or (Get-FileHash -LiteralPath $outputPath).Hash -cne $goodHash) {
                throw 'An invalid native audio outcome changed the CI runtime receipt.'
            }
        }
        foreach ($packageArguments in @(@{}, @{ SmokeOutcomes = $smoke })) {
            & $recorder @arguments @packageArguments | Out-Null
            $result = Get-Content -LiteralPath $outputPath -Raw | ConvertFrom-Json
            Assert-P4kxRuntimeEvidence $result $Platform '0.5.0' $revision -ExpectedRunId '182'
            if ($result.runtime.PSObject.Properties.Name -ccontains 'no_audio_device') {
                throw 'A package producer recorded a test archive outcome.'
            }
        }
        Test-P4kxPackageObjectReceipt $recorder $Platform.target $Directory $metadataPath $outputPath $smoke
    } finally {
        foreach ($name in $prior.Keys) { [Environment]::SetEnvironmentVariable($name, $prior[$name]) }
    }
}

Test-P4kxNativeAudioReceipt (Get-P4kxCurrentPlatform) $Directory

$adapterPath = Join-Path $Directory 'adapter.json'
$adapterTarget = 'x86_64-unknown-linux-gnu'
$adapter = @{target=$adapterTarget; revision=$revision; outcome='success'}
$valid = $adapter | ConvertTo-Json -Compress
Set-Content -LiteralPath $adapterPath -Value $valid -Encoding utf8NoBOM
if (![object]::Equals((Read-P4kxSoftwareAdapterOutcome $adapterPath $adapterTarget $revision), 'success')) {
    throw 'Expected the verified software adapter result.'
}
Set-Content -LiteralPath $adapterPath -Value "[$valid]" -Encoding utf8NoBOM
$rejected = $false
try { Read-P4kxSoftwareAdapterOutcome $adapterPath $adapterTarget $revision | Out-Null }
catch {
    if ($_.Exception.Message -cne "Expected an evidence object in $adapterPath.") { throw }
    $rejected = $true
}
if (!$rejected) { throw 'A singleton array was unwrapped as an adapter receipt.' }

foreach ($invalid in @(
    (@{target=@(); revision=$revision; outcome='success'} | ConvertTo-Json)
    (@{target=$adapterTarget; revision=@($revision); outcome='success'} | ConvertTo-Json)
    (@{target=$adapterTarget; revision=$revision; outcome=@('success')} | ConvertTo-Json)
    (@{target=$adapterTarget; revision=$revision; outcome='skipped'} | ConvertTo-Json)
    (@{target=$adapterTarget; revision=('b' * 40); outcome='success'} | ConvertTo-Json)
)) {
    Set-Content -LiteralPath $adapterPath -Value $invalid -Encoding utf8NoBOM
    try { Read-P4kxSoftwareAdapterOutcome $adapterPath $adapterTarget $revision | Out-Null }
    catch {
        if ($_.Exception.Message -cne 'Native software adapter evidence source, target or outcome differs.') { throw }
        continue
    }
    throw 'Malformed or mismatched software adapter evidence was accepted.'
}

$testNames = @(Get-P4kxLinuxWindowSmokeCases)
$completeCases = ($testNames | ForEach-Object { "<testcase name='$_'/>" }) -join ''
$completeReport = [xml]"<testsuites><testsuite>$completeCases</testsuite></testsuites>"
Assert-P4kxLinuxWindowSmokeReport $completeReport
foreach ($missing in $testNames) {
    $partial = $completeReport.Clone()
    $removed = $partial.SelectSingleNode("/testsuites/testsuite/testcase[@name='$missing']")
    [void]$removed.ParentNode.RemoveChild($removed)
    $rejected = $false
    try { Assert-P4kxLinuxWindowSmokeReport $partial } catch {
        if ($_.Exception.Message -cne "Linux window smoke did not record exactly one pass for $missing.") { throw }
        $rejected = $true
    }
    if (-not $rejected) { throw "Native Linux accepted a smoke report without $missing." }
}
Write-Output 'PASS: native images, target/source/tool/hash evidence, skipped runtime rejection and both Linux desktop checks.'
