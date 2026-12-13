. (Join-Path $PSScriptRoot 'evidence-scalars.ps1')

function Assert-P4kxMacosHostEvidence {
    param([Parameter(Mandatory)]$HostEvidence, [Parameter(Mandatory)]$Platform)
    if (!(Test-P4kxEvidenceObject $HostEvidence) -or $Platform.os -cne 'macos' -or
        ![object]::Equals($HostEvidence.architecture, 'arm64') -or
        $HostEvidence.os_version -isnot [string] -or $HostEvidence.os_version -cnotmatch '\A[0-9]+\.[0-9]+(?:\.[0-9]+)?\z' -or
        $HostEvidence.os_build -isnot [string] -or $HostEvidence.os_build -cnotmatch '\A[0-9]+[A-Z][0-9]+[A-Za-z]*\z' -or
        [version]$HostEvidence.os_version -lt [version]$Platform.deployment_target) {
        throw 'Missing or incompatible native macOS host evidence.'
    }
}

function Get-P4kxMacosReleaseRunnerVersion {
    return '27.0.1'
}

function Assert-P4kxMacosHostedRole {
    param($HostEvidence, $Platform, [ValidateSet('minimum', 'current')][string]$Role, [switch]$RequireReleaseRunnerVersion)

    Assert-P4kxMacosHostEvidence -HostEvidence $HostEvidence -Platform $Platform
    $releaseRunnerVersion = Get-P4kxMacosReleaseRunnerVersion
    $expectedMajor = if ($Role -ceq 'minimum') { ([version]$Platform.deployment_target).Major } else { ([version]$releaseRunnerVersion).Major }
    if (([version]$HostEvidence.os_version).Major -ne $expectedMajor) {
        throw "The $Role macOS package smoke requires macOS $expectedMajor."
    }
    if ($RequireReleaseRunnerVersion -and $HostEvidence.os_version -cne $releaseRunnerVersion) {
        throw "Tagged release requires the pinned macOS $releaseRunnerVersion package smoke. The runner reported $($HostEvidence.os_version)."
    }
}

function Get-P4kxMacosHostEvidence {
    param([Parameter(Mandatory)]$Platform)
    Assert-P4kxNativeHost -Platform $Platform
    $product = @(& /usr/bin/sw_vers -productVersion)
    if ($LASTEXITCODE -ne 0 -or $product.Count -ne 1) { throw 'macOS product version query failed.' }
    $build = @(& /usr/bin/sw_vers -buildVersion)
    if ($LASTEXITCODE -ne 0 -or $build.Count -ne 1) { throw 'macOS build version query failed.' }
    $evidence = [ordered]@{
        os_version = $product[0]
        os_build = $build[0]
        architecture = [System.Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString().ToLowerInvariant()
    }
    Assert-P4kxMacosHostEvidence -HostEvidence $evidence -Platform $Platform
    return $evidence
}
