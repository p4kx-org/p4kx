$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'evidence-scalars.ps1')
. (Join-Path $PSScriptRoot 'macho-image.ps1')
. (Join-Path $PSScriptRoot 'macos-host-evidence.ps1')

function Read-P4kxSoftwareAdapterOutcome {
    param(
        [Parameter(Mandatory)][string]$Path,
        [Parameter(Mandatory)][string]$Target,
        [Parameter(Mandatory)][string]$Revision
    )
    $adapter = Read-P4kxEvidenceObject $Path
    if (![object]::Equals($adapter.target, $Target) -or
        ![object]::Equals($adapter.revision, $Revision) -or ![object]::Equals($adapter.outcome, 'success')) {
        throw 'Native software adapter evidence source, target or outcome differs.'
    }
    return $adapter.outcome
}

function Assert-P4kxBinaryEvidence {
    param([Parameter(Mandatory)]$Metadata, [Parameter(Mandatory)]$Platform)
    $required = @('p4kx', 'p4kx-gui', 'p4kx-mcp')
    if (!(Test-P4kxEvidenceObject $Metadata) -or !(Test-P4kxEvidenceNames $Metadata.binaries name $required)) {
        throw 'Native evidence must identify every application exactly once.'
    }
    $machine = Get-P4kxNativeMachine -Platform $Platform
    foreach ($binary in $Metadata.binaries) {
        if (!(Test-P4kxEvidenceInteger $binary.machine) -or $binary.machine -ne $machine -or
            !(Test-P4kxEvidenceSha256 $binary.sha256)) {
            throw 'Native application machine or digest is invalid.'
        }
        if ($Platform.os -ceq 'macos') { Assert-P4kxMachOIdentity -Image $binary -Platform $Platform }
    }
}

function Get-P4kxNativeMachine {
    param([Parameter(Mandatory)]$Platform)
    switch -CaseSensitive ($Platform.os) {
        windows { return $Platform.pe_machine }
        linux { return $Platform.elf_machine }
        macos { return $Platform.mach_cpu_type }
        default { throw 'Unsupported native image OS.' }
    }
}

function Get-P4kxPackagedApplicationChecks {
    return @('cli_list', 'cli_extract', 'cli_convert', 'mcp_tools', 'mcp_read', 'gui_frames')
}

function Get-P4kxRuntimeChecks {
    param([Parameter(Mandatory)]$Platform)
    $adapter = if ($Platform.os -ceq 'macos') { 'metal_adapter' } else { 'software_adapter' }
    return @((Get-P4kxPackagedApplicationChecks) + $adapter)
}

function Assert-P4kxArchiveEvidence {
    param(
        [Parameter(Mandatory)]$Metadata,
        [Parameter(Mandatory)]$Platform,
        [Parameter(Mandatory)][string]$Revision,
        [Parameter(Mandatory)][string]$Compiler,
        [Parameter(Mandatory)][string]$Nextest,
        [string]$ArchiveHash
    )
    if (!(Test-P4kxEvidenceObject $Metadata) -or !(Test-P4kxEvidenceInteger $Metadata.schema) -or $Metadata.schema -ne 1 -or
        ![object]::Equals($Metadata.target, $Platform.target) -or
        ![object]::Equals($Metadata.os, $Platform.os) -or ![object]::Equals($Metadata.arch, $Platform.arch) -or
        ![object]::Equals($Metadata.revision, $Revision) -or ![object]::Equals($Metadata.compiler, $Compiler) -or
        ![object]::Equals($Metadata.nextest, $Nextest) -or
        ![object]::Equals($Metadata.compiler_host, $Platform.target) -or
        ![object]::Equals($Metadata.nextest_host, $Platform.target) -or
        !(Test-P4kxEvidenceSha256 $Metadata.archive_sha256) -or
        ($ArchiveHash -and ![object]::Equals($Metadata.archive_sha256, $ArchiveHash))) {
        throw 'Native archive source/target/tool identity or digest mismatch.'
    }
    Assert-P4kxBinaryEvidence -Metadata $Metadata -Platform $Platform
    if ($Platform.os -ceq 'macos') { Assert-P4kxMacosHostEvidence -HostEvidence $Metadata.build_host -Platform $Platform }
}

function Assert-P4kxRuntimeEvidence {
    param(
        [Parameter(Mandatory)]$Metadata,
        [Parameter(Mandatory)]$Platform,
        [Parameter(Mandatory)][string]$Version,
        [Parameter(Mandatory)][string]$Revision,
        [string]$ExpectedRunId
    )
    if (!(Test-P4kxEvidenceObject $Metadata) -or ![object]::Equals($Metadata.version, $Version) -or
        ![object]::Equals($Metadata.scope, 'native-synthetic')) {
        throw 'Native runtime evidence has a different version or scope.'
    }
    $runPrefix = 'https://github.com/p4kx-org/p4kx/actions/runs/'
    if ($Metadata.workflow_run -isnot [string] -or
        -not $Metadata.workflow_run.StartsWith($runPrefix, [StringComparison]::Ordinal) -or
        $Metadata.workflow_run.Substring($runPrefix.Length) -cnotmatch '\A[1-9][0-9]*\z' -or
        $Metadata.workflow_attempt -isnot [string] -or $Metadata.workflow_attempt -cnotmatch '\A[1-9][0-9]*\z') {
        throw 'Native runtime evidence has no valid owning repository CI run and attempt.'
    }
    if ($ExpectedRunId -and ![object]::Equals($Metadata.workflow_run, "$runPrefix$ExpectedRunId")) {
        throw 'Native runtime evidence belongs to another workflow run.'
    }
    if (!(Test-P4kxEvidenceObject $Metadata.runtime) -or !(Test-P4kxEvidenceObject $Metadata.device_checks)) {
        throw 'Native runtime and device checks must be objects.'
    }
    $checks = Get-P4kxRuntimeChecks -Platform $Platform
    $hasAudio = if ($Metadata.runtime -is [Collections.IDictionary]) {
        $Metadata.runtime.Contains('no_audio_device')
    } else {
        $null -ne $Metadata.runtime.PSObject.Properties['no_audio_device']
    }
    if ($hasAudio) { $checks += 'no_audio_device' }
    foreach ($name in $checks) {
        if (![object]::Equals($Metadata.runtime.$name, 'success')) { throw "Required native runtime check '$name' did not succeed." }
    }
    $states = [string[]]@('not_checked', 'success', 'unavailable')
    foreach ($name in @('physical_audio', 'clipboard', 'file_dialogs', 'hardware_gpu')) {
        if ([array]::IndexOf($states, $Metadata.device_checks.$name) -lt 0) {
            throw "Physical device verification state '$name' is missing or invalid."
        }
    }
    if ($Platform.os -ceq 'macos') { Assert-P4kxMacosHostEvidence -HostEvidence $Metadata.runtime_host -Platform $Platform }
    if (![object]::Equals($Metadata.revision, $Revision) -or ![object]::Equals($Metadata.target, $Platform.target)) {
        throw 'Runtime evidence source/target mismatch.'
    }
}
