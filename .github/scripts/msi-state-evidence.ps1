# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-path-evidence.ps1')
. (Join-Path $PSScriptRoot 'native-evidence.ps1')
. (Join-Path $PSScriptRoot 'platform-contract.ps1')

function Assert-P4kxMsiStateFileName($Name) {
    if ($Name -isnot [string] -or !$Name -or $Name -cmatch '[<>:"/\\|?*\x00-\x1f]|[. ]\z') {
        throw 'Invalid flat MSI filename.'
    }
}

function Assert-P4kxMsiStateDigest($Value, [string]$Kind = 'installed state') {
    if ($Value -isnot [string] -or $Value -cnotmatch '\A[0-9a-f]{64}\z') { throw "Invalid $Kind digest." }
}

function Assert-P4kxMsiInstalledState($State) {
    Assert-P4kxMsiFields $State @('schema','target','folder_acl_sha256','shortcut','files')
    Assert-P4kxMsiFields $State.shortcut @('target','working_directory','arguments','acl_sha256')
    if (($State.schema -isnot [int] -and $State.schema -isnot [long]) -or $State.schema -ne 1 -or
        $State.target -isnot [string] -or $State.target -cnotin @('x86_64-pc-windows-msvc','aarch64-pc-windows-msvc') -or
        $State.files -isnot [array] -or !$State.files.Count -or
        ![object]::Equals($State.shortcut.target, 'p4kx-gui.exe') -or
        ![object]::Equals($State.shortcut.working_directory, '.') -or ![object]::Equals($State.shortcut.arguments, '')) {
        throw 'Invalid MSI installed state.'
    }
    Assert-P4kxMsiStateDigest $State.folder_acl_sha256
    Assert-P4kxMsiStateDigest $State.shortcut.acl_sha256
    $previous = ''
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($file in $State.files) {
        Assert-P4kxMsiFields $file @('name','sha256','acl_sha256')
        Assert-P4kxMsiStateFileName $file.name
        if ([StringComparer]::Ordinal.Compare($previous, $file.name) -ge 0 -or !$seen.Add($file.name)) {
            throw 'Invalid or unordered MSI file evidence.'
        }
        $previous = $file.name
        Assert-P4kxMsiStateDigest $file.sha256
        Assert-P4kxMsiStateDigest $file.acl_sha256
    }
    foreach ($required in 'p4kx.exe','p4kx-gui.exe','p4kx-mcp.exe','p4kx-distribution.json','windows-runtime.json') {
        if ($required -cnotin $State.files.name) { throw 'Missing required file in installed MSI evidence.' }
    }
}

<#
.SYNOPSIS
Requires two complete same-host MSI state observations to agree after JSON round trips.
#>
function Assert-P4kxMatchingMsiInstalledState {
    param([Parameter(Mandatory)]$Actual, [Parameter(Mandatory)]$Expected)
    Assert-P4kxMsiInstalledState $Actual
    Assert-P4kxMsiInstalledState $Expected
    if ($Actual.target -cne $Expected.target) { throw 'MSI target changed.' }
    if ($Actual.folder_acl_sha256 -cne $Expected.folder_acl_sha256) { throw 'MSI directory permissions changed.' }
    if ($Actual.shortcut.acl_sha256 -cne $Expected.shortcut.acl_sha256) { throw 'Shortcut permissions changed.' }
    Assert-P4kxMatchingMsiFiles $Actual.files $Expected.files -IncludePermissions
}

function Assert-P4kxMatchingMsiFiles($Actual, $Expected, [switch]$IncludePermissions) {
    $fields = @('name','sha256')
    if ($IncludePermissions) { $fields += 'acl_sha256' }
    if ($Actual.Count -ne $Expected.Count) { throw 'Installed MSI file count changed.' }
    for ($index = 0; $index -lt $Expected.Count; $index++) {
        foreach ($field in $fields) {
            if (![object]::Equals($Actual[$index].$field, $Expected[$index].$field)) {
                throw "Installed MSI file $index differs at $field."
            }
        }
    }
}

function Assert-P4kxMsiAuthoredFiles($State, [string[]]$Required) {
    $remaining = [Collections.Generic.HashSet[string]]::new($Required, [StringComparer]::Ordinal)
    if (!$remaining.Count -or $remaining.Count -ne $Required.Count) { throw 'Invalid authored MSI file set.' }
    # The build generates a separate WiX component for the runtime DLLs verified on the native host.
    foreach ($file in $State.files) {
        if (!$remaining.Remove($file.name) -and $file.name -cnotmatch '\A[a-z0-9_.-]+\.dll\z') {
            throw 'Unexpected installed file outside the authored MSI payload.'
        }
    }
    if ($remaining.Count) { throw 'Installed state omits an authored MSI file.' }
}

function Assert-P4kxMsiProducerFiles($State, $Platform, $Binaries) {
    Assert-P4kxBinaryEvidence @{ binaries=$Binaries } $Platform
    foreach ($binary in $Binaries) {
        $file = @($State.files | Where-Object name -CEQ ($binary.name + '.exe'))
        if ($binary.name -isnot [string] -or $file.Count -ne 1 -or
            ![object]::Equals($file[0].sha256, $binary.sha256) -or
            ($binary.machine -isnot [int] -and $binary.machine -isnot [long] -and $binary.machine -isnot [uint16]) -or
            $binary.machine -ne $Platform.pe_machine) {
            throw 'Installed MSI application differs from the native producer.'
        }
    }
}

<#
.SYNOPSIS
Returns the required application checks for a known MSI product transition.
#>
function Get-P4kxMsiRuntimeScope([string]$Phase) {
    if ([object]::Equals($Phase, 'installed')) { return 'cli-mcp-gui' }
    if (@('historical-upgrade','repaired','rollback-restored','upgraded','native-replacement').Contains($Phase)) {
        return 'cli-mcp'
    }
    if (@('feature-noop','rollback-disabled','downgrade-blocked',
        'amd64-compatibility-install','same-version-amd64-replacement').Contains($Phase)) {
        return 'state-only'
    }
    throw 'Unknown MSI product transition.'
}

<#
.SYNOPSIS
Requires ordered observations for every product transition and the runtime checks for that host.
#>
function Assert-P4kxMsiStateEvidence($Evidence, $Platform, $Binaries) {
    if ($Platform.os -cne 'windows' -or $Platform.arch -cnotin @('amd64','arm64')) {
        throw 'Expected a native Windows host for MSI state evidence.'
    }
    $phases = @(
        if ($Platform.arch -ceq 'amd64') { 'historical-upgrade' }
        'installed','feature-noop','rollback-disabled','repaired','rollback-restored','upgraded','downgrade-blocked'
        if ($Platform.arch -ceq 'arm64') { 'amd64-compatibility-install','native-replacement','same-version-amd64-replacement' }
    )
    if ($Evidence -isnot [array] -or $Evidence.Count -ne $phases.Count) { throw 'Incomplete MSI state sequence.' }
    $references = @{}
    for ($index = 0; $index -lt $phases.Count; $index++) {
        $entry = $Evidence[$index]
        Assert-P4kxMsiFields $entry @('phase','state','runtime','runtime_sha256')
        $phase = $phases[$index]
        $runtime = Get-P4kxMsiRuntimeScope $phase
        $target = if ($phase -cin @('amd64-compatibility-install','same-version-amd64-replacement')) {
            'x86_64-pc-windows-msvc'
        } else { $Platform.target }
        if (![object]::Equals($entry.phase, $phase) -or ![object]::Equals($entry.runtime, $runtime) -or
            ![object]::Equals($entry.state.target, $target)) {
            throw "Unexpected phase, runtime or target at MSI transition $phase."
        }
        if ($runtime -ceq 'state-only') {
            if ($null -ne $entry.runtime_sha256) { throw "Unexpected runtime digest at MSI transition $phase." }
        } else {
            Assert-P4kxMsiStateDigest $entry.runtime_sha256 "runtime for MSI transition $phase"
        }
        if ($phase -cin @('native-replacement','same-version-amd64-replacement') -and
            ![object]::Equals($entry.state.folder_acl_sha256, $Evidence[$index - 1].state.folder_acl_sha256)) {
            throw "MSI directory permissions changed at $phase."
        }
        if ($references.ContainsKey($target)) {
            Assert-P4kxMatchingMsiInstalledState $entry.state $references[$target]
        } else {
            Assert-P4kxMsiInstalledState $entry.state
            $references[$target] = $entry.state
        }
    }
    $source = Join-Path $PSScriptRoot '../../crates/p4kx-gui/wix/main.wxs'
    $wix = [xml](Get-Content -LiteralPath $source -Raw)
    $files = $wix.SelectNodes("//*[local-name()='Component' and @Id='Application']/*[local-name()='File']/@Name")
    foreach ($reference in $references.Values) {
        Assert-P4kxMsiAuthoredFiles $reference @($files | ForEach-Object Value)
    }
    Assert-P4kxMsiProducerFiles $references[$Platform.target] $Platform $Binaries
}

<#
.SYNOPSIS
Binds the validated AMD64 compatibility payload on ARM64 to the native AMD64 installation.
#>
function Assert-P4kxMsiCompatibilityPayload($NativeEvidence, $ArmEvidence) {
    $native = @($NativeEvidence | Where-Object phase -CEQ 'installed')
    $compatibility = @($ArmEvidence | Where-Object phase -CEQ 'amd64-compatibility-install')
    if ($native.Count -ne 1 -or $compatibility.Count -ne 1) { throw 'Missing AMD64 cross-host state.' }
    # User and group SIDs belong to the individual runner.
    Assert-P4kxMatchingMsiFiles $compatibility[0].state.files $native[0].state.files
}
