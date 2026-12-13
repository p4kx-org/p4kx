# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

<#
.SYNOPSIS
Compares portable GUI observations across fresh Windows hosts for one diagnostic attempt.
#>
param([Parameter(Mandatory)][string]$Directory)

$ErrorActionPreference = 'Stop'
$targets = [ordered]@{'x86_64-pc-windows-msvc'='X64'; 'aarch64-pc-windows-msvc'='Arm64'}
$modes = 'default','dx12','visual'

function Get-Fields($Object, [string]$Names) {
    $fields = [Collections.Generic.Dictionary[string,Text.Json.JsonElement]]::new([StringComparer]::Ordinal)
    foreach ($member in $Object.EnumerateObject()) { $fields.Add($member.Name, $member.Value) }
    $expected = $Names.Split(' ')
    if ($fields.Count -ne $expected.Count) { throw 'Unexpected fields.' }
    foreach ($key in $expected) {
        if (!$fields.ContainsKey($key)) { throw 'Missing field.' }
    }
    return $fields
}

function Read-Utc($Value) {
    $time = [DateTimeOffset]::ParseExact($Value.GetString(), 'o', [cultureinfo]::InvariantCulture)
    if ($time.Offset -ne [TimeSpan]::Zero) { throw 'Expected UTC.' }
    return $time
}

function Read-Identity($Value, $Target, $Mode) {
    $id = Get-Fields $Value 'revision run attempt job target mode graphics os_version process_arch image_os image_version package'
    $graphics = Get-Fields $id.graphics 'WGPU_BACKEND WGPU_DX12_PRESENTATION_SYSTEM'
    $backend = if ($Mode -cne 'default') { 'dx12' }
    $presentation = if ($Mode -ceq 'visual') { 'Visual' }
    if (![object]::Equals($graphics.WGPU_BACKEND.GetString(), $backend) -or
        ![object]::Equals($graphics.WGPU_DX12_PRESENTATION_SYSTEM.GetString(), $presentation)) {
        throw 'Wrong graphics settings.'
    }
    if ($id.run.GetString() -cne $env:GITHUB_RUN_ID -or $id.attempt.GetString() -cne $env:GITHUB_RUN_ATTEMPT -or
        $id.revision.GetString() -cne $env:GITHUB_SHA -or $id.job.GetString() -cne 'gui-repeat' -or
        $id.target.GetString() -cne $Target -or $id.mode.GetString() -cne $Mode -or
        $id.process_arch.GetString() -cne $targets[$Target] -or
        $id.os_version.GetString() -cnotmatch '\A[0-9]{1,10}(\.[0-9]{1,10}){2,3}\z' -or
        $id.image_os.GetString() -cnotmatch '\A[A-Za-z0-9._-]{1,80}\z' -or
        $id.image_version.GetString() -cnotmatch '\A[A-Za-z0-9._-]{1,80}\z') {
        throw 'Wrong diagnostic identity.'
    }
    $package = Get-Fields $id.package 'version producer_attempt manifest_sha256 archive_sha256 gui_sha256 payload_sha256'
    $producer = $package.producer_attempt.GetString()
    if ($producer -cnotmatch '\A[1-9][0-9]{0,8}\z' -or [long]$producer -gt [long]$env:GITHUB_RUN_ATTEMPT -or
        $package.version.GetString() -cnotmatch '\A[0-9]+\.[0-9]+\.[0-9]+([-+][A-Za-z0-9.+-]+)?\z') {
        throw 'Invalid package version or producer attempt.'
    }
    $pins = foreach ($key in 'manifest_sha256','archive_sha256','gui_sha256','payload_sha256') {
        $digest = $package[$key].GetString()
        if ($digest -cnotmatch '\A[0-9a-f]{64}\z') { throw 'Invalid package digest.' }
        $digest
    }
    return @{
        image = $id.image_os.GetString(),$id.image_version.GetString(),$id.os_version.GetString() -join '/'
        package = (@($package.version.GetString(),$producer) + $pins) -join '/'
        zip = $package.archive_sha256.GetString().Substring(0,12)
    }
}

function Read-Outcome($Value, $Observed) {
    $r = Get-Fields $Value 'status stage requested_utc launched exit_code elapsed_ms'
    $stage = $r.stage.GetString()
    $started = $r.launched.GetBoolean()
    $code = if ($r.exit_code.ValueKind -ne 'Null') { $r.exit_code.GetInt32() }
    $ms = if ($r.elapsed_ms.ValueKind -ne 'Null') { $r.elapsed_ms.GetInt64() }
    $request = if ($r.requested_utc.ValueKind -ne 'Null') { Read-Utc $r.requested_utc }
    if ($stage -cnotmatch '\A(profile|launch|process-wait|output-eof|exit|cleanup)\z' -or
        ($null -ne $ms -and $ms -lt 0) -or $request -gt $Observed -or
        ($started -and $null -eq $request) -or (!$started -and $null -ne $code) -or
        ($stage -in 'process-wait','output-eof','exit' -and (!$started -or $null -eq $ms)) -or
        ($stage -in 'output-eof','exit' -and $null -eq $code)) { throw 'Invalid outcome.' }
    $success = $stage -ceq 'exit' -and $started -and $null -ne $ms -and [object]::Equals($code,0)
    if ($r.status.GetString() -cne $(if ($success) { 'completed' } else { 'failed' })) { throw 'Inconsistent status.' }
    return @{success=$success; stage=$stage; code=$code; requested=$request; ms=$ms}
}

function Read-Observation($Folder, $Target, $Mode, $Index, $Phase) {
    if (!$Folder.PSIsContainer -or $Folder.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw 'Invalid folder.' }
    $files = @(Get-ChildItem -LiteralPath $Folder.FullName -Force)
    if ($files.Count -ne 1 -or $files[0].Name -cne "$Index-$Phase.json" -or $files[0].PSIsContainer -or
        $files[0].Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or $files[0].Length -gt 4KB) {
        throw 'Invalid observation file.'
    }
    $text = [IO.File]::ReadAllText($files[0].FullName, [Text.UTF8Encoding]::new($false,$true))
    $doc = [Text.Json.JsonDocument]::Parse([string]$text, [Text.Json.JsonDocumentOptions]::new())
    try {
        $keys = 'schema role diagnostic_only identity index phase observed_utc'
        if ($Phase -ceq 'after') { $keys += ' result' }
        $record = Get-Fields $doc.RootElement $keys
        if ($record.schema.GetInt32() -ne 1 -or $record.role.GetString() -cne 'windows-gui-repeat' -or
            !$record.diagnostic_only.GetBoolean() -or $record.index.GetInt32() -ne $Index -or
            $record.phase.GetString() -cne $Phase) { throw 'Wrong observation.' }
        $time = Read-Utc $record.observed_utc
        $identity = Read-Identity $record.identity $Target $Mode
        $outcome = if ($Phase -ceq 'after') { Read-Outcome $record.result $time }
        return @{identity=$identity; time=$time; outcome=$outcome}
    } finally { $doc.Dispose() }
}

function Get-Sequence($Target, $Mode) {
    $problems = [Collections.Generic.List[string]]::new()
    $identity = $previous = $null
    $stopped = $packageChanged = $imageChanged = $false
    $ready = $returned = $completed = '-'
    foreach ($index in 1..5) {
        $before = $null
        foreach ($phase in 'before','after') {
            $name = "windows-gui-repeat-$env:GITHUB_RUN_ATTEMPT-$Target-$Mode-$index-$phase"
            if (!$folders.ContainsKey($name)) { $problems.Add("missing $index-$phase"); continue }
            $folder = $folders[$name]
            $null = $folders.Remove($name)
            try {
                $entry = Read-Observation $folder $Target $Mode $index $phase
                $id = $entry.identity
                if (!$identity) { $identity = $id }
                $packageChanged = $packageChanged -or $id.package -cne $identity.package
                $imageChanged = $imageChanged -or $id.image -cne $identity.image
                if ($stopped -or $packageChanged -or $imageChanged -or $entry.time -lt $previous) {
                    throw 'Host, package or ordering changed.'
                }
                $stamp = $entry.time.ToString('yyyy-MM-dd HH:mm:ss.fff', [cultureinfo]::InvariantCulture)
                if ($phase -ceq 'before') {
                    $before = $entry.time
                    $ready = "$index ($stamp)"
                } else {
                    $r = $entry.outcome
                    if ($null -eq $before -or ($null -ne $r.requested -and $r.requested -lt $before)) {
                        throw 'Unpaired return.'
                    }
                    if ($null -ne $r.code) { $returned = "$index ($stamp, exit $($r.code))" }
                    if ($r.success) { $completed = "$index ($($r.ms) ms)" }
                    else {
                        $stopped = $true
                        $problems.Add("failed $index at $($r.stage)")
                    }
                }
                $previous = $entry.time
            } catch {
                # Parser diagnostics may contain untrusted artifact data.
                $problems.Add("invalid $index-$phase")
            }
        }
    }
    return @{
        identity=$identity; ready=$ready; returned=$returned; completed=$completed; problems=$problems
        packageChanged=$packageChanged; imageChanged=$imageChanged
    }
}

function Compare-Modes($Values, $Changed) {
    if ($Changed -or @($Values | Select-Object -Unique).Count -gt 1) { return 'different' }
    if ($Values.Count -ne $modes.Count) { return 'incomplete' }
    return 'same'
}

$lines = [Collections.Generic.List[string]]::new()
$lines.Add('## Portable Windows GUI repetition (diagnostic only)')
$lines.Add('')
$lines.Add('Times are UTC. Preparation does not prove launch. Return requires an observed process exit. Completion also requires both streams to close successfully. Image numbers identify distinct image and OS versions within this report.')
$lines.Add('')
$lines.Add('| CPU | Mode | Image | ZIP prefix | Last prepared | Last returned | Last completed | Problems |')
$lines.Add('|---|---|---|---|---|---|---|---|')
$folders = [Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
$images = [Collections.Generic.List[string]]::new()
$issues = [Collections.Generic.List[string]]::new()
if ($env:GITHUB_RUN_ID -cnotmatch '\A[1-9][0-9]*\z' -or $env:GITHUB_RUN_ATTEMPT -cnotmatch '\A[1-9][0-9]{0,8}\z' -or
    $env:GITHUB_SHA -cnotmatch '\A[0-9a-f]{40}\z') { $issues.Add('Invalid workflow identity.') }
try {
    $root = Get-Item -LiteralPath $Directory -Force
    if (!$root.PSIsContainer -or $root.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw 'Invalid root.' }
    foreach ($folder in (Get-ChildItem -LiteralPath $Directory -Force)) { $folders.Add($folder.Name,$folder) }
} catch { $issues.Add('The observation directory is missing or unreadable.') }

$comparisons = ''
foreach ($target in $targets.Keys) {
    $cpu = $targets[$target]
    $packages = @()
    $hostImages = @()
    $packageChanged = $imageChanged = $false
    foreach ($mode in $modes) {
        $row = Get-Sequence $target $mode
        $packageChanged = $packageChanged -or $row.packageChanged
        $imageChanged = $imageChanged -or $row.imageChanged
        $image = $zip = '-'
        if ($row.identity) {
            $packages += $row.identity.package
            $hostImages += $row.identity.image
            if (!$images.Contains($row.identity.image)) { $images.Add($row.identity.image) }
            $image = $images.IndexOf($row.identity.image) + 1
            $zip = $row.identity.zip
        }
        $problem = $row.problems -join ', '
        if ($problem) { $issues.Add("$cpu $mode has failed, missing or invalid observations.") }
        $lines.Add("| $cpu | $mode | $image | $zip | $($row.ready) | $($row.returned) | $($row.completed) | $problem |")
    }
    $comparison = Compare-Modes $packages $packageChanged
    $imageComparison = Compare-Modes $hostImages $imageChanged
    if ($comparison -ne 'same') { $issues.Add("$cpu has no matching package across all modes.") }
    $comparisons += "- $cpu packages $comparison, images $imageComparison."+[Environment]::NewLine
}
if ($folders.Count) { $issues.Add('Unexpected artifacts were present.') }
$lines.Add('')
$lines.Add($comparisons)
foreach ($issue in $issues) { $lines.Add("- $issue") }
$summary = $lines -join [Environment]::NewLine
Write-Output $summary
Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Value $summary -Encoding utf8
if ($issues.Count) { throw 'Windows GUI diagnostic observations failed validation. See the summary.' }
