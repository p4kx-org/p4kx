param(
    [Parameter(Mandatory)][hashtable]$Assembly,
    [Parameter(Mandatory)][hashtable]$Desktop,
    [Parameter(Mandatory)][string]$FixtureDirectory
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'release-asset-inventory.ps1')

function Assert-Rejected([scriptblock]$Action, [string]$Message) {
    $failure = try { & $Action | Out-Null } catch { $_.Exception.Message }
    if (-not $failure -or -not $failure.Contains($Message, [StringComparison]::Ordinal)) {
        throw "Expected release rejection '$Message'; observed '$failure'."
    }
}

function Save-TestBundle([string]$Path, $Report) {
    ConvertTo-Json -InputObject @($Report) -Depth 40 | Set-Content -LiteralPath $Path -Encoding utf8NoBOM
}

function New-TestBundle($Entry, [string]$Directory) {
    $subjects = @(foreach ($name in $Entry.subjects) {
        @{ name = $name; digest = @{ sha256 = (Get-FileHash -LiteralPath (Join-Path $Directory $name)).Hash.ToLowerInvariant() } }
    })
    $predicate = if ($Entry.sbom) { Get-Content -LiteralPath (Join-Path $Directory $Entry.sbom) -Raw | ConvertFrom-Json }
    else { @{ buildType = 'synthetic fixture' } }
    $repo = "https://github.com/$env:GITHUB_REPOSITORY"
    return @{
        verificationResult = @{
            signature = @{ certificate = @{
                buildTrigger = 'push'
                runInvocationURI = "$repo/actions/runs/$env:GITHUB_RUN_ID/attempts/2"
                sourceRepositoryIdentifier = $env:GITHUB_REPOSITORY_ID
                sourceRepositoryURI = $repo
                sourceRepositoryRef = $env:GITHUB_REF
                sourceRepositoryDigest = $env:GITHUB_SHA
                subjectAlternativeName = "$repo/$($Entry.workflow)@$env:GITHUB_REF"
            } }
            statement = @{ subject = $subjects; predicateType = $Entry.predicate; predicate = $predicate }
        }
    }
}

function Assert-FileRejection([string]$Path, [string]$Message) {
    $away = Join-Path $FixtureDirectory 'held-asset'
    Move-Item -LiteralPath $Path -Destination $away
    try { Assert-Rejected { & $assembler @Assembly @Desktop } $Message }
    finally { Move-Item -LiteralPath $away -Destination $Path }
}

function Assert-BundleRejection([string]$Name, [scriptblock]$Mutation, [string]$Message) {
    $path = Join-Path $Assembly.AssetDirectory $Name
    $original = [IO.File]::ReadAllBytes($path)
    $report = @(Get-Content -LiteralPath $path -Raw | ConvertFrom-Json)[0]
    & $Mutation $report.verificationResult
    Save-TestBundle $path $report
    try { Assert-Rejected { & $assembler @Assembly @Desktop } $Message }
    finally { [IO.File]::WriteAllBytes($path, $original) }
}

$variables = @{
    GITHUB_REPOSITORY = $Assembly.Repository
    GITHUB_REPOSITORY_ID = '123'
    GITHUB_SHA = $Assembly.Revision
    GITHUB_RUN_ID = $Desktop.ReleaseRunId
    GITHUB_RUN_ATTEMPT = '3'
    GITHUB_REF = "refs/tags/v$($Assembly.Version)"
    GITHUB_EVENT_NAME = 'push'
    RUNNER_TEMP = $FixtureDirectory
}
$before = @{}
foreach ($name in $variables.Keys) {
    $before[$name] = [Environment]::GetEnvironmentVariable($name)
    [Environment]::SetEnvironmentVariable($name, $variables[$name])
}
$assembler = Join-Path $PSScriptRoot 'assemble-release.ps1'
$assets = $Assembly.AssetDirectory
try {
    function gh {
        $global:LASTEXITCODE = 0
        if ($args[0] -ceq 'attestation' -and $args[1] -ceq 'trusted-root') {
            '{}'
            return
        }
        if ($args[0] -cne 'attestation' -or $args[1] -cne 'verify') {
            throw 'The synthetic test must only observe the real attestation verification request.'
        }
        $bundle = $args[[Array]::IndexOf($args, '--bundle') + 1]
        $path = $args[[Array]::IndexOf($args, '--custom-trusted-root') + 1]
        $predicate = $args[[Array]::IndexOf($args, '--predicate-type') + 1]
        $signer = $args[[Array]::IndexOf($args, '--signer-workflow') + 1]
        $entry = @($plan | Where-Object name -CEQ ([IO.Path]::GetFileName($bundle)))
        if ($entry.Count -ne 1 -or $predicate -cne $entry[0].predicate -or
            $signer -cne "$env:GITHUB_REPOSITORY/$($entry[0].workflow)" -or
            [IO.Path]::GetFileName($args[2]) -cne $entry[0].subjects[0] -or
            -not (Test-Path -LiteralPath $path -PathType Leaf) -or '--deny-self-hosted-runners' -cnotin $args -or
            $args[[Array]::IndexOf($args, '--source-digest') + 1] -cne $env:GITHUB_SHA -or
            $args[[Array]::IndexOf($args, '--source-ref') + 1] -cne $env:GITHUB_REF) {
            throw 'The release did not request the required attestation verification policy.'
        }
        Get-Content -LiteralPath $bundle -Raw
    }

    $addon = Join-Path $assets "p4kx_importer-$($Assembly.Version).zip"
    $originalAddon = [IO.File]::ReadAllBytes($addon)
    try {
        Set-Content -LiteralPath $addon -Value 'different extension'
        Assert-Rejected { & $assembler @Assembly } 'minimum macOS smoke lacks matching native Blender'
    } finally { [IO.File]::WriteAllBytes($addon, $originalAddon) }

    $macPath = Join-Path $assets "P4KX-$($Assembly.Version)-aarch64-apple-darwin-runtime.json"
    $originalMac = [IO.File]::ReadAllBytes($macPath)
    try {
        foreach ($case in 'missing minimum', 'missing current', 'different artifact') {
            $runtime = ConvertFrom-Json -InputObject ([Text.Encoding]::UTF8.GetString($originalMac)) -AsHashtable -DateKind String
            $current = $runtime.package_smokes[0].current_hosted_smoke
            $role = 'current'
            switch ($case) {
                'missing minimum' { $runtime.Remove('blender'); $role = 'minimum' }
                'missing current' { $current.Remove('blender') }
                'different artifact' { $current.blender.extension_artifact_id = '53' }
            }
            $runtime | ConvertTo-Json -Depth 24 | Set-Content -LiteralPath $macPath -Encoding utf8NoBOM
            Assert-Rejected { & $assembler @Assembly } "$role macOS smoke lacks matching native Blender"
        }
    } finally { [IO.File]::WriteAllBytes($macPath, $originalMac) }

    $held = Join-Path $FixtureDirectory 'held-addon'
    Move-Item -LiteralPath $addon -Destination $held
    try {
        Assert-Rejected { & $assembler @Assembly } "Missing release assets: $([IO.Path]::GetFileName($addon))."
        [IO.File]::WriteAllBytes($addon, [byte[]]::new(0))
        Assert-Rejected { & $assembler @Assembly } "Empty release asset '$([IO.Path]::GetFileName($addon))'."
    } finally { Move-Item -LiteralPath $held -Destination $addon -Force }
    foreach ($name in 'release-metadata.json', '.hidden', 'unplanned.sigstore.json') {
        $extra = Join-Path $assets $name
        Set-Content -LiteralPath $extra -Value 'unplanned'
        try {
            if ($IsWindows -and $name -ceq '.hidden') { [IO.File]::SetAttributes($extra, [IO.FileAttributes]::Hidden) }
            Assert-Rejected { & $assembler @Assembly } "Unexpected release asset '$name'."
        } finally { Remove-Item -LiteralPath $extra -Force }
    }
    foreach ($key in 'OutputNotesPath', 'OutputReleaseBodyPath') {
        $invalid = $Assembly.Clone()
        $invalid[$key] = Join-Path $assets 'notes.md'
        Assert-Rejected { & $assembler @invalid } 'Release notes must be written outside the asset directory.'
    }
    $nested = New-Item -ItemType Directory -Path (Join-Path $assets 'nested')
    try { Assert-Rejected { & $assembler @Assembly } "Release asset 'nested' is not a regular file." }
    finally { Remove-Item -LiteralPath $nested.FullName }
    if ((Test-Path -LiteralPath (Join-Path $assets 'SHA256SUMS.txt')) -or (Test-Path -LiteralPath (Join-Path $assets 'SHA3-512SUMS.txt'))) {
        throw 'An invalid rehearsal emitted checksums.'
    }
    & $assembler @Assembly | Out-Null
    foreach ($checksum in 'SHA256SUMS.txt', 'SHA3-512SUMS.txt') {
        $lines = @(Get-Content -LiteralPath (Join-Path $assets $checksum))
        if ($lines.Count -ne 48 -or ($lines -cmatch '  SHA(?:256|3-512)SUMS[.]txt$')) {
            throw 'Rehearsal checksums must cover exactly the 48 planned subjects.'
        }
    }
    $tag = @{ TagAttestations=$true; ReleaseRunId=$Desktop.ReleaseRunId }
    Assert-Rejected { & $assembler @Assembly @tag } 'Missing release assets:'
    $plan = @(Get-P4kxTaggedReleaseBundlePlan $Assembly.Version)
    if ($plan.Count -ne 21) { throw 'The five-target release requires 21 bundles.' }
    foreach ($entry in $plan) {
        Save-TestBundle (Join-Path $assets $entry.name) (New-TestBundle $entry $assets)
    }
    & $assembler @Assembly @tag

    . (Join-Path $PSScriptRoot 'release-device-evidence-github.ps1')
    $certificate = (New-TestBundle $plan[0] $assets).verificationResult.signature.certificate
    $workflow = $plan[0].workflow
    $uri = $certificate.subjectAlternativeName
    $commitUri = "https://github.com/$env:GITHUB_REPOSITORY/$workflow@$env:GITHUB_SHA"
    foreach ($valid in $commitUri, @{ type = 'URI'; value = $uri }, @{ type = 'URI'; value = $commitUri }) {
        $certificate.subjectAlternativeName = $valid
        if (-not (Test-P4kxIntakeSigner $certificate $Desktop.ReleaseRunId 'push' $workflow)) {
            throw 'Rejected a signer bound to the exact workflow and ref or commit.'
        }
    }
    foreach ($invalid in @(
        $null
        "$uri-extra"
        $uri.Replace($env:GITHUB_REF, 'refs/heads/main')
        $uri.Replace('/workflows/', '/Workflows/')
        $uri.Insert(5, "`u{00ad}")
        ,@($uri)
        ,@(@{ type = 'URI'; value = $uri })
        @{ type = 'DNS'; value = $uri }
        @{ type = "U`u{00ad}RI"; value = $uri }
        @{ type = 'URI'; value = @($uri) }
    )) {
        $certificate.subjectAlternativeName = $invalid
        if (Test-P4kxIntakeSigner $certificate $Desktop.ReleaseRunId 'push' $workflow) {
            throw 'Accepted an invalid workflow signer identity.'
        }
    }

    & (Join-Path $PSScriptRoot 'test-release-inputs.ps1') -Directory $FixtureDirectory -Version $Assembly.Version -Assets $assets

    $receipt = $Desktop.WindowsDesktopEvidencePath
    $originalReceipt = [IO.File]::ReadAllBytes($receipt)
    $replay = @(Get-Content -LiteralPath $receipt -Raw | ConvertFrom-Json)
    $replay[0].workflow_attempt = '2'
    try {
        Save-TestBundle $receipt $replay
        Assert-Rejected { & $assembler @Assembly @Desktop } 'Windows AMD64 desktop receipt workflow_attempt differs'
    } finally {
        [IO.File]::WriteAllBytes($receipt, $originalReceipt)
    }

    $checksums = @('SHA256SUMS.txt', 'SHA3-512SUMS.txt')
    $initial = @{}
    foreach ($checksum in $checksums) {
        $path = Join-Path $assets $checksum
        $lines = @(Get-Content -LiteralPath $path)
        if ($lines.Count -ne 69 -or ($lines -cmatch '  SHA(?:256|3-512)SUMS[.]txt$')) {
            throw 'All 69 admitted assets must appear once in each checksum file.'
        }
        $initial[$checksum] = Get-Content -LiteralPath $path -Raw
    }
    & $assembler @Assembly @Desktop | Out-Null
    foreach ($checksum in $checksums) {
        if ((Get-Content -LiteralPath (Join-Path $assets $checksum) -Raw) -cne $initial[$checksum]) {
            throw 'Supplying a desktop receipt on retry changed the release checksums.'
        }
    }

    $publish = @{Directory=$assets; Plan=$plan; TagAttestations=$true; IncludeChecksums=$true}
    if (@(Get-P4kxReleaseFiles @publish).Count -ne 71) { throw 'Publication must include both checksum files.' }
    foreach ($checksum in $checksums) {
        $path = Join-Path $assets $checksum
        $saved = [IO.File]::ReadAllBytes($path)
        try {
            Remove-Item -LiteralPath $path
            Assert-Rejected { Get-P4kxReleaseFiles @publish | Out-Null } "Missing release assets: $checksum."
        } finally { [IO.File]::WriteAllBytes($path, $saved) }
    }
    Assert-FileRejection $addon 'Missing release assets:'
    Assert-FileRejection (Join-Path $assets $plan[0].name) 'Missing release assets:'
    $extra = Join-Path $assets 'foreign-target-runtime.json'
    Set-Content -LiteralPath $extra -Value 'synthetic unexpected asset'
    try { Assert-Rejected { & $assembler @Assembly @Desktop } "Unexpected release asset 'foreign-target-runtime.json'." }
    finally { Remove-Item -LiteralPath $extra }

    Assert-BundleRejection $plan[0].name {
        param($result) $result.statement.subject[1].digest.sha256 = 'a' * 64
    } 'unexpected subject name or SHA-256'
    Assert-BundleRejection $plan[0].name {
        param($result) $result.statement.subject[1].name = $result.statement.subject[0].name
    } 'unexpected subject name or SHA-256'
    Assert-BundleRejection $plan[1].name {
        param($result) $result.statement.predicate.metadata.component.name = 'other'
    } 'describes a different CycloneDX SBOM'
    Assert-BundleRejection $plan[0].name {
        param($result) $result.signature.certificate.subjectAlternativeName = $uri.Replace($workflow, 'another.yml')
    } 'wrong workflow run identity'
    Assert-BundleRejection $plan[-1].name {
        param($result) $result.signature.certificate.runInvocationURI = "https://github.com/$env:GITHUB_REPOSITORY/actions/runs/9000"
    } 'wrong workflow run identity'
} finally {
    foreach ($name in $before.Keys) { [Environment]::SetEnvironmentVariable($name, $before[$name]) }
}

'PASS: exact tagged asset and signed statement admission, complete checksums and deterministic retry.'
