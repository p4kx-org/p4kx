. (Join-Path $PSScriptRoot 'macos-package-evidence.ps1')

function Assert-P4kxMacosDmgSmoke {
    param($Package, $ArchiveHash, $SigningHash)

    if (![object]::Equals($Package.package, 'dmg') -or ![object]::Equals($Package.mount, 'read-only') -or
        ![object]::Equals($Package.relocation, 'success') -or ![object]::Equals($Package.cli_symlink, 'success')) {
        throw 'The macOS package smoke lacks DMG mount, relocation or symlink verification.'
    }
    if (![object]::Equals($Package.profile_roundtrip, 'success')) {
        throw 'The macOS package smoke lacks a successful isolated GUI profile round trip.'
    }
    if (!(Test-P4kxEvidenceSha256 $SigningHash) -or ![object]::Equals($Package.signing_sha256, $SigningHash)) {
        throw 'The macOS package smoke signing digest differs from the release build.'
    }
    Assert-P4kxMacVerifiedImage $Package.verified_image_sha256 $ArchiveHash
    Assert-P4kxMacosPackageSigning $Package.signing $ArchiveHash
}

function Assert-P4kxMacosHostedPackageRuntime {
    param($Runtime, $Minimum, $Platform, [string]$ArchiveHash)

    Assert-P4kxMacosHostedRole $Runtime.build_host $Platform minimum
    Assert-P4kxMacosHostedRole $Runtime.runtime_host $Platform minimum
    Assert-P4kxMacosDmgSmoke $Minimum $ArchiveHash $Runtime.signing_sha256
    $current = $Minimum.current_hosted_smoke
    if (!(Test-P4kxEvidenceObject $current)) { throw 'The current macOS hosted package smoke is required.' }
    if (![object]::Equals($current.scope, $Runtime.scope) -or ![object]::Equals($current.version, $Runtime.version) -or
        ![object]::Equals($current.revision, $Runtime.revision) -or ![object]::Equals($current.workflow_run, $Runtime.workflow_run) -or
        $current.workflow_attempt -isnot [string] -or $current.workflow_attempt -cnotmatch '\A[1-9][0-9]*\z') {
        throw 'The current macOS package smoke belongs to a different release or workflow run.'
    }
    Assert-P4kxMacosHostedRole $current.runtime_host $Platform current
    Assert-P4kxExecutedPackageRuntime $current $Runtime $Platform $ArchiveHash (Get-P4kxPackagedApplicationChecks)
    Assert-P4kxMacosDmgSmoke $current $ArchiveHash $Runtime.signing_sha256
    if ($current.signing.mode -cne $Minimum.signing.mode -or $current.signing.reason -cne $Minimum.signing.reason) {
        throw 'The two hosted macOS runs identify different signing receipts.'
    }
    if ($null -ne $current.runtime.metal_adapter) {
        throw 'The current macOS package smoke must keep the producer Metal test with the build evidence.'
    }
}
