$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'evidence-scalars.ps1')

function Get-P4kxMacosPublishedArtifactId {
    param([string]$PrimaryOutcome, [string]$PrimaryId, [string]$RetryOutcome, [string]$RetryId)

    [string]$id = if ($PrimaryOutcome -ceq 'success') {
        $PrimaryId
    } elseif ($PrimaryOutcome -ceq 'failure' -and $RetryOutcome -ceq 'success') {
        $RetryId
    }
    if ($id -cnotmatch '\A[1-9][0-9]{0,18}\z') { throw 'No successful macOS package upload has a valid artifact ID.' }
    return $id
}

function Assert-P4kxMacosPackageSigning {
    param($Signing, $ArchiveHash)

    if (!(Test-P4kxEvidenceObject $Signing)) { throw 'Expected a macOS signature evidence object.' }
    $fields = if ($Signing -is [System.Collections.IDictionary]) {
        $Signing.Keys
    } else {
        $Signing.PSObject.Properties.Name
    }
    $required = @('archive_sha256', 'mode', 'notarization', 'package', 'reason', 'signature')
    if (@($fields).Count -ne $required.Count -or (Compare-Object $required $fields -CaseSensitive) -or
        !(Test-P4kxEvidenceSha256 $ArchiveHash) -or ![object]::Equals($Signing.archive_sha256, $ArchiveHash) -or
        ![object]::Equals($Signing.package, 'dmg') -or ![object]::Equals($Signing.signature, 'verified')) {
        throw 'macOS signature evidence does not identify the executed DMG.'
    }
    if ([object]::Equals($Signing.mode, 'developer-id')) {
        if ($null -ne $Signing.reason -or ![object]::Equals($Signing.notarization, 'stapled-and-validated')) {
            throw 'The Developer ID DMG has no validated stapled notarization ticket.'
        }
        return
    }
    if (![object]::Equals($Signing.mode, 'ad-hoc')) { throw 'Unrecognized macOS signing mode.' }
    $reasons = @(
        'package-dry-run', 'developer-id-unavailable', 'notarization-unavailable',
        'developer-id-and-notarization-unavailable'
    )
    if ($Signing.reason -isnot [string] -or !$reasons.Contains($Signing.reason) -or
        ![object]::Equals($Signing.notarization, 'not-requested')) {
        throw 'The ad-hoc DMG lacks its signing reason or reports inconsistent notarization.'
    }
}

function Read-P4kxMacSigningReceipt {
    param(
        [Parameter(Mandatory)][string]$Path,
        [Parameter(Mandatory)]$Build,
        [switch]$DryRun
    )
    $digest = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    if (![object]::Equals($Build.signing_sha256, $digest)) { throw 'The macOS signing receipt digest differs from the producer.' }
    $receipt = Read-P4kxEvidenceObject $Path
    Assert-P4kxMacosPackageSigning $receipt $Build.archive_sha256
    if ($DryRun.IsPresent -ne ($receipt.reason -ceq 'package-dry-run')) {
        throw 'The selected macOS signing mode does not match the requested release or dry run.'
    }
    return $receipt
}

function Assert-P4kxMacMetalEvidence {
    param([Parameter(Mandatory)]$Evidence, [Parameter(Mandatory)]$Build)
    if (!(Test-P4kxEvidenceObject $Evidence) -or
        ![object]::Equals($Evidence.target, $Build.target) -or ![object]::Equals($Evidence.revision, $Build.revision) -or
        !(Test-P4kxEvidenceSha256 $Build.archive_sha256) -or ![object]::Equals($Evidence.archive_sha256, $Build.archive_sha256) -or
        ![object]::Equals($Evidence.outcome, 'success')) {
        throw 'Native Metal execution does not belong to this build and final DMG.'
    }
}

function Assert-P4kxMacVerifiedImage {
    param($VerifiedImageSha256, $ArchiveHash)

    if (!(Test-P4kxEvidenceSha256 $ArchiveHash) -or ![object]::Equals($VerifiedImageSha256, $ArchiveHash)) {
        throw 'The verified macOS disk image digest differs from the release archive.'
    }
}

function Complete-P4kxMacHostedPackageSmoke {
    param(
        [Parameter(Mandatory)][System.Collections.IDictionary]$Smoke,
        [Parameter(Mandatory)]$Build,
        [Parameter(Mandatory)]$Signing,
        [Parameter(Mandatory)]$Metal,
        [Parameter(Mandatory)]$VerifiedImageSha256
    )
    Assert-P4kxMacVerifiedImage $VerifiedImageSha256 $Build.archive_sha256
    $Smoke.archive_sha256 = $Build.archive_sha256
    $Smoke.verified_image_sha256 = $VerifiedImageSha256
    $Smoke.signing = $Signing
    $Smoke.signing_sha256 = $Build.signing_sha256
    $Smoke.mount = 'read-only'
    $Smoke.relocation = 'success'
    $Smoke.cli_symlink = 'success'
    $Smoke.runtime.metal_adapter = $Metal.outcome
    return $Smoke
}

function New-P4kxMacosCurrentHostedSmoke {
    param($Runtime)

    if (@($Runtime.package_smokes).Count -ne 1) { throw 'Expected one current macOS package smoke.' }
    $package = $Runtime.package_smokes[0]
    $checks = [ordered]@{}
    foreach ($check in (Get-P4kxPackagedApplicationChecks)) { $checks[$check] = $package.runtime.$check }
    return [ordered]@{
        scope = $Runtime.scope
        version = $Runtime.version
        revision = $Runtime.revision
        workflow_run = $Runtime.workflow_run
        workflow_attempt = $Runtime.workflow_attempt
        runtime_host = $Runtime.runtime_host
        package = $package.package
        target = $package.target
        archive_sha256 = $package.archive_sha256
        verified_image_sha256 = $package.verified_image_sha256
        binaries = $package.binaries
        signing = $package.signing
        signing_sha256 = $package.signing_sha256
        mount = $package.mount
        relocation = $package.relocation
        cli_symlink = $package.cli_symlink
        profile_roundtrip = $package.profile_roundtrip
        runtime = $checks
    }
}
