# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

<#
.SYNOPSIS
Builds the expected MSI transition history for a synthetic native runner.
#>
function New-TestMsiStates($Platform) {
    $amd64 = 'x86_64-pc-windows-msvc'
    $acl = if ($Platform.arch -ceq 'amd64') { 'a' * 64 } else { 'b' * 64 }
    $phases = [ordered]@{}
    if ($Platform.arch -ceq 'amd64') { $phases['historical-upgrade'] = 'cli-mcp' }
    $phases.installed = 'cli-mcp-gui'
    $phases['feature-noop'] = 'state-only'
    $phases['rollback-disabled'] = 'state-only'
    $phases.repaired = 'cli-mcp'
    $phases['rollback-restored'] = 'cli-mcp'
    $phases.upgraded = 'cli-mcp'
    $phases['downgrade-blocked'] = 'state-only'
    if ($Platform.arch -ceq 'arm64') {
        $phases['amd64-compatibility-install'] = 'state-only'
        $phases['native-replacement'] = 'cli-mcp'
        $phases['same-version-amd64-replacement'] = 'state-only'
    }
    foreach ($phase in $phases.Keys) {
        $target = if ($phase.Contains('amd64')) { $amd64 } else { $Platform.target }
        $files = @(foreach ($name in 'CHANGELOG.md','LICENSE-APACHE','LICENSE-APACHE.md','LICENSE-MIT','LICENSE-MIT.md',
            'MICROSOFT-REDISTRIBUTABLE-NOTICE.txt','THIRD-PARTY-NOTICES.md','p4kx-distribution.json','p4kx-gui.exe',
            'p4kx-mcp.exe','p4kx-msi-helper-NOTICE.txt','p4kx-msi-helper.cdx.json','p4kx-msi-helper.json',
            'p4kx.exe','vcruntime140.dll','windows-runtime.json') {
            @{name=$name; sha256=('c'*64); acl_sha256=$acl}
        })
        $digest = if ($phases[$phase] -cne 'state-only') { 'e' * 64 }
        @{phase=$phase; runtime=$phases[$phase]; runtime_sha256=$digest; state=@{
            schema=1; target=$target; folder_acl_sha256=$acl; files=$files
            shortcut=@{target='p4kx-gui.exe'; working_directory='.'; arguments=''; acl_sha256=$acl}
        }}
    }
}
