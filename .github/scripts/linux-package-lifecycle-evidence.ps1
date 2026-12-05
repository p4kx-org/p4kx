$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'linux-debian.ps1')
. (Join-Path $PSScriptRoot 'evidence-scalars.ps1')

function Get-P4kxLinuxLifecycleFixtureVersion {
    return '0.0.0'
}

function Assert-P4kxLinuxLifecycleEvidence {
    param($Rows, $Packages, $Platform, [string]$Version, [string]$Revision)
    if (!(Test-P4kxEvidenceNames $Rows package @('deb', 'flatpak'))) {
        throw 'Linux lifecycle evidence must cover both installed formats exactly once.'
    }
    $fixtureVersion = Get-P4kxLinuxLifecycleFixtureVersion
    foreach ($proof in $Rows) {
        $package = @($Packages | Where-Object package -CEQ $proof.package)
        if ($package.Count -ne 1) { throw 'Linux lifecycle package is missing or duplicated.' }
        if (!(Test-P4kxEvidenceInteger $proof.schema) -or $proof.schema -ne 1 -or
            ![object]::Equals($proof.target, $Platform.target) -or ![object]::Equals($proof.revision, $Revision) -or
            ![object]::Equals($proof.fixture_kind, 'same-source-lower-package-version') -or
            !(Test-P4kxEvidenceObject $proof.baseline) -or !(Test-P4kxEvidenceObject $proof.candidate) -or
            ![object]::Equals($proof.baseline.version, $fixtureVersion) -or ![object]::Equals($proof.candidate.version, $Version) -or
            !(Test-P4kxEvidenceSha256 $proof.baseline.archive_sha256) -or
            [object]::Equals($proof.baseline.archive_sha256, $proof.candidate.archive_sha256) -or
            ![object]::Equals($proof.candidate.archive_sha256, $package[0].archive_sha256) -or
            ![object]::Equals($proof.candidate_launch, 'success') -or ![object]::Equals($proof.uninstalled, 'success') -or
            ![object]::Equals($proof.profile_preserved, 'success')) {
            throw 'Linux lifecycle evidence differs from the executed native release package.'
        }
        if ($proof.package -ceq 'deb') {
            if (![object]::Equals($proof.baseline.identity, "p4kx:$($Platform.deb_arch)") -or
                ![object]::Equals($proof.candidate.identity, $proof.baseline.identity) -or
                ![object]::Equals($proof.baseline.installed, (Get-P4kxDebianVersion $fixtureVersion)) -or
                ![object]::Equals($proof.candidate.installed, (Get-P4kxDebianVersion $Version))) {
                throw 'Debian lifecycle package identity or installed version differs.'
            }
        } else {
            $flatpak = $package[0].producer.flatpak
            if (![object]::Equals($proof.baseline.identity, $flatpak.app_ref) -or
                ![object]::Equals($proof.candidate.identity, $flatpak.app_ref) -or
                !(Test-P4kxEvidenceSha256 $proof.baseline.installed) -or
                [object]::Equals($proof.baseline.installed, $proof.candidate.installed) -or
                ![object]::Equals($proof.candidate.installed, $flatpak.app_commit)) {
                throw 'Flatpak lifecycle ref or deployed commit differs.'
            }
        }
    }
}
