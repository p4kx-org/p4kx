param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-portable-proof.ps1')

function Assert-Rejected([scriptblock]$Operation, [string]$Reason) {
    try { & $Operation }
    catch {
        if (!$_.Exception.Message.Contains($Reason, [StringComparison]::OrdinalIgnoreCase)) { throw }
        return
    }
    throw "Invalid portable proof accepted, expected '$Reason'."
}

function Assert-AssemblyObjects([string]$Root, [string]$Target, [string]$Portable, [string]$Proof) {
    $stage = (New-Item -ItemType Directory -Path (Join-Path $Root 'assembly')).FullName
    $inputs = @{
        Target=$Target; Version='0.5.0'; AssetDirectory=$stage; OutputPath=(Join-Path $stage 'combined.json')
        PortableResult=(Join-Path $stage 'portable.json'); InstalledResult=(Join-Path $stage 'installed.json')
        InstallerResult=(Join-Path $stage 'installer.json'); BuildMetadata=(Join-Path $stage 'build.json')
        InstallerProofSha256=('d' * 64); PathProofSha256=('e' * 64); PathArtifactId='12'; ProductArtifactId='13'
    }
    $portableProof = Join-Path $stage 'portable-proof.json'
    Copy-Item -LiteralPath $Portable -Destination $inputs.PortableResult
    Copy-Item -LiteralPath $Proof -Destination $portableProof
    $installer = @{
        target=$Target; lifecycle='success'; rollback='success'; repair='success'; profile_preserved=$true
        scenario='Product'; path_contract=@{attempt='2';run='123'}
    }
    $installer | ConvertTo-Json | Set-Content -LiteralPath $inputs.InstallerResult
    '{"package":"msi"}' | Set-Content -LiteralPath $inputs.InstalledResult
    '{}' | Set-Content -LiteralPath $inputs.BuildMetadata
    $record = Join-Path $PSScriptRoot 'record-windows-release-runtime.ps1'
    foreach ($path in $inputs.InstallerResult,$inputs.BuildMetadata,$inputs.PortableResult,$inputs.InstalledResult,$portableProof) {
        $original = Get-Content -LiteralPath $path -Raw
        Set-Content -LiteralPath $path -Value "[$original]"
        Assert-Rejected { & $record @inputs } "Expected an evidence object in $path."
        Set-Content -LiteralPath $path -Value $original
    }
    foreach ($field in 'target','lifecycle','rollback','repair','scenario','path_contract','profile_preserved') {
        $changed = $installer.Clone()
        $changed[$field] = @($installer[$field])
        $changed | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $inputs.InstallerResult
        Assert-Rejected { & $record @inputs } 'Installer lifecycle verification did not succeed'
    }
    $installer.profile_preserved = 'false'
    $installer | ConvertTo-Json | Set-Content -LiteralPath $inputs.InstallerResult
    Assert-Rejected { & $record @inputs } 'Installer lifecycle verification did not succeed'
    if (Test-Path -LiteralPath $inputs.OutputPath) { throw 'Malformed Windows evidence produced a runtime record.' }
}

$platform = Get-P4kxCurrentPlatform
if ($platform.os -cne 'windows') { throw 'Run the portable proof fixture on native Windows.' }
$null = New-Item -ItemType Directory -Path $Directory -ErrorAction Stop
$environment = @{
    GITHUB_REPOSITORY='p4kx-org/p4kx'; GITHUB_SHA=('a' * 40); GITHUB_RUN_ID='123'; GITHUB_RUN_ATTEMPT='2'
    ImageOS='fixture'; ImageVersion='2026-11-01T00:00:00.0000000+00:00'
}
$saved = @{}
foreach ($name in $environment.Keys) { $saved[$name] = [Environment]::GetEnvironmentVariable($name) }
try {
    foreach ($name in $environment.Keys) { [Environment]::SetEnvironmentVariable($name, $environment[$name]) }
    $digests = [ordered]@{'x86_64-pc-windows-msvc'=('1' * 64); 'aarch64-pc-windows-msvc'=('2' * 64)}
    $params = @{Directory=(Join-Path $Directory 'proof'); Target=$platform.target; Version='0.5.0'; Digests=$digests}
    $runtime = @{}
    foreach ($check in Get-P4kxPackagedApplicationChecks) { $runtime[$check]='success' }
    $binaries = foreach ($name in 'p4kx','p4kx-gui','p4kx-mcp') {
        @{name=$name; machine=$platform.pe_machine; sha256=('c' * 64)}
    }
    $result = Join-Path $Directory 'source.json'
    $smoke = @{target=$platform.target; package='portable-zip'; binaries=$binaries; runtime=$runtime}
    $smoke | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $result
    $folder = [ordered]@{
        target=$platform.target; revision=$env:GITHUB_SHA; run=$env:GITHUB_RUN_ID; attempt=$env:GITHUB_RUN_ATTEMPT
        manifests=$digests
        stages=@('installed-permissions','repaired-permissions','rollback-permissions','upgraded-permissions',
            'empty-folder-removed','occupied-installed','foreign-content-preserved')
    }
    New-P4kxWindowsPortableProof @params -ExistingFolder $folder -Result $result
    $path = Confirm-P4kxWindowsPortableProof @params
    if ($path -isnot [string] -or -not [IO.Path]::IsPathFullyQualified($path) -or
        (Get-FileHash -LiteralPath $result).Hash -cne (Get-FileHash -LiteralPath $path).Hash) {
        throw 'The portable proof must return exactly the absolute path of the unchanged smoke result.'
    }
    $env:GITHUB_RUN_ATTEMPT='10'
    $env:ImageVersion='2.0'
    $null = Confirm-P4kxWindowsPortableProof @params
    $file = Join-Path $params.Directory 'portable-proof.json'
    $original = Get-Content -LiteralPath $file -Raw
    Assert-AssemblyObjects $Directory $platform.target $path $file
    $embedded = Read-P4kxWindowsPortableEnvelope $file
    if (![object]::Equals($embedded.image_version, $environment.ImageVersion)) {
        throw 'The portable host image version must retain its exact timestamp spelling.'
    }
    if ((Get-P4kxPortableJsonDigest ($embedded | ConvertTo-Json -Depth 6 -Compress)) -cne (Get-FileHash -LiteralPath $file).Hash.ToLowerInvariant()) {
        throw 'The embedded receipt cannot reproduce the admitted portable file digest.'
    }
    Set-Content -LiteralPath $file -Value "[$original]"
    Assert-Rejected { Confirm-P4kxWindowsPortableProof @params } 'Expected an evidence object'
    foreach ($mutation in @(
        {param($p) $p.schema = 1},
        {param($p) $p.Remove('existing_folder')},
        {param($p) $p.existing_folder.private_path = 'forbidden'},
        {param($p) $p.existing_folder.target = 'other'},
        {param($p) $p.existing_folder.revision = 'b'*40},
        {param($p) $p.existing_folder.run = '124'},
        {param($p) $p.existing_folder.attempt = '10'},
        {param($p) $p.existing_folder.manifests.Remove($platform.target)},
        {param($p) $p.existing_folder.manifests[$platform.target] = 'f'*64},
        {param($p) $p.existing_folder.Remove('stages')},
        {param($p) $p.existing_folder.stages = $p.existing_folder.stages[0..5]},
        {param($p) $p.existing_folder.stages[2] = 'skipped'},
        {param($p) $p.existing_folder.stages[2] = @('rollback-permissions')},
        {param($p) [array]::Reverse($p.existing_folder.stages)}
    )) {
        $changed = $original | ConvertFrom-Json -AsHashtable -DateKind String
        & $mutation $changed
        $changed | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $file
        try { $null = Confirm-P4kxWindowsPortableProof @params }
        catch { continue }
        throw "Invalid existing-folder receipt accepted ($mutation)."
    }
    $changes = @{
        revision=('b' * 40); run='124'; version='0.5.1'; arch='other'; target='other'; os='linux'
        image_version=''; os_version=''; outcome=$true; attempt='11'
    }
    foreach ($field in $changes.Keys) {
        $proof = $original | ConvertFrom-Json -AsHashtable -DateKind String
        $proof[$field]=$changes[$field]
        $proof | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $file
        Assert-Rejected { Confirm-P4kxWindowsPortableProof @params } $field
    }
    $original | Set-Content -LiteralPath $file
    foreach ($name in @($digests.Keys)) {
        $digest=$digests[$name]
        $digests[$name]='f' * 64
        Assert-Rejected { Confirm-P4kxWindowsPortableProof @params } $name
        $digests[$name]=$digest
    }
    $proof = $original | ConvertFrom-Json -AsHashtable -DateKind String
    $proof.manifests.Remove($platform.target)
    $proof | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $file
    Assert-Rejected { Confirm-P4kxWindowsPortableProof @params } 'two Windows input manifests'
    $original | Set-Content -LiteralPath $file
    Add-Content -LiteralPath $path -Value ' '
    Assert-Rejected { Confirm-P4kxWindowsPortableProof @params } 'digest differs'
    $params.Directory=Join-Path $Directory 'stale'
    Assert-Rejected { New-P4kxWindowsPortableProof @params -ExistingFolder $folder -Result $result } 'attempt'
    if (Test-Path -LiteralPath (Join-Path $params.Directory 'portable-proof.json')) {
        throw 'A stale folder result left a success receipt.'
    }
    $env:GITHUB_RUN_ATTEMPT=$folder.attempt
    $params.Directory=Join-Path $Directory 'wrapped-smoke'
    ConvertTo-Json -InputObject @($smoke) -Depth 6 | Set-Content -LiteralPath $result
    Assert-Rejected { New-P4kxWindowsPortableProof @params -ExistingFolder $folder -Result $result } 'Expected an evidence object'
    if (Test-Path -LiteralPath (Join-Path $params.Directory 'portable-proof.json')) {
        throw 'A wrapped smoke result left a success receipt.'
    }
    $params.Directory=Join-Path $Directory 'wrapped-checks'
    $wrapped = $smoke.Clone()
    $wrapped.runtime = @($smoke.runtime)
    $wrapped | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $result
    Assert-Rejected { New-P4kxWindowsPortableProof @params -ExistingFolder $folder -Result $result } 'runtime checks must be an object'
    if (Test-Path -LiteralPath (Join-Path $params.Directory 'portable-proof.json')) {
        throw 'Wrapped runtime checks left a success receipt.'
    }
    $smoke.runtime.gui_frames='failed'
    $smoke | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $result
    $params.Directory=Join-Path $Directory 'failed'
    Assert-Rejected { New-P4kxWindowsPortableProof @params -ExistingFolder $folder -Result $result } 'gui_frames'
    if (Test-Path -LiteralPath (Join-Path $params.Directory 'portable-proof.json')) {
        throw 'A failed smoke result left a success receipt.'
    }
    $smoke.runtime.gui_frames='success'
    $smoke.binaries[0].machine=0
    $smoke | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $result
    $params.Directory=Join-Path $Directory 'wrong-machine'
    Assert-Rejected { New-P4kxWindowsPortableProof @params -ExistingFolder $folder -Result $result } 'machine or digest'
    Write-Output 'Windows portable proof checks passed.'
} finally {
    foreach ($name in $saved.Keys) { [Environment]::SetEnvironmentVariable($name, $saved[$name]) }
}
