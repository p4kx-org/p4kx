param(
    [Parameter(Mandatory)][string]$AssetDirectory,
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$Revision,
    [string]$WindowsDesktopEvidencePath,
    [string]$ReleaseRunId,
    [switch]$RequireStableMacosRelease
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')
. (Join-Path $PSScriptRoot 'native-evidence.ps1')
. (Join-Path $PSScriptRoot 'package-release-evidence.ps1')
. (Join-Path $PSScriptRoot 'target-sbom-document.ps1')
. (Join-Path $PSScriptRoot 'windows-portable-proof.ps1')
$contract = Get-P4kxPlatformContract
if ($ReleaseRunId -and $ReleaseRunId -cnotmatch '\A[1-9][0-9]*\z') {
    throw 'The expected release run ID must be a positive decimal string.'
}
$desktopReceipts = $null
if ($WindowsDesktopEvidencePath) {
    if (-not $ReleaseRunId) {
        throw 'Windows AMD64 desktop validation requires the original release run ID.'
    }
    . (Join-Path $PSScriptRoot 'windows-desktop-device-evidence.ps1')
    $desktopReceipts = ConvertFrom-P4kxEvidenceJson (Get-Content -LiteralPath $WindowsDesktopEvidencePath -Raw) -PreserveDates
    Assert-P4kxWindowsDesktopReceiptRows $desktopReceipts $contract
}
if ($Revision -cnotmatch '^(?:[0-9a-f]{40}|[0-9a-f]{64})$') { throw 'Release revision must be a full Git commit digest.' }
$pinLines = & (Join-Path $PSScriptRoot 'check-build-tools.ps1')
$compiler = ($pinLines | Where-Object { $_.StartsWith('rust-version=') }).Substring('rust-version='.Length)
$nextest = ($pinLines | Where-Object { $_.StartsWith('nextest-version=') }).Substring('nextest-version='.Length)

$windowsStates = @{}
$windowsManifests = $null
foreach ($row in $contract.targets) {
    foreach ($package in $row.packages) {
        $name = Get-P4kxAssetName -Target $row.target -Version $Version -Package $package
        $file = Get-Item -LiteralPath (Join-Path $AssetDirectory $name) -ErrorAction Stop
        if (-not $file.PSIsContainer -and $file.Length -gt 0) { continue }
        throw "Missing or empty required package '$name'."
    }
    foreach ($binary in @('p4kx', 'p4kx-gui', 'p4kx-mcp')) {
        $name = "P4KX-$Version-$($row.target)-$binary.cdx.json"
        $sbom = ConvertFrom-P4kxEvidenceJson (Get-Content -LiteralPath (Join-Path $AssetDirectory $name) -Raw)
        Assert-P4kxTargetSbom $sbom $binary $row.target $Version 'application'
    }
    $name = "P4KX-$Version-$($row.target)-runtime.json"
    # The portable receipt digest covers the exact spelling of timestamp-shaped strings.
    $runtime = ConvertFrom-P4kxEvidenceJson (Get-Content -LiteralPath (Join-Path $AssetDirectory $name) -Raw) -PreserveDates
    if (!(Test-P4kxEvidenceObject $runtime)) { throw "Expected a native runtime object in '$name'." }
    Assert-P4kxArchiveEvidence -Metadata $runtime -Platform $row -Revision $Revision -Compiler $compiler -Nextest $nextest
    Assert-P4kxRuntimeEvidence -Metadata $runtime -Platform $row -Version $Version -Revision $Revision -ExpectedRunId $ReleaseRunId
    if ($row.os -ceq 'windows') {
        $installer = $runtime.installer.path_contract
        $verification = $runtime.windows_verification
        if (!(Test-P4kxEvidenceObject $verification) -or !(Test-P4kxEvidenceObject $verification.portable)) {
            throw 'Expected Windows verification and portable receipt objects.'
        }
        if (!(Test-P4kxEvidenceObject $runtime.installer) -or !(Test-P4kxEvidenceObject $installer) -or
            !(Test-P4kxEvidenceObject $installer.product) -or !(Test-P4kxEvidenceObject $installer.path) -or
            !(Test-P4kxEvidenceInteger $installer.schema) -or $installer.schema -ne 2 -or
            ![object]::Equals($installer.run, $runtime.workflow_run.Split('/')[-1]) -or
            ![object]::Equals($installer.product.attempt, $runtime.workflow_attempt) -or
            $installer.path.attempt -isnot [string] -or $installer.path.attempt -cnotmatch '\A[1-9][0-9]*\z' -or
            [long]$installer.path.attempt -gt [long]$runtime.workflow_attempt -or
            $runtime.installer.profile_preserved -isnot [bool] -or !$runtime.installer.profile_preserved) {
            throw 'Both native MSI scenarios must belong to the package run and admitted attempts.'
        }
        $json = ConvertTo-Json -InputObject $verification.portable -Compress -Depth 6
        $digest = Get-P4kxPortableJsonDigest $json
        if (![object]::Equals($verification.portable_proof_sha256, $digest)) {
            throw 'The embedded portable receipt differs from the admitted file.'
        }
        $portable = $json | ConvertFrom-Json -AsHashtable -DateKind String -NoEnumerate
        if ($null -eq $windowsManifests) { $windowsManifests = $portable.manifests }
        $expected = Get-P4kxWindowsPortableIdentity $row.target $Version $Revision $installer.run 'p4kx-org/p4kx'
        Assert-P4kxWindowsPortableEnvelope $portable $expected $windowsManifests $installer.path.attempt
        foreach ($key in 'path_artifact_id','product_artifact_id') {
            if ($verification.$key -isnot [string] -or $verification.$key -cnotmatch '\A[1-9][0-9]*\z') {
                throw "Missing native evidence ID at $key."
            }
        }
        foreach ($key in 'installer_proof_sha256','path_proof_sha256') {
            if ($verification.$key -isnot [string] -or $verification.$key -cnotmatch '\A[a-f0-9]{64}\z') {
                throw "Missing native evidence digest at $key."
            }
        }
        if ($verification.path_artifact_id -ceq $verification.product_artifact_id -or
            $verification.path_proof_sha256 -ceq $verification.installer_proof_sha256) {
            throw 'The native MSI scenarios must supply distinct artifacts and proofs.'
        }
    }
    Assert-P4kxPackageRuntime $runtime $row $AssetDirectory $Version
    if ($row.os -ceq 'windows') { $windowsStates[$row.arch] = $runtime.installer.installed_states }
    if ($RequireStableMacosRelease -and $row.os -ceq 'macos') {
        $current = @($runtime.package_smokes)[0].current_hosted_smoke
        Assert-P4kxMacosHostedRole $current.runtime_host $row current -RequireReleaseRunnerVersion
    }
    if ($null -ne $desktopReceipts -and (Test-P4kxWindowsDesktopTarget $row)) {
        Assert-P4kxWindowsDesktopEvidence -Runtime $runtime -Platform $row -Version $Version -Revision $Revision -ReleaseRunId $ReleaseRunId -Records $desktopReceipts
    }
}
Assert-P4kxMsiCompatibilityPayload $windowsStates.amd64 $windowsStates.arm64
$targetCount = @($contract.targets).Count
if ($null -ne $desktopReceipts) { Write-Output 'The Windows AMD64 desktop receipt matches the verified release candidate.' }
$packageCount = @($contract.targets | ForEach-Object packages).Count
$applicationCount = $targetCount * 3
Write-Output "Complete release matrix verified: $packageCount packages, $applicationCount target/binary SBOMs and $targetCount native runtime proofs."
