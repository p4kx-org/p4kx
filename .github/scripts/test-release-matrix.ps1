param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')
. (Join-Path $PSScriptRoot 'native-test-fixtures.ps1')
. (Join-Path $PSScriptRoot 'native-evidence.ps1')
. (Join-Path $PSScriptRoot 'macos-package-evidence.ps1')
. (Join-Path $PSScriptRoot 'windows-desktop-device-evidence.ps1')
. (Join-Path $PSScriptRoot 'test-documents-evidence-fixture.ps1')
. (Join-Path $PSScriptRoot 'linux-package-lifecycle-evidence.ps1')
. (Join-Path $PSScriptRoot 'msi-state-evidence.ps1')

. (Join-Path $PSScriptRoot 'test-msi-state-fixture.ps1')
. (Join-Path $PSScriptRoot 'windows-portable-proof.ps1')

New-Item -ItemType Directory -Path $Directory -Force | Out-Null
$contract = Get-P4kxPlatformContract
$revision = 'a' * 40
$version = '0.5.0'
$pins = & (Join-Path $PSScriptRoot 'check-build-tools.ps1')
$compiler = ($pins | Where-Object { $_.StartsWith('rust-version=') }).Substring('rust-version='.Length)
$nextest = ($pins | Where-Object { $_.StartsWith('nextest-version=') }).Substring('nextest-version='.Length)
$validator = Join-Path $PSScriptRoot 'check-release-matrix.ps1'

foreach ($phase in 'unknown','Installed','',"in`u{00ad}stalled") {
    $failure = try { Get-P4kxMsiRuntimeScope $phase } catch { $_.Exception.Message }
    if ($failure -cne 'Unknown MSI product transition.') { throw 'Unknown MSI transition acquired a runtime scope.' }
}

foreach ($row in $contract.targets) {
    $prefix = Get-P4kxAssetPrefix $row $version
    foreach ($package in $row.packages) {
        $name = Get-P4kxAssetName -Target $row.target -Version $version -Package $package
        Set-Content -LiteralPath (Join-Path $Directory $name) -Value "synthetic package fixture for $($row.target) $package" -Encoding utf8NoBOM
    }
    foreach ($binary in @('p4kx', 'p4kx-gui', 'p4kx-mcp')) {
        $sbom = [ordered]@{
            bomFormat = 'CycloneDX'
            specVersion = '1.5'
            version = 1
            components = @(@{ type = 'library'; name = 'synthetic'; version = '1' })
            metadata = @{
                component = @{ type = 'application'; name = $binary; version = $version }
                properties = @(@{ name = 'p4kx:target'; value = $row.target }, @{ name = 'p4kx:binary'; value = $binary }, @{ name = 'p4kx:role'; value = 'application' })
            }
        }
        if ($row.os -cne 'linux') { $sbom.serialNumber = "urn:uuid:$([guid]::NewGuid())" }
        $name = "$prefix-$binary.cdx.json"
        $sbom | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $Directory $name) -Encoding utf8NoBOM
    }
    $proof = New-P4kxTestEvidence -Platform $row -Version $version -Revision $revision -Compiler $compiler -Nextest $nextest
    if ($row.target -ceq 'aarch64-pc-windows-msvc') { $proof.workflow_attempt = '2' }
    if ($row.os -cin @('windows', 'linux', 'macos')) {
        $smokes = @(foreach ($package in $row.packages) {
            $asset = Get-P4kxAssetName -Target $row.target -Version $version -Package $package
            $smoke = [ordered]@{
                target=$row.target; package=$package; binaries=$proof.binaries; runtime=$proof.runtime
                archive_sha256=(Get-FileHash (Join-Path $Directory $asset) -Algorithm SHA256).Hash.ToLowerInvariant()
            }
            if ($row.os -ceq 'macos') {
                $smoke.verified_image_sha256 = $smoke.archive_sha256
                $smoke.signing_sha256 = 'd' * 64
                $smoke.mount = 'read-only'
                $smoke.relocation = 'success'
                $smoke.cli_symlink = 'success'
                $smoke.profile_roundtrip = 'success'
                $smoke.signing = @{
                    package='dmg'; mode='ad-hoc'; reason='developer-id-unavailable'
                    signature='verified'; notarization='not-requested'; archive_sha256=$smoke.archive_sha256
                }
            }
            if ($row.os -eq 'linux') {
                $elf = @($proof.binaries | ConvertTo-Json -Depth 6 | ConvertFrom-Json -DateKind String)
                foreach ($image in $elf) { $image | Add-Member -NotePropertyName text_sha256 -NotePropertyValue ('e' * 64) }
                $smoke.producer = [ordered]@{
                    schema=1; target=$row.target; package=$package; version=$version; revision=$revision
                    compiler=$compiler; nextest=$nextest; binaries=$elf; source_binaries=$elf
                    transformations=@(switch ($package) {
                        deb { 'strip-unneeded' }
                        flatpak { 'flatpak-sdk-install' }
                        'app-image' { 'linuxdeploy-rpath-and-strip', 'bundle-shared-libraries', 'native-static-appimage-runtime' }
                    })
                    minimum_distribution='Ubuntu 24.04'; archive_sha256=$smoke.archive_sha256
                }
                if ($package -eq 'app-image') {
                    $smoke.appimage_fuse_launch = 'success'
                    $sourceName = "$prefix-appimage-corresponding-source.tar.gz"
                    Set-Content -LiteralPath (Join-Path $Directory $sourceName) -Value 'synthetic corresponding source' -Encoding utf8NoBOM
                    $smoke.producer.corresponding_source = @{
                        name=$sourceName; sha256=(Get-FileHash -LiteralPath (Join-Path $Directory $sourceName) -Algorithm SHA256).Hash.ToLowerInvariant()
                    }
                }
                if ($package -eq 'flatpak') {
                    $smoke.documents = New-P4kxDocumentsEvidenceFixture $row $revision $smoke.archive_sha256
                }
            }
            $smoke
        })
        $proof | Add-Member -NotePropertyName package_smokes -NotePropertyValue $smokes
        $sourcePackage = switch -CaseSensitive ($row.os) {
            windows { 'portable-zip' }
            linux { 'tar-gz' }
            macos { 'dmg' }
        }
        $proof.archive_sha256 = ($smokes | Where-Object package -CEQ $sourcePackage).archive_sha256
        if ($row.os -ceq 'macos') {
            $proof | Add-Member -NotePropertyName signing_sha256 -NotePropertyValue $smokes[0].signing_sha256
            $current = $proof | ConvertTo-Json -Depth 16 | ConvertFrom-Json -DateKind String
            $current.workflow_attempt = '2'
            $current.runtime_host = @{ os_version=(Get-P4kxMacosReleaseRunnerVersion); os_build='26A434'; architecture='arm64' }
            $smokes[0].current_hosted_smoke = New-P4kxMacosCurrentHostedSmoke $current
        }
    }
    if ($row.os -ceq 'linux') {
        $fixtureVersion = Get-P4kxLinuxLifecycleFixtureVersion
        $settings = Get-P4kxLinuxPackaging
        $lifecycle = @(foreach ($format in @('deb', 'flatpak')) {
            $executed = @($smokes | Where-Object package -CEQ $format)[0]
            if ($format -ceq 'deb') {
                $identity = "p4kx:$($row.deb_arch)"
                $baseline = Get-P4kxDebianVersion $fixtureVersion
                $candidate = Get-P4kxDebianVersion $version
            } else {
                $identity = "app/$($settings.application_id)/$($row.unix_arch)/$($settings.flatpak.application_branch)"
                $baseline = 'e' * 64
                $candidate = 'd' * 64
                $executed.producer.flatpak = @{
                    app_ref=$identity; app_commit=$candidate
                    runtime_ref="runtime/$($settings.flatpak.runtime)/$($row.unix_arch)/$($settings.flatpak.runtime_branch)"
                    sdk_ref="runtime/$($settings.flatpak.sdk)/$($row.unix_arch)/$($settings.flatpak.runtime_branch)"
                    runtime_commit='c' * 64; sdk_commit='b' * 64; permissions=$settings.flatpak.finish_args
                }
            }
            @{
                schema=1; target=$row.target; revision=$revision; package=$format
                fixture_kind='same-source-lower-package-version'
                baseline=@{identity=$identity; installed=$baseline; version=$fixtureVersion; archive_sha256='c' * 64}
                candidate=@{identity=$identity; installed=$candidate; version=$version; archive_sha256=$executed.archive_sha256}
                candidate_launch='success'; uninstalled='success'; profile_preserved='success'
            }
        })
        $linuxHost = @{
            distribution_id = 'ubuntu'; os_version_id = '24.04'
            os_version = '24.04.5 LTS (Noble Numbat)'; kernel_release = '6.17.0-1015-azure'
        }
        if ($row.arch -ceq 'amd64') {
            $linuxHost.image_os = 'ubuntu24'
            $linuxHost.image_version = '20261116.315.1'
        }
        $proof | Add-Member -NotePropertyMembers @{
            linux_lifecycle = $lifecycle; runtime_host = $linuxHost; observed_glibc = 'glibc 2.39'
        }
    }
    if ($row.os -ceq 'windows') {
        $msi = Get-P4kxAssetName -Target $row.target -Version $version -Package msi
        $msiHash = (Get-FileHash -LiteralPath (Join-Path $Directory $msi) -Algorithm SHA256).Hash.ToLowerInvariant()
        $reports = @(& (Join-Path $PSScriptRoot 'test-msi-path-verification.ps1') -Split -FixtureTarget $row.target -FixtureRevision $revision -FixtureMsiSha256 $msiHash -FixtureRunId '1' -FixtureAttempt $proof.workflow_attempt)
        if ($reports.Count -ne 1 -or $reports[0] -isnot [Collections.IDictionary] -or $reports[0].scope -cne 'native-synthetic') {
            throw 'The pure MSI fixture must return exactly one synthetic report in its own script scope.'
        }
        $earlier = & (Join-Path $PSScriptRoot 'test-msi-path-verification.ps1') -Split -FixtureTarget $row.target -FixtureRevision $revision -FixtureMsiSha256 $msiHash -FixtureRunId '1' -FixtureAttempt '1'
        $reports[0].path = $earlier.path
        $portable = Get-P4kxWindowsPortableIdentity $row.target $version $revision '1' 'p4kx-org/p4kx'
        $portable.schema = 2L
        $portable.attempt = '1'
        $portable.os_version = 'fixture'
        $portable.image_os = 'windows'
        $portable.image_version = '2026-11-01T00:00:00.0000000+00:00'
        $portable.runtime_sha256 = 'c' * 64
        $portable.manifests = [ordered]@{'x86_64-pc-windows-msvc'=('1'*64); 'aarch64-pc-windows-msvc'=('2'*64)}
        $portable.existing_folder = [ordered]@{
            target=$row.target; revision=$revision; run='1'; attempt='1'; manifests=$portable.manifests
            stages=@('installed-permissions','repaired-permissions','rollback-permissions','upgraded-permissions',
                'empty-folder-removed','occupied-installed','foreign-content-preserved')
        }
        $json = $portable | ConvertTo-Json -Compress -Depth 6
        $proof | Add-Member -NotePropertyName windows_verification -NotePropertyValue @{
            portable=$portable
            portable_proof_sha256=[Convert]::ToHexStringLower([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($json)))
            path_artifact_id='123'; product_artifact_id='124'
            installer_proof_sha256=('a'*64); path_proof_sha256=('b'*64)
        }
        $proof | Add-Member -NotePropertyName installer -NotePropertyValue @{profile_preserved=$true;
            lifecycle='success'; repair='success'; rollback='success'; path_contract=$reports[0]
            installed_states=@(New-TestMsiStates $row)
        }
    }
    $name = "$prefix-runtime.json"
    $proof | ConvertTo-Json -Depth 24 | Set-Content -LiteralPath (Join-Path $Directory $name) -Encoding utf8NoBOM
}

& $validator -AssetDirectory $Directory -Version $version -Revision $revision -ReleaseRunId '1'
$notesFixture = Join-Path $Directory 'release-notes-fixture'
$notesAssets = Join-Path $notesFixture 'assets'
New-Item -ItemType Directory -Path $notesAssets | Out-Null
foreach ($fixture in Get-ChildItem -LiteralPath $Directory -File) {
    Copy-Item -LiteralPath $fixture.FullName -Destination $notesAssets
}
foreach ($row in $contract.targets) {
    $prefix = Get-P4kxAssetPrefix $row $version
    if ($row.os -cin @('linux', 'windows')) {
        Set-Content -LiteralPath (Join-Path $notesAssets "$prefix-package-tools.json") -Value '{"scope":"synthetic"}'
    }
    if ($row.os -ceq 'linux') {
        foreach ($format in $row.packages) {
            $package = Get-P4kxAssetName -Target $row.target -Version $version -Package $format
            Set-Content -LiteralPath (Join-Path $notesAssets "$package.producer.json") -Value '{"scope":"synthetic"}'
        }
    }
}
$addon = Join-Path $notesAssets "p4kx_importer-$($version).zip"
Set-Content -LiteralPath $addon -Value 'synthetic Blender extension'
. (Join-Path $PSScriptRoot 'macos-blender-test-fixture.ps1')
$addonHash = (Get-FileHash -LiteralPath $addon -Algorithm SHA256).Hash.ToLowerInvariant()
$macosProofPath = Join-Path $notesAssets "P4KX-$version-macos-aarch64-runtime.json"
$macosRuntime = ConvertFrom-P4kxEvidenceJson (Get-Content -LiteralPath $macosProofPath -Raw) -AsHashtable -PreserveDates
$current = $macosRuntime.package_smokes[0].current_hosted_smoke
$macosRuntime.blender = New-P4kxTestBlenderReceipt $macosRuntime minimum '52' $addonHash
$current.blender = New-P4kxTestBlenderReceipt $current current '52' $addonHash
$macosRuntime | ConvertTo-Json -Depth 24 | Set-Content -LiteralPath $macosProofPath -Encoding utf8NoBOM
$notesInput = Join-Path $notesFixture 'changes.md'
$notesOutput = Join-Path $notesFixture 'notes.md'
$releaseBody = Join-Path $notesFixture 'release-body.md'
Set-Content -LiteralPath $notesInput -Value 'Synthetic release notes' -Encoding utf8NoBOM
$assembler = Join-Path $PSScriptRoot 'assemble-release.ps1'
$assembly = @{
    AssetDirectory = $notesAssets; NotesPath = $notesInput; OutputNotesPath = $notesOutput
    OutputReleaseBodyPath = $releaseBody
    Repository = 'p4kx-org/p4kx'; Version = $version; Revision = $revision
}
$duplicatePath = Join-Path $notesFixture './notes.md'
$failure = try { & $assembler @assembly -OutputReleaseBodyPath $duplicatePath | Out-Null } catch { $_.Exception.Message }
if ($failure -cne 'Complete notes and GitHub body require separate paths.') {
    throw 'Release assembly accepted identical paths for its two outputs.'
}
$assemblyArguments = foreach ($argument in $assembly.GetEnumerator()) {
    "-$($argument.Key)"
    $argument.Value
}
& pwsh -NoLogo -NoProfile -NonInteractive -File $assembler @assemblyArguments
if ($LASTEXITCODE -ne 0) { throw 'Release assembly failed in a clean PowerShell session.' }
$failure = try { & $assembler @assembly -TagAttestations | Out-Null } catch { $_.Exception.Message }
if ($failure -cnotmatch 'requires signed Windows AMD64 desktop evidence') {
    throw 'Tagged assembly accepted an absent Windows AMD64 desktop receipt.'
}
$receipt = Join-Path $notesFixture 'windows-desktop-evidence.json'
$desktop = @{
    TagAttestations=$true; WindowsDesktopEvidencePath=$receipt; ReleaseRunId='1'
}
Set-Content -LiteralPath $receipt -Value '[]' -Encoding utf8NoBOM
$failure = try { & $assembler @assembly @desktop | Out-Null } catch { $_.Exception.Message }
if ($failure -cnotmatch 'Missing Windows AMD64 desktop evidence') {
    throw 'Tagged assembly did not forward the desktop receipt into the native gate.'
}
$notes = Get-Content -LiteralPath $notesOutput -Raw
if ($notes -cnotmatch 'ad-hoc signed because Developer ID was unavailable' -or $notes -cnotmatch 'Open Anyway') {
    throw 'Release notes omitted the macOS ad-hoc signing disclosure.'
}
if ($notes -cmatch 'gh attestation verify' -or
    $notes -cnotmatch '(?m)^This validation run did not generate Sigstore attestations\.\r?$') {
    throw 'Validation-only release notes claimed attestations that this run did not generate.'
}
$body = Get-Content -LiteralPath $releaseBody -Raw
if ($body -cne $notes) { throw 'A short release body differs from the assembled notes.' }
$limit = 125000
$notice = 'Synthetic legal notice.'
$changes = "### Added`n`n- " + ('a' * $limit) + "`n`n---`n`n$notice"
$scan = Join-Path $notesFixture 'scan.md'
$scanText = '## Security scan'
Set-Content -LiteralPath $notesInput -Value $changes -Encoding utf8NoBOM
Set-Content -LiteralPath $scan -Value $scanText -Encoding utf8NoBOM
& $assembler @assembly -VirusTotalNotePath $scan
$body = Get-Content -LiteralPath $releaseBody -Raw
$full = Get-Content -LiteralPath $notesOutput -Raw
$link = "[Complete changelog for P4KX $version](https://github.com/p4kx-org/p4kx/blob/$revision/CHANGELOG.md)"
if ($body.Length -gt $limit -or $body.Contains($changes) -or -not $body.Contains($link) -or
    -not $full.StartsWith($changes, [StringComparison]::Ordinal) -or $full.Length -le $limit) {
    throw 'Oversized release notes lost the complete copy or produced an invalid GitHub body.'
}
foreach ($required in @($notice, $scanText, '## macOS distribution', '## Build provenance', '## Checksums')) {
    if (-not $full.Contains($required) -or -not $body.Contains($required)) {
        throw "Release bodies lost required information '$required'."
    }
}
& (Join-Path $PSScriptRoot 'test-release-text.ps1') -Assembly $assembly -Scan $scan -Changes $changes -ScanText $scanText
Set-Content -LiteralPath $scan -Value ($scanText + ('b' * $limit)) -Encoding utf8NoBOM
$failure = try { & $assembler @assembly -VirusTotalNotePath $scan | Out-Null } catch { $_.Exception.Message }
if ($failure -cne 'Required release information exceeds the GitHub release body limit.') {
    throw 'Release assembly accepted required information that does not fit the GitHub body.'
}
Set-Content -LiteralPath $notesInput -Value 'Synthetic release notes' -Encoding utf8NoBOM

$releaseWorkflow = (Get-Content -LiteralPath (Join-Path $PSScriptRoot '../workflows/release.yml') -Raw).Replace("`r`n", "`n")
if (-not $releaseWorkflow.Contains("-OutputReleaseBodyPath notes/release-body.md") -or
    -not $releaseWorkflow.Contains("'--notes-file', 'notes/release-body.md'") -or
    -not $releaseWorkflow.Contains("notes/final-notes.md`n            notes/release-body.md") -or
    $releaseWorkflow.Contains('--generate-notes')) {
    throw 'The release workflow must retain complete notes and publish the bounded body directly.'
}
if (-not $releaseWorkflow.Contains('$arguments += @(Get-P4kxReleaseFiles -Directory assets -Plan $plan -TagAttestations -IncludeChecksums | ForEach-Object FullName)')) {
    throw 'Publication must use only the complete checked set of tagged assets.'
}
$desktopRow = $contract.targets | Where-Object { Test-P4kxWindowsDesktopTarget $_ }
$desktopRuntime = Get-Content -LiteralPath (Join-Path $notesAssets "$(Get-P4kxAssetPrefix $desktopRow $version)-runtime.json") -Raw | ConvertFrom-Json -DateKind String
$portable = $desktopRuntime.package_smokes | Where-Object package -CEQ 'portable-zip'
$checks = @{}
foreach ($name in (Get-P4kxWindowsDesktopRequiredChecks)) {
    $checks[$name] = @{outcome='success'; observation='Synthetic desktop check'}
}
$checks.viewer.observation = '2026-11-01T00:00:00.0000000+00:00'
$checks.file_dialogs.expected_sha256 = 'c' * 64
$checks.file_dialogs.observed_sha256 = 'c' * 64
$checks.no_audio_device.test = 'a_missing_device_is_reported_to_the_player_and_does_not_panic'
$checks.hardware_gpu = @{outcome='unavailable'; observation='Synthetic GPU attribution unavailable'}
$record = @{
    schema=1; scope='native-device'; target=$desktopRow.target; version=$version; revision=$revision
    workflow_run=$desktopRuntime.workflow_run; workflow_attempt=$desktopRuntime.workflow_attempt
    package=$portable.package; package_filename=(Get-P4kxAssetName -Target $desktopRow.target -Version $version -Package $portable.package)
    archive_sha256=$portable.archive_sha256; gui_sha256=($portable.binaries | Where-Object name -CEQ 'p4kx-gui').sha256
    fixture_revision=$revision; tested_on='2026-11-23'
    host=@{os='windows'; architecture='amd64'; os_version='Windows 11'; os_build_or_kernel='synthetic'
        desktop_session='interactive'; gpu='synthetic adapter'; gpu_driver='synthetic driver'; audio_backend='WASAPI'}
    checks=$checks
}
ConvertTo-Json -InputObject @($record) -Depth 15 | Set-Content -LiteralPath $receipt -Encoding utf8NoBOM
Remove-Item -LiteralPath (Join-Path $notesAssets 'SHA256SUMS.txt'),(Join-Path $notesAssets 'SHA3-512SUMS.txt')
& (Join-Path $PSScriptRoot 'test-tagged-release-asset-admission.ps1') -Assembly $assembly -Desktop $desktop -FixtureDirectory $notesFixture
$macosRuntime = Get-Content -LiteralPath $macosProofPath -Raw | ConvertFrom-Json -DateKind String
$macosRuntime.package_smokes[0].current_hosted_smoke.runtime_host.os_version = '27.2.1'
$macosRuntime | ConvertTo-Json -Depth 24 | Set-Content -LiteralPath $macosProofPath -Encoding utf8NoBOM
& $validator -AssetDirectory $notesAssets -Version $version -Revision $revision
$failure = try { & $assembler @assembly @desktop | Out-Null } catch { $_.Exception.Message }
if ($failure -cnotmatch 'Tagged release requires the pinned macOS') {
    throw 'Tagged assembly accepted a different macOS version from the same major series.'
}
$macosRuntime.package_smokes[0].current_hosted_smoke.runtime_host.os_version = Get-P4kxMacosReleaseRunnerVersion
$macosRuntime.package_smokes[0].signing.reason = 'package-dry-run'
$macosRuntime.package_smokes[0].current_hosted_smoke.signing.reason = 'package-dry-run'
$macosRuntime | ConvertTo-Json -Depth 24 | Set-Content -LiteralPath $macosProofPath -Encoding utf8NoBOM
$failure = try { & $assembler @assembly @desktop | Out-Null } catch { $_.Exception.Message }
if ($failure -cnotmatch 'A dry-run DMG cannot be published') {
    throw 'Tagged assembly accepted a dry-run DMG with a valid Windows desktop receipt.'
}
foreach ($row in $contract.targets) {
    $proofPath = Join-Path $Directory "$(Get-P4kxAssetPrefix $row $version)-runtime.json"
    $original = Get-Content -LiteralPath $proofPath -Raw
    $changed = $original | ConvertFrom-Json -DateKind String
    $otherPackage = if ($row.os -ceq 'windows') { 'msi' } else { 'app-image' }
    $otherDigest = if ($row.os -ceq 'macos') { 'f' * 64 } else {
        ($changed.package_smokes | Where-Object package -CEQ $otherPackage).archive_sha256
    }
    if ($otherDigest -ceq $changed.archive_sha256) { throw 'Fixture package digests must differ.' }
    $changed.archive_sha256 = $otherDigest
    $changed | ConvertTo-Json -Depth 24 | Set-Content -LiteralPath $proofPath -Encoding utf8NoBOM
    $rejected = $false
    try { & $validator -AssetDirectory $Directory -Version $version -Revision $revision | Out-Null }
    catch { $rejected = $true }
    finally { Set-Content -LiteralPath $proofPath -Value $original -Encoding utf8NoBOM }
    if (-not $rejected) { throw "Release accepted the $otherPackage digest as the source archive for $($row.target)." }

    $foreign = $original | ConvertFrom-Json -DateKind String
    $foreign.workflow_run = 'https://github.com/p4kx-org/p4kx/actions/runs/2'
    $foreign | ConvertTo-Json -Depth 24 | Set-Content -LiteralPath $proofPath -Encoding utf8NoBOM
    try {
        $failure = try { & $validator -AssetDirectory $Directory -Version $version -Revision $revision -ReleaseRunId '1' | Out-Null }
        catch { $_.Exception.Message }
        if ($failure -cne 'Native runtime evidence belongs to another workflow run.') {
            throw "Release accepted or misclassified a foreign workflow run for $($row.target)."
        }
    } finally {
        Set-Content -LiteralPath $proofPath -Value $original -Encoding utf8NoBOM
    }
}
$windows = Get-P4kxPlatform -Target 'aarch64-pc-windows-msvc'
$windowsProofPath = Join-Path $Directory "$(Get-P4kxAssetPrefix $windows $version)-runtime.json"
$originalProof = Get-Content -LiteralPath $windowsProofPath -Raw
foreach ($mutation in @(
    { param($proof) $proof.installer.installed_states = $proof.installer.installed_states[0..8] },
    { param($proof) $proof.installer.installed_states[1].phase = 'installed' },
    { param($proof) $proof.installer.installed_states[0].runtime = 'cli-mcp' },
    { param($proof) $proof.installer.installed_states[3].runtime = 'cli-mcp-gui' },
    { param($proof) $proof.installer.installed_states[6].runtime = 'cli-mcp' },
    { param($proof) $proof.installer.installed_states[4].runtime = 'executed' },
    { param($proof) $proof.installer.installed_states[0].PSObject.Properties.Remove('runtime_sha256') },
    { param($proof) $proof.installer.installed_states[1].PSObject.Properties.Remove('runtime_sha256') },
    { param($proof) $proof.installer.installed_states[2].runtime_sha256 = 'e'*64 },
    { param($proof) $proof.installer.installed_states[3].runtime_sha256 = $null },
    { param($proof) $proof.installer.installed_states[4].runtime_sha256 = 'F'*64 },
    { param($proof) $proof.installer.installed_states[5].runtime_sha256 = @(('e'*64)) },
    { param($proof) $proof.installer.installed_states[8].runtime_sha256 = 'e'*63 },
    { param($proof) $proof.installer.installed_states[0].phase = @('installed') },
    { param($proof) $proof.installer.installed_states[7].state.target = $proof.target },
    { param($proof) $proof.installer.installed_states[8].state.folder_acl_sha256 = 'f'*64 },
    { param($proof) $proof.installer.installed_states[4].state.shortcut.acl_sha256 = 'f'*64 },
    { param($proof) $proof.installer.installed_states[9].state.files[0].acl_sha256 = 'f'*64 },
    { param($proof) $proof.installer.installed_states[5].state.files[0].sha256 = 'f'*64 },
    { param($proof) $proof.installer.installed_states[2].state.shortcut.arguments = 'unexpected' },
    { param($proof) $proof.installer.installed_states[0].state.files[1] = $proof.installer.installed_states[0].state.files[0] },
    { param($proof)
        foreach ($entry in $proof.installer.installed_states) {
            $entry.state.files = @($entry.state.files | Where-Object name -CNE 'CHANGELOG.md')
        }
    },
    { param($proof) $proof.binaries[1].sha256 = 'f'*64 },
    { param($proof) $proof.binaries[0].machine = 34404 }
)) {
    $changed = $originalProof | ConvertFrom-Json -DateKind String
    & $mutation $changed
    $rejected = $false
    try { Assert-P4kxMsiStateEvidence $changed.installer.installed_states $windows $changed.binaries } catch { $rejected = $true }
    if (!$rejected) { throw "Invalid MSI state evidence accepted by the release gate ($mutation)." }
}
foreach ($mutation in @(
    { param($proof) $proof.PSObject.Properties.Remove('installer') },
    { param($proof) $proof.installer.PSObject.Properties.Remove('installed_states') },
    { param($proof)
        foreach ($entry in $proof.installer.installed_states) {
            if ($entry.phase.Contains('amd64')) { $entry.state.files[0].sha256 = 'e'*64 }
        }
    },
    { param($proof) $proof.installer = @($proof.installer) },
    { param($proof) $proof.installer.lifecycle = @() },
    { param($proof) $proof.installer.repair = @('success') },
    { param($proof) $proof.installer.rollback = $true },
    { param($proof) $proof.installer.repair = 'skipped' },
    { param($proof) $proof.installer.profile_preserved = $false },
    { param($proof) $proof.installer.path_contract.path.attempt = '999' },
    { param($proof) $proof.windows_verification = @($proof.windows_verification) },
    { param($proof) $proof.installer.path_contract.product = @($proof.installer.path_contract.product) },
    { param($proof)
        $v = $proof.windows_verification
        $v.portable = @($v.portable)
        $v.portable_proof_sha256 = Get-P4kxPortableJsonDigest (ConvertTo-Json -InputObject $v.portable -Depth 6 -Compress)
    },
    { param($proof) $proof.windows_verification.PSObject.Properties.Remove('portable') },
    { param($proof) $proof.windows_verification.portable_proof_sha256 = 'f'*64 },
    { param($proof)
        $v = $proof.windows_verification
        $v.portable.PSObject.Properties.Remove('existing_folder')
        $v.portable_proof_sha256 = Get-P4kxPortableJsonDigest ($v.portable | ConvertTo-Json -Depth 6 -Compress)
    },
    { param($proof)
        $v = $proof.windows_verification
        $v.portable.attempt = $v.portable.existing_folder.attempt = '2'
        $v.portable_proof_sha256 = Get-P4kxPortableJsonDigest ($v.portable | ConvertTo-Json -Depth 6 -Compress)
    },
    { param($proof)
        $v = $proof.windows_verification
        $v.portable.manifests.'x86_64-pc-windows-msvc' = $v.portable.existing_folder.manifests.'x86_64-pc-windows-msvc' = 'f'*64
        $v.portable_proof_sha256 = Get-P4kxPortableJsonDigest ($v.portable | ConvertTo-Json -Depth 6 -Compress)
    },
    { param($proof) $proof.windows_verification.path_artifact_id = $proof.windows_verification.product_artifact_id },
    { param($proof) $proof.windows_verification.path_proof_sha256 = $proof.windows_verification.installer_proof_sha256 },
    { param($proof) $proof.windows_verification.PSObject.Properties.Remove('path_artifact_id') },
    { param($proof) $proof.installer.path_contract.PSObject.Properties.Remove('path') },
    { param($proof) $proof.installer.path_contract.run = '2' },
    { param($proof) $proof.workflow_attempt = '1' },
    { param($proof) $proof.installer.path_contract.path.raw_cases = @($proof.installer.path_contract.path.raw_cases | Select-Object -Skip 1) },
    { param($proof) $proof.package_smokes = @($proof.package_smokes | Select-Object -First 1) },
    { param($proof) $proof.package_smokes[0].archive_sha256 = 'f' * 64 },
    { param($proof) $proof.package_smokes[0].binaries[0].sha256 = 'f' * 64 },
    { param($proof) $proof.package_smokes[0].package = @($proof.package_smokes[0].package) },
    { param($proof) $proof.package_smokes[0].target = @() },
    { param($proof) $proof.package_smokes[0].archive_sha256 = @($proof.package_smokes[0].archive_sha256) },
    { param($proof) $proof.package_smokes[0].runtime = @($proof.package_smokes[0].runtime) },
    { param($proof) $proof.package_smokes[0].runtime.gui_frames = @() },
    { param($proof) $proof.package_smokes[0].runtime.gui_frames = 'skipped' }
)) {
    $changed = $originalProof | ConvertFrom-Json -DateKind String
    & $mutation $changed
    $changed | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $windowsProofPath -Encoding utf8NoBOM
    $rejected = $false
    try { & $validator -AssetDirectory $Directory -Version $version -Revision $revision | Out-Null } catch { $rejected = $true }
    if (-not $rejected) { throw "Incomplete or mismatched executed package evidence was accepted ($mutation)." }
}
$originalProof | Set-Content -LiteralPath $windowsProofPath -Encoding utf8NoBOM
$linux = @($contract.targets | Where-Object os -EQ linux)[0]
$linuxProofPath = Join-Path $Directory "$(Get-P4kxAssetPrefix $linux $version)-runtime.json"
$linuxOriginal = Get-Content -LiteralPath $linuxProofPath -Raw
$transformed = $linuxOriginal | ConvertFrom-Json -DateKind String
$appImage = @($transformed.package_smokes | Where-Object package -CEQ 'app-image')[0]
$appImage.binaries[0].sha256 = 'f' * 64
$appImage.producer.binaries[0].sha256 = 'f' * 64
$transformed | ConvertTo-Json -Depth 16 | Set-Content -LiteralPath $linuxProofPath -Encoding utf8NoBOM
& $validator -AssetDirectory $Directory -Version $version -Revision $revision | Out-Null
foreach ($mutation in @(
    { param($proof) ($proof.package_smokes | Where-Object package -CEQ 'deb').producer.transformations = @() },
    { param($proof) ($proof.package_smokes | Where-Object package -CEQ 'flatpak').producer.flatpak.runtime_ref = 'foreign' },
    { param($proof) ($proof.package_smokes | Where-Object package -CEQ 'flatpak').producer.flatpak.sdk_commit = @() },
    { param($proof) ($proof.package_smokes | Where-Object package -CEQ 'flatpak').producer.flatpak.permissions[0] = 'extra' },
    { param($proof) $proof.package_smokes[0].producer.schema = '1' },
    { param($proof) $proof.package_smokes[0].producer.revision = @() },
    { param($proof) $proof.package_smokes[0].producer.archive_sha256 = @() },
    { param($proof) $proof.package_smokes[0].producer.transformations = 'strip-unneeded' },
    { param($proof) $proof.package_smokes[0].producer.binaries[0].text_sha256 = @() },
    { param($proof) ($proof.package_smokes | Where-Object package -CEQ 'app-image').producer.corresponding_source.sha256 = @() },
    { param($proof) $proof.package_smokes[0].producer.binaries[0].text_sha256 = 'f' * 64 },
    { param($proof) $proof.package_smokes[0].producer.source_binaries[0].sha256 = 'f' * 64 },
    { param($proof) $proof.package_smokes[0].producer.package = 'app-image' },
    { param($proof) ($proof.package_smokes | Where-Object package -CEQ 'app-image').producer.corresponding_source.sha256 = 'f' * 64 },
    { param($proof) ($proof.package_smokes | Where-Object package -CEQ 'app-image').PSObject.Properties.Remove('appimage_fuse_launch') },
    { param($proof) ($proof.package_smokes | Where-Object package -CEQ 'app-image').appimage_fuse_launch = @('success') },
    { param($proof) ($proof.package_smokes | Where-Object package -CEQ 'app-image').appimage_fuse_launch = 'skipped' },
    { param($proof) ($proof.package_smokes | Where-Object package -CEQ 'flatpak').documents.game_alias_refusal = 'skipped' },
    { param($proof) ($proof.package_smokes | Where-Object package -CEQ 'flatpak').documents.revision = 'f' * 40 },
    { param($proof) $proof.PSObject.Properties.Remove('runtime_host') },
    { param($proof) $proof.runtime_host = @($proof.runtime_host) },
    { param($proof) $proof.runtime_host.distribution_id = 'debian' },
    { param($proof) $proof.runtime_host.distribution_id = @('ubuntu') },
    { param($proof) $proof.runtime_host.os_version_id = '26.04' },
    { param($proof) $proof.runtime_host.os_version_id = 24.04 },
    { param($proof) $proof.runtime_host.os_version = '24.040 LTS' },
    { param($proof) $proof.runtime_host.PSObject.Properties.Remove('kernel_release') },
    { param($proof) $proof.runtime_host.kernel_release = 'unknown' },
    { param($proof) $proof.runtime_host.image_os = @('ubuntu24') },
    { param($proof) $proof.runtime_host.image_version = '' },
    { param($proof) $proof.PSObject.Properties.Remove('observed_glibc') },
    { param($proof) $proof.observed_glibc = 'glibc 2.40' },
    { param($proof) $proof.PSObject.Properties.Remove('linux_lifecycle') },
    { param($proof) $proof.linux_lifecycle = @($proof.linux_lifecycle[0], $proof.linux_lifecycle[0]) },
    { param($proof) $proof.linux_lifecycle[0].schema = 1.0 },
    { param($proof) $proof.linux_lifecycle[0].candidate = @($proof.linux_lifecycle[0].candidate) },
    { param($proof) $proof.linux_lifecycle[0].baseline.archive_sha256 = @() },
    { param($proof) $proof.linux_lifecycle[0].candidate.installed = @() },
    { param($proof) $proof.linux_lifecycle[0].uninstalled = @() },
    { param($proof) $proof.linux_lifecycle[1].profile_preserved = @('success') },
    { param($proof) $proof.linux_lifecycle[1].baseline.installed = @() },
    {
        param($proof)
        $flatpak = ($proof.package_smokes | Where-Object package -CEQ 'flatpak').producer.flatpak
        $flatpak.app_commit = $proof.linux_lifecycle[1].candidate.installed = 'invalid'
    },
    {
        param($proof)
        $flatpak = ($proof.package_smokes | Where-Object package -CEQ 'flatpak').producer.flatpak
        $flatpak.app_ref = $proof.linux_lifecycle[1].baseline.identity = $proof.linux_lifecycle[1].candidate.identity = 'foreign'
    },
    { param($proof) $proof.linux_lifecycle[0].baseline.installed = $proof.linux_lifecycle[0].candidate.installed },
    { param($proof) $proof.linux_lifecycle[1].baseline.installed = $proof.linux_lifecycle[1].candidate.installed },
    { param($proof) $proof.linux_lifecycle[1].candidate.identity = 'app/io.github.foreign/x86_64/stable' },
    { param($proof) $proof.linux_lifecycle[0].candidate.archive_sha256 = 'f' * 64 },
    { param($proof) $proof.linux_lifecycle[1].revision = 'f' * 40 },
    { param($proof) $proof.linux_lifecycle[1].profile_preserved = 'skipped' },
    { param($proof) $proof.linux_lifecycle[0].candidate_launch = 'skipped' },
    { param($proof) $proof.linux_lifecycle[1].uninstalled = 'failed' }
)) {
    $changed = $linuxOriginal | ConvertFrom-Json -DateKind String
    & $mutation $changed
    $changed | ConvertTo-Json -Depth 16 | Set-Content -LiteralPath $linuxProofPath -Encoding utf8NoBOM
    $rejected = $false
    try { & $validator -AssetDirectory $Directory -Version $version -Revision $revision | Out-Null } catch { $rejected = $true }
    if (-not $rejected) { throw "Changed Linux identity or incomplete portal/lifecycle evidence was accepted ($mutation)." }
}
$linuxOriginal | Set-Content -LiteralPath $linuxProofPath -Encoding utf8NoBOM
$row = $contract.targets[1]
$packageName = Get-P4kxAssetName -Target $row.target -Version $version -Package $row.packages[0]
$packagePath = Join-Path $Directory $packageName
$originalBytes = [IO.File]::ReadAllBytes($packagePath)
[IO.File]::WriteAllBytes($packagePath, [byte[]]::new(0))
$rejected = $false
try { & $validator -AssetDirectory $Directory -Version $version -Revision $revision | Out-Null } catch { $rejected = $true }
if (-not $rejected) { throw 'An empty ARM64 package was accepted.' }
[IO.File]::WriteAllBytes($packagePath, $originalBytes)

$proofPath = Join-Path $Directory "$(Get-P4kxAssetPrefix $row $version)-runtime.json"
$proof = Get-Content -LiteralPath $proofPath -Raw | ConvertFrom-Json -DateKind String
$proof.runtime.gui_frames = 'skipped'
$windowsFinal = Get-Content -LiteralPath $proofPath -Raw
$proof | ConvertTo-Json -Depth 24 | Set-Content -LiteralPath $proofPath -Encoding utf8NoBOM
$rejected = $false
try { & $validator -AssetDirectory $Directory -Version $version -Revision $revision | Out-Null } catch { $rejected = $true }
if (-not $rejected) { throw 'A skipped ARM64 GUI runtime check was accepted.' }
$windowsFinal | Set-Content -LiteralPath $proofPath -Encoding utf8NoBOM
& (Join-Path $PSScriptRoot 'test-release-metadata.ps1') -Directory $Directory -Version $version -Revision $revision -Target $contract.targets[0].target
& (Join-Path $PSScriptRoot 'test-macos-release-evidence.ps1') -AssetDirectory $Directory -Version $version -Revision $revision
Write-Output 'PASS: complete release matrix; missing/changed/skipped package evidence, empty ARM64 package and skipped GUI proof rejected.'
