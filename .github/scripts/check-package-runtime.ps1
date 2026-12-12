param(
    [Parameter(Mandatory)][string]$Target,
    [Parameter(Mandatory)][string]$BinaryDirectory,
    [Parameter(Mandatory)][string]$FixtureDirectory,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [Parameter(Mandatory)][string]$Package,
    [hashtable]$Launchers,
    [string]$ExpectedVersion,
    [string]$MacBundle,
    [object[]]$ExpectedBinaries,
    [hashtable]$MsiPhaseContext,
    [ValidateSet('historical-upgrade','installed','repaired','rollback-restored','upgraded','native-replacement', IgnoreCase=$false)]
    [string]$MsiPhaseScope
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'package-command-observation.ps1')

function Get-P4kxPackageRuntimeScope {
    if (($null -ne $MsiPhaseContext) -ne [bool]$MsiPhaseScope) {
        throw 'MSI runtime phase scope requires its matching diagnostic context.'
    }
    if ($null -eq $MsiPhaseContext) { return 'cli-mcp-gui' }

    $owners = $MsiPhaseContext.active
    $leaf = [IO.Path]::GetFileName([IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($OutputDirectory)))
    if ($Package -cne 'msi' -or $Target -cnotin 'x86_64-pc-windows-msvc','aarch64-pc-windows-msvc' -or
        $MsiPhaseContext.target -cne $Target -or $null -ne $Launchers -or $leaf -cne $MsiPhaseScope -or
        $owners.Count -lt 2 -or $owners[0].phase -cne 'worker' -or $owners[-1].phase -cne "runtime/$MsiPhaseScope" -or
        ($MsiPhaseScope -ceq 'historical-upgrade' -and $Target -cne 'x86_64-pc-windows-msvc') -or
        ($MsiPhaseScope -ceq 'native-replacement' -and $Target -cne 'aarch64-pc-windows-msvc')) {
        throw 'MSI runtime check requires its matching Windows package, journal owner and output directory.'
    }
    $scope = Get-P4kxMsiRuntimeScope $MsiPhaseScope
    if ($scope -cnotin 'cli-mcp-gui','cli-mcp') { throw 'This MSI transition has no runtime check.' }
    return $scope
}

$runtimeScope = Get-P4kxPackageRuntimeScope
$runtimePhase = @{token=$null}
$detailPhase = if ($null -ne $MsiPhaseContext) { @{token=$null} }
function Move-P4kxPackageRuntimePhase([string]$Name, [hashtable]$State=$runtimePhase, [Exception]$Failure) {
    if ($null -eq $MsiPhaseContext -or $null -eq $State) { return }
    $token = $State.token
    $State.token = $null
    Stop-P4kxMsiPhase $MsiPhaseContext $token -Failure $Failure -RequiredCleanup:($null -ne $Failure)
    if ($Name) {
        $State.token = Start-P4kxMsiPhase $MsiPhaseContext "runtime/$MsiPhaseScope/$Name"
    }
}

function Write-P4kxPackageProcessLaunch([hashtable]$State) {
    $launched = Start-P4kxMsiPhase $MsiPhaseContext "$($State.token.phase)/launched"
    Stop-P4kxMsiPhase $MsiPhaseContext $launched
}

function Write-P4kxPackageGuiLaunch([int]$ProcessId) {
    Write-P4kxPackageProcessLaunch $runtimePhase
    Write-Host "P4KX native package GUI started pid=$ProcessId"
}

function Move-P4kxPackageGuiWait([string]$Name, [Diagnostics.Process]$Child, [Exception]$Failure) {
    $phase = if ($Name) { "gui/$Name" }
    Move-P4kxPackageRuntimePhase $phase $detailPhase -Failure $Failure
}

function Complete-P4kxPackageRuntime([string]$Directory) {
    $gui = 'not-run'
    if ($runtimeScope -ceq 'cli-mcp-gui') {
        Move-P4kxPackageRuntimePhase 'gui'
        $window = $commands['p4kx-gui']
        $recordGuiLaunch = if ($null -ne $MsiPhaseContext) { ${function:Write-P4kxPackageGuiLaunch} }
        $recordGuiWait = if ($null -ne $MsiPhaseContext) { ${function:Move-P4kxPackageGuiWait} }
        $guiDirectory = $directory
        if ($row.os -ceq 'macos') {
            $guiDirectory = Join-Path $directory 'gui-profile'
            $profileCheck = Join-Path $PSScriptRoot 'macos_profile.py'
            & python3 -I -B $profileCheck prepare $guiDirectory
            if ($LASTEXITCODE) { throw 'Could not prepare a fresh macOS GUI profile.' }
        }
        Invoke-P4kxPackageGuiSmoke $window.executable $window.prefix $guiDirectory $row.os -OnLaunched $recordGuiLaunch -OnWaitPhase $recordGuiWait
        $gui = 'success'
    } elseif ($runtimeScope -cne 'cli-mcp') { throw 'Unknown package runtime scope.' }
    Move-P4kxPackageRuntimePhase 'receipt'
    $receipt = [ordered]@{
        target=$Target; package=$Package; binaries=$binaries
        runtime=@{cli_list='success'; cli_extract='success'; cli_convert='success'; mcp_tools='success'; mcp_read='success'; gui_frames=$gui}
    }
    if ($row.os -ceq 'macos') {
        & python3 -I -B $profileCheck verify $guiDirectory
        if ($LASTEXITCODE) { throw 'The relocated macOS GUI did not round-trip its isolated settings.' }
        $receipt.profile_roundtrip = 'success'
    }
    if ($null -ne $MsiPhaseContext) { $receipt.msi_phase = $MsiPhaseScope }
    $receipt | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $directory 'runtime.json') -Encoding utf8NoBOM
    Move-P4kxPackageRuntimePhase
}

$commandObserver = Get-P4kxPackageCommandObserver
$recordMcpPhase = if ($null -ne $MsiPhaseContext) {
    { param([string]$Name) Move-P4kxPackageRuntimePhase "mcp/$Name" $detailPhase }
}

try {
    Move-P4kxPackageRuntimePhase 'inventory'
    Move-P4kxPackageRuntimePhase 'inventory/setup' $detailPhase
    . (Join-Path $PSScriptRoot 'platform-contract.ps1')
    . (Join-Path $PSScriptRoot 'native-application-binaries.ps1')
    . (Join-Path $PSScriptRoot 'package-mcp-smoke.ps1')
    . (Join-Path $PSScriptRoot 'package-launchers.ps1')
    $row = Get-P4kxPlatform -Target $Target
    Assert-P4kxNativeHost -Platform $row
    if ($row.os -eq 'windows') {
        . (Join-Path $PSScriptRoot 'windows-runtime.ps1')
        Move-P4kxPackageRuntimePhase 'inventory/runtime-dlls' $detailPhase
        Assert-P4kxWindowsRuntimeInventory -Directory $BinaryDirectory -Platform $row
    }
    Move-P4kxPackageRuntimePhase 'inventory/distribution' $detailPhase
    if ($Package -cnotin $row.packages) { throw 'Package format does not belong to this target.' }
    $directory = [IO.Path]::GetFullPath($OutputDirectory)
    New-Item -ItemType Directory -Path $directory -Force | Out-Null
    $archive = (Resolve-Path (Join-Path $FixtureDirectory 'native-smoke.p4k')).Path
    $expected = Get-Content (Join-Path $FixtureDirectory 'hello.txt') -Raw -Encoding utf8
    $identityPath = if ($row.os -ceq 'macos') {
        if (-not $MacBundle -or -not $ExpectedBinaries) { throw 'macOS smoke requires a bundle and its signed producer binary evidence.' }
        . (Join-Path $PSScriptRoot 'macos-bundle.ps1')
        $bundlePaths = Get-P4kxMacBundlePaths -Bundle $MacBundle
        if ([IO.Path]::GetFullPath($bundlePaths.binaries) -cne [IO.Path]::GetFullPath($BinaryDirectory)) {
            throw 'Binary directory does not belong to the macOS bundle.'
        }
        $bundlePaths.identity
    } else {
        if ($MacBundle -or $ExpectedBinaries) { throw 'Mac bundle evidence is only used for macOS.' }
        Join-Path $BinaryDirectory 'p4kx-distribution.json'
    }
    $identity = Get-Content -LiteralPath $identityPath -Raw | ConvertFrom-Json
    if ($identity.target -cne $Target -or $identity.package -cne $Package) { throw 'Packaged distribution identity differs.' }
    Move-P4kxPackageRuntimePhase 'inventory/binaries' $detailPhase
    $binaries = @(Get-P4kxApplicationBinaryEvidence -Directory $BinaryDirectory -Platform $row)
    if ($row.os -ceq 'macos') {
        Assert-P4kxMatchingApplicationBinaries -Actual $binaries -Expected $ExpectedBinaries -Platform $row
    }
    $commands = Get-P4kxPackageLaunchers -BinaryDirectory $BinaryDirectory -Os $row.os -Overrides $Launchers
    Move-P4kxPackageRuntimePhase -State $detailPhase
    Move-P4kxPackageRuntimePhase 'cli'
    $cli = $commands['p4kx']
    Move-P4kxPackageRuntimePhase 'cli/version' $detailPhase
    $version = Invoke-P4kxPackageProcess $cli.executable (Get-P4kxPackageArguments $cli @('--version')) $directory (Join-Path $directory 'cli-version.log') @commandObserver
    if ($ExpectedVersion -and ($version -split '\r?\n')[0] -cne "p4kx $ExpectedVersion") { throw 'Packaged CLI version differs from the release.' }
    Move-P4kxPackageRuntimePhase 'cli/help' $detailPhase
    $null = Invoke-P4kxPackageProcess $cli.executable (Get-P4kxPackageArguments $cli @('--help')) $directory (Join-Path $directory 'cli-help.log') @commandObserver
    Move-P4kxPackageRuntimePhase 'cli/list' $detailPhase
    $list = Invoke-P4kxPackageProcess $cli.executable (Get-P4kxPackageArguments $cli @('list', $archive)) $directory (Join-Path $directory 'cli-list.log') @commandObserver
    if ($list -cnotmatch 'Data/hello\.txt' -or $list -cnotmatch 'Data/smoke\.xml') { throw 'CLI omitted synthetic Entries.' }
    Move-P4kxPackageRuntimePhase 'cli/extract' $detailPhase
    $extract = Join-Path $directory 'extract'
    $null = Invoke-P4kxPackageProcess $cli.executable (Get-P4kxPackageArguments $cli @('extract', $archive, '--filter', '*', '--out', $extract)) $directory (Join-Path $directory 'cli-extract.log') @commandObserver
    if ((Get-FileHash (Join-Path $extract 'Data/hello.txt')).Hash -cne
        (Get-FileHash (Join-Path $FixtureDirectory 'hello.txt')).Hash) { throw 'CLI extracted different bytes.' }
    Move-P4kxPackageRuntimePhase 'cli/convert' $detailPhase
    $convert = Join-Path $directory 'convert'
    $null = Invoke-P4kxPackageProcess $cli.executable (Get-P4kxPackageArguments $cli @('extract', $archive, '--filter', '*', '--out', $convert, '--convert')) $directory (Join-Path $directory 'cli-convert.log') @commandObserver
    Assert-P4kxPackageConvertedXml (Join-Path $convert 'Data/smoke.xml')
    Move-P4kxPackageRuntimePhase -State $detailPhase
    Move-P4kxPackageRuntimePhase 'mcp'
    Move-P4kxPackageRuntimePhase 'mcp/help' $detailPhase
    $mcp = $commands['p4kx-mcp']
    $null = Invoke-P4kxPackageProcess $mcp.executable (Get-P4kxPackageArguments $mcp @('--help')) $directory (Join-Path $directory 'mcp-help.log') @commandObserver
    Move-P4kxPackageRuntimePhase 'mcp/start' $detailPhase
    Invoke-P4kxPackageMcpSmoke $mcp.executable $archive $directory $expected $mcp.prefix -OnLaunched $commandObserver.OnLaunched -OnPhase $recordMcpPhase
    Move-P4kxPackageRuntimePhase -State $detailPhase
    Complete-P4kxPackageRuntime $directory
} catch {
    if ($null -ne $MsiPhaseContext) {
        $failure = $_.Exception
        if ($null -ne $detailPhase) {
            Stop-P4kxMsiPhase $MsiPhaseContext $detailPhase.token -Failure $failure -RequiredCleanup
        }
        Stop-P4kxMsiPhase $MsiPhaseContext $runtimePhase.token -Failure $failure
    }
    throw
}
