$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'documents-portal-source.ps1')
. (Join-Path $PSScriptRoot 'documents-session-proof.ps1')
. (Join-Path $PSScriptRoot 'flatpak-prerequisite-proof.ps1')

function Get-P4kxDocumentsServiceNames {
    return @{
        'org.freedesktop.portal.Documents' = 'xdg-document-portal'
        'org.freedesktop.impl.portal.PermissionStore' = 'xdg-permission-store'
    }
}

function Assert-P4kxDocumentsServiceBuild {
    param($Build, [string]$Target, [string]$Revision)
    if (!(Test-P4kxEvidenceObject $Build) -or !(Test-P4kxEvidenceInteger $Build.schema) -or $Build.schema -ne 1 -or
        ![object]::Equals($Build.target, $Target) -or ![object]::Equals($Build.revision, $Revision) -or
        ![object]::Equals($Build.role, 'disposable CI services only')) {
        throw 'Native Documents-service build has different target provenance.'
    }
    $expected = Get-P4kxDocumentsPortalRecipe
    $source = ConvertFrom-P4kxDocumentsPortalRecipe (ConvertTo-Json -InputObject $Build.source -Depth 8)
    if (![object]::Equals($source.sha256, $expected.sha256) -or ![object]::Equals($source.source_commit, $expected.source_commit) -or
        ![object]::Equals($source.version, $expected.version) -or $source.bytes -ne $expected.bytes) {
        throw 'Native Documents-service build has different source provenance.'
    }
    foreach ($wrap in $expected.wraps.PSObject.Properties) {
        if (![object]::Equals($source.wraps.($wrap.Name), $wrap.Value)) { throw 'Documents vendored source revision differs.' }
    }
    foreach ($field in @('apt_packages', 'pkg_config')) {
        if (!(Test-P4kxEvidenceStringSet $source.$field $expected.$field)) { throw 'Documents build dependency recipe differs.' }
    }
    $names = Get-P4kxDocumentsServiceNames
    if (!(Test-P4kxEvidenceNames $Build.binaries 'name' @($names.Values))) { throw 'Native Documents build does not contain both exact services.' }
    $platform = Get-P4kxLinuxPlatform $Target
    foreach ($binary in $Build.binaries) {
        if ($binary.path -isnot [string] -or !$binary.path.StartsWith('/', [StringComparison]::Ordinal) -or
            !$binary.path.EndsWith("/$($binary.name)", [StringComparison]::Ordinal) -or
            !(Test-P4kxEvidenceInteger $binary.machine) -or $binary.machine -ne $platform.elf_machine -or
            !(Test-P4kxEvidenceSha256 $binary.sha256)) { throw 'Native Documents executable path, CPU or hash differs.' }
    }
    Assert-P4kxDocumentsBuildInventory $Build $expected
}

function Assert-P4kxDocumentsBuildInventory {
    param($Build, $Recipe)
    if (!(Test-P4kxEvidenceNames $Build.tools 'name' @('cc', 'meson', 'ninja', 'pkg-config')) -or
        !(Test-P4kxEvidenceNames $Build.dependencies 'name' $Recipe.pkg_config) -or
        $Build.apt_packages -isnot [string] -or [string]::IsNullOrWhiteSpace($Build.apt_packages) -or
        $Build.licenses -isnot [array] -or $Build.licenses.Count -lt 3) { throw 'Observed Documents tools, dependency or license inventory is incomplete.' }
    foreach ($item in $Build.tools + $Build.dependencies) {
        if ($item.version -isnot [string] -or !$item.version.Trim()) { throw 'Documents tool/dependency version was not observed.' }
    }
    $paths = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($license in $Build.licenses) {
        if (!(Test-P4kxEvidenceObject $license) -or $license.path -isnot [string] -or [string]::IsNullOrWhiteSpace($license.path) -or
            $license.path.StartsWith('/') -or '..' -cin ($license.path -split '/') -or !$paths.Add($license.path) -or
            !(Test-P4kxEvidenceSha256 $license.sha256)) { throw 'Documents license source identity is invalid.' }
    }
}

function Assert-P4kxFlatpakEntryRefusal {
    <#
    .SYNOPSIS
    Requires the selected hardlink Entry to fail without writing any Entry.
    #>
    param($Command)
    $report = $Command.report
    if (!(Test-P4kxEvidenceObject $Command) -or !(Test-P4kxEvidenceObject $report) -or
        !(Test-P4kxEvidenceInteger $Command.exit_code) -or $Command.exit_code -ne 1 -or
        !(Test-P4kxEvidenceInteger $report.extracted) -or $report.extracted -ne 0 -or
        $report.failed -isnot [Array] -or $report.failed.Count -ne 1 -or
        $report.skipped -isnot [Array] -or $report.skipped.Count -ne 0 -or
        $report.cancelled -isnot [Array] -or $report.cancelled.Count -ne 0 -or
        $report.archive_changed -isnot [bool] -or $report.archive_changed -or $null -ne $report.records) {
        throw 'Hardlink Entry refusal lacks its actual partial-failure status and exact unwritten report.'
    }
    $failure = $report.failed[0]
    if (!(Test-P4kxEvidenceObject $failure) -or ![object]::Equals($failure.path, 'Data/hello.txt') -or $failure.error -isnot [string] -or
        $failure.error -cnotmatch '\A\[p4kx\.write\.(source-overwrite|target-identity)\]') {
        throw 'Hardlink Entry did not fail for its exact typed write-protection reason.'
    }
    $classification = $Matches[1]
    $codes = @([regex]::Matches($failure.error, '\[p4kx\.write\.([^\]]+)\]') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
    if ($codes.Count -ne 1 -or $codes[0] -cne $classification) { throw 'Hardlink Entry has conflicting write-protection categories.' }
    return $classification
}

function Assert-P4kxFlatpakDocumentsEvidence {
    param($Documents, $Platform, [string]$Revision, [string]$PackageHash)
    if (!(Test-P4kxEvidenceObject $Documents) -or !(Test-P4kxEvidenceInteger $Documents.schema) -or $Documents.schema -ne 2 -or
        ![object]::Equals($Documents.target, $Platform.target) -or ![object]::Equals($Documents.revision, $Revision) -or
        !(Test-P4kxEvidenceSha256 $Documents.package_sha256) -or ![object]::Equals($Documents.package_sha256, $PackageHash)) {
        throw 'Documents verification is not bound to this source/CPU/package.'
    }
    foreach ($name in @('read_only_archive', 'writable_export', 'game_alias_refusal', 'source_unchanged', 'source_membership_refusal', 'empty_protection_refusal', 'absent_suffix_refusal', 'ordinary_copy')) {
        if (![object]::Equals($Documents.$name, 'success')) { throw "Documents required case '$name' did not execute successfully." }
    }
    Assert-P4kxDocumentsServiceBuild $Documents.service_build $Platform.target $Revision
    Assert-P4kxDocumentsSessionsEvidence $Documents
    $hardlink = $Documents.hardlink
    if (!(Test-P4kxEvidenceObject $hardlink) -or ![object]::Equals($hardlink.outcome, 'success') -or
        ![object]::Equals($hardlink.host_hardlink, 'proven') -or ![object]::Equals($hardlink.separate_documents, $true) -or
        ![object]::Equals($hardlink.source_unchanged, 'success') -or ![object]::Equals($hardlink.target_unchanged, 'success') -or
        ![object]::Equals($hardlink.foreign_output_unchanged, 'success')) {
        throw 'Documents hardlink refusal lacks actual host/link/error evidence.'
    }
    $classification = Assert-P4kxFlatpakEntryRefusal $hardlink.command
    if (![object]::Equals($classification, $hardlink.classification)) { throw 'Hardlink report and evidence classifications differ.' }
    $forgery = $Documents.forged_underlying_xattr
    if (!(Test-P4kxEvidenceObject $forgery) -or ![object]::Equals($forgery.outcome, 'success') -or
        ![object]::Equals($forgery.underlying, 'forged') -or
        (![object]::Equals($forgery.fuse_view, 'forwarded') -and ![object]::Equals($forgery.fuse_view, 'portal-synthesized')) -or
        ![object]::Equals($forgery.product_visible_forgery_proven, $false)) { throw 'Underlying forgery and observed host-FUSE view were conflated.' }
}

function Assert-P4kxDocumentsSessionsEvidence {
    param($Documents)
    $negative = $Documents.api4_prerequisite
    if (![object]::Equals($negative.target, $Documents.target) -or ![object]::Equals($negative.revision, $Documents.revision)) {
        throw 'API4 negative proof has different target provenance.'
    }
    Assert-P4kxFlatpakApi4Evidence $negative $Documents.stock_session
    foreach ($role in @('stock', 'api5')) {
        $session = $Documents.($role + '_session')
        if (!(Test-P4kxEvidenceObject $session) -or $session.session -isnot [string] -or [string]::IsNullOrWhiteSpace($session.session)) {
            throw 'Documents session identity is missing.'
        }
        Assert-P4kxDocumentsControllerEvidence $session.controller $session.session $role
        if ($session.controller.worker.exit_code -ne 0) { throw 'Documents main-session worker failed.' }
        $end = $session.teardown
        if (!(Test-P4kxEvidenceObject $end) -or ![object]::Equals($end.source_session, $session.session) -or
            ![object]::Equals($end.processes_exited, 'success') -or ![object]::Equals($end.mount_gone, 'success') -or
            ![object]::Equals($end.controller_processes_exited, 'success')) { throw 'Documents session teardown does not prove its owned process and mount removal.' }
    }
    $session = $Documents.api5_session
    if ([object]::Equals($Documents.stock_session.session, $session.session) -or
        $session.session -cnotmatch '\Aunix:abstract=p4kx-docs-[0-9a-f]{32}(?:,guid=[0-9a-f]{32})?\z' -or
        ![object]::Equals($session.auth, 'EXTERNAL') -or !(Test-P4kxEvidenceSha256 $session.configuration_sha256)) {
        throw 'API5 did not use an independently authenticated private bus.'
    }
    Assert-P4kxDocumentsApi5Owners $session $Documents.api5_interface $Documents.service_build.binaries
}

function Assert-P4kxDocumentsApi5Owners {
    param($Session, $Interface, $Binaries)
    if (!(Test-P4kxEvidenceObject $Interface) -or !(Test-P4kxEvidenceInteger $Interface.interface_version) -or
        $Interface.interface_version -ne 5 -or ![object]::Equals($Interface.get_host_paths, $true) -or
        ![object]::Equals($Interface.empty_host_paths, 'success')) { throw 'Real API5 interface/method evidence is missing.' }
    $uid = $Session.user_uid
    if (!(Test-P4kxEvidenceInteger $uid) -or $uid -lt 0 -or $uid -gt [uint32]::MaxValue) { throw 'API5 native user credential was not observed.' }
    $names = Get-P4kxDocumentsServiceNames
    if (!(Test-P4kxEvidenceNames $Session.initial_services 'service' @($names.Keys))) { throw 'API5 owner-source evidence is incomplete.' }
    foreach ($service in $Session.initial_services) {
        $name = $names[$service.service]
        $built = $Binaries | Where-Object { [object]::Equals($_.name, $name) }
        if (![object]::Equals($built.path, $service.executable) -or ![object]::Equals($built.sha256, $service.sha256) -or
            $service.owner -isnot [string] -or $service.owner -cnotmatch '\A:[0-9]+\.[0-9]+\z' -or
            !(Test-P4kxEvidenceInteger $service.uid) -or $service.uid -ne $uid) {
            throw 'Actual API5 owner executable/user is not the built official source.'
        }
        if ($service.service -ceq 'org.freedesktop.portal.Documents' -and ![object]::Equals($service.owner, $Interface.owner)) {
            throw 'API5 capability query and executable ownership differ.'
        }
    }
}

function Get-P4kxDocumentsCombinedEvidence {
    param($Phases, $Services, [string]$PackageHash)
    $package = Read-P4kxEvidenceObject (Join-Path $Phases.positive 'package.json')
    $negative = Read-P4kxEvidenceObject (Join-Path $Phases.stock 'negative.json')
    $stock = Read-P4kxEvidenceObject (Join-Path $Phases.stock 'session-services-final.json')
    $stockInitial = Read-P4kxEvidenceObject (Join-Path $Phases.stock 'session-services-initial.json')
    $positive = Read-P4kxEvidenceObject (Join-Path $Phases.positive 'session-services-initial.json')
    $stockEnd = Read-P4kxEvidenceObject (Join-Path $Phases.stock 'teardown.json')
    $positiveEnd = Read-P4kxEvidenceObject (Join-Path $Phases.positive 'teardown.json')
    $stockController = Read-P4kxEvidenceObject (Join-Path $Phases.stock 'session-controller.json')
    $positiveController = Read-P4kxEvidenceObject (Join-Path $Phases.positive 'session-controller.json')
    $documents = $package.documents
    $configPath = Join-Path $Phases.positive 'activation/session.conf'
    $config = [Xml.XmlDocument]::new(); $config.XmlResolver = $null; $config.LoadXml((Get-Content -LiteralPath $configPath -Raw))
    $documents | Add-Member -NotePropertyName schema -NotePropertyValue 2
    $documents | Add-Member -NotePropertyName package_sha256 -NotePropertyValue $PackageHash
    $documents | Add-Member -NotePropertyName service_build -NotePropertyValue $Services
    $documents | Add-Member -NotePropertyName api4_prerequisite -NotePropertyValue $negative
    $documents | Add-Member -NotePropertyName stock_session -NotePropertyValue @{session=$stock.session; initial_session=$stockInitial.session; initial_services=$stockInitial.services; final_services=$stock.observed_services; teardown=$stockEnd; controller=$stockController}
    $documents | Add-Member -NotePropertyName api5_session -NotePropertyValue @{session=$positive.session; controller=$positiveController; user_uid=$positive.user_uid; initial_services=$positive.services; teardown=$positiveEnd; auth=$config.SelectSingleNode('/busconfig/auth').InnerText; configuration_sha256=(Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash.ToLowerInvariant()}
    return $package
}
