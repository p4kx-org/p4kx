# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

<#
.SYNOPSIS
Replays both native MSI histories and rejects fabricated or misplaced runtime results.
#>
param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-runtime-evidence.ps1')
. (Join-Path $PSScriptRoot 'test-msi-state-fixture.ps1')

function Assert-Rejected([scriptblock]$Operation, [string]$Reason) {
    try { & $Operation } catch {
        if ($_.Exception.Message -notmatch $Reason) { throw }
        return
    }
    throw "Accepted invalid runtime evidence, expected $Reason."
}

foreach ($platform in (Get-P4kxPlatformContract).targets | Where-Object os -CEQ 'windows') {
    $root = Join-Path $Directory $platform.target
    $binaries = @(foreach ($name in 'p4kx','p4kx-gui','p4kx-mcp') {
        @{name=$name; machine=[int]$platform.pe_machine; sha256=('c'*64)}
    })
    $history = @(New-TestMsiStates $platform)
    foreach ($entry in $history) {
        if ($entry.runtime -ceq 'state-only') { continue }
        $folder = New-Item -ItemType Directory -Path (Join-Path $root $entry.phase)
        $checks = @{}
        foreach ($name in Get-P4kxPackagedApplicationChecks) { $checks[$name] = 'success' }
        if ($entry.phase -cne 'installed') { $checks.gui_frames = 'not-run' }
        $path = Join-Path $folder.FullName 'runtime.json'
        @{package='msi'; target=$platform.target; msi_phase=$entry.phase; binaries=$binaries; runtime=$checks} |
            ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $path -Encoding utf8NoBOM
        $entry.runtime_sha256 = (Get-FileHash -LiteralPath $path).Hash.ToLowerInvariant()
    }
    $replay = { Assert-P4kxMsiRuntimeResults $root $history $platform $binaries }
    & $replay
    if ($platform.arch -ceq 'arm64') {
        $changed = @(New-TestMsiStates $platform)
        $check = { Assert-P4kxMsiStateEvidence $changed $platform $binaries }
        $compatibility = $changed | Where-Object phase -CEQ 'amd64-compatibility-install'
        $reverse = $changed | Where-Object phase -CEQ 'same-version-amd64-replacement'
        $original = $compatibility.state.folder_acl_sha256
        $compatibility.state.folder_acl_sha256 = $reverse.state.folder_acl_sha256 = 'd' * 64
        Assert-Rejected $check 'directory permissions changed at native-replacement'
        $compatibility.state.folder_acl_sha256 = $original
        Assert-Rejected $check 'directory permissions changed at same-version-amd64-replacement'
    }
    foreach ($case in @(
        @('installed', {param($r) $r.runtime.gui_frames='not-run'}, 'gui_frames'),
        @('repaired', {param($r) $r.runtime.gui_frames='success'}, 'gui_frames'),
        @('upgraded', {param($r) $r.runtime.cli_convert='failed'}, 'cli_convert'),
        @('rollback-restored', {param($r) $r.runtime.mcp_read='not-run'}, 'mcp_read'),
        @('upgraded', {param($r) $r.msi_phase='repaired'}, 'identity'),
        @('installed', {param($r) $r.binaries[0].sha256='d'*64}, 'producer')
    )) {
        $path = Join-Path $root "$($case[0])/runtime.json"
        $original = [IO.File]::ReadAllBytes($path)
        $record = Get-Content -Raw -LiteralPath $path | ConvertFrom-Json
        & $case[1] $record
        $record | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $path
        Assert-Rejected $replay $case[2]
        [IO.File]::WriteAllBytes($path, $original)
    }
    $path = Join-Path $root 'repaired/runtime.json'
    $original = [IO.File]::ReadAllBytes($path)
    try {
        $text = Get-Content -LiteralPath $path -Raw
        "[$text]" | Set-Content -LiteralPath $path
        Assert-Rejected { Read-P4kxMsiRuntimeResult $root 'repaired' $platform $binaries } 'MSI evidence object'
    } finally {
        [IO.File]::WriteAllBytes($path, $original)
    }
    Add-Content -LiteralPath $path -Value ' '
    Assert-Rejected $replay 'receipt changed'
    Move-Item -LiteralPath $path -Destination (Join-Path $root 'removed.json')
    Assert-Rejected $replay 'runtime.json'
}
'PASS native MSI runtime evidence, skipped GUI, phase identity, producer and digest checks.'
