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
    [ValidateSet('historical-upgrade','installed','repaired','rollback-restored','upgraded','native-replacement')]
    [string]$MsiPhaseScope
)

$ErrorActionPreference = 'Stop'

if (($null -ne $MsiPhaseContext) -ne [bool]$MsiPhaseScope) {
    throw 'MSI runtime phase scope requires its matching diagnostic context.'
}
$runtimePhase = @{token=$null}
$inventoryPhase = if ($MsiPhaseScope -ceq 'installed') { @{token=$null} }
function Move-P4kxPackageRuntimePhase([string]$Name, [hashtable]$State=$runtimePhase) {
    if ($null -eq $MsiPhaseContext -or $null -eq $State) { return }
    $token = $State.token
    $State.token = $null
    Stop-P4kxMsiPhase $MsiPhaseContext $token
    if ($Name) {
        $State.token = Start-P4kxMsiPhase $MsiPhaseContext "runtime/$MsiPhaseScope/$Name"
    }
}

function Write-P4kxPackageGuiLaunch([int]$ProcessId) {
    $launched = Start-P4kxMsiPhase $MsiPhaseContext "runtime/$MsiPhaseScope/gui/launched"
    Stop-P4kxMsiPhase $MsiPhaseContext $launched
    Write-Host "P4KX native package GUI started pid=$ProcessId"
}

try {
    Move-P4kxPackageRuntimePhase 'inventory'
    Move-P4kxPackageRuntimePhase 'inventory/setup' $inventoryPhase
    . (Join-Path $PSScriptRoot 'platform-contract.ps1')
    . (Join-Path $PSScriptRoot 'native-application-binaries.ps1')
    . (Join-Path $PSScriptRoot 'package-mcp-smoke.ps1')
    . (Join-Path $PSScriptRoot 'package-launchers.ps1')
    $row = Get-P4kxPlatform -Target $Target
    Assert-P4kxNativeHost -Platform $row
    if ($row.os -eq 'windows') {
        . (Join-Path $PSScriptRoot 'windows-runtime.ps1')
        Move-P4kxPackageRuntimePhase 'inventory/runtime-dlls' $inventoryPhase
        Assert-P4kxWindowsRuntimeInventory -Directory $BinaryDirectory -Platform $row
    }
    Move-P4kxPackageRuntimePhase 'inventory/distribution' $inventoryPhase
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
    Move-P4kxPackageRuntimePhase 'inventory/binaries' $inventoryPhase
    $binaries = @(Get-P4kxApplicationBinaryEvidence -Directory $BinaryDirectory -Platform $row)
    if ($row.os -ceq 'macos') {
        Assert-P4kxMatchingApplicationBinaries -Actual $binaries -Expected $ExpectedBinaries -Platform $row
    }
    $commands = Get-P4kxPackageLaunchers -BinaryDirectory $BinaryDirectory -Os $row.os -Overrides $Launchers
    Move-P4kxPackageRuntimePhase -State $inventoryPhase
    Move-P4kxPackageRuntimePhase 'cli'
    $cli = $commands['p4kx']
    $version = Invoke-P4kxPackageProcess $cli.executable (Get-P4kxPackageArguments $cli @('--version')) $directory (Join-Path $directory 'cli-version.log')
    if ($ExpectedVersion -and ($version -split '\r?\n')[0] -cne "p4kx $ExpectedVersion") { throw 'Packaged CLI version differs from the release.' }
    $null = Invoke-P4kxPackageProcess $cli.executable (Get-P4kxPackageArguments $cli @('--help')) $directory (Join-Path $directory 'cli-help.log')
    $list = Invoke-P4kxPackageProcess $cli.executable (Get-P4kxPackageArguments $cli @('list', $archive)) $directory (Join-Path $directory 'cli-list.log')
    if ($list -cnotmatch 'Data/hello\.txt' -or $list -cnotmatch 'Data/smoke\.xml') { throw 'CLI omitted synthetic Entries.' }
    $extract = Join-Path $directory 'extract'
    $null = Invoke-P4kxPackageProcess $cli.executable (Get-P4kxPackageArguments $cli @('extract', $archive, '--filter', '*', '--out', $extract)) $directory (Join-Path $directory 'cli-extract.log')
    if ((Get-FileHash (Join-Path $extract 'Data/hello.txt')).Hash -cne
        (Get-FileHash (Join-Path $FixtureDirectory 'hello.txt')).Hash) { throw 'CLI extracted different bytes.' }
    $convert = Join-Path $directory 'convert'
    $null = Invoke-P4kxPackageProcess $cli.executable (Get-P4kxPackageArguments $cli @('extract', $archive, '--filter', '*', '--out', $convert, '--convert')) $directory (Join-Path $directory 'cli-convert.log')
    $xml = [xml](Get-Content (Join-Path $convert 'Data/smoke.xml') -Raw)
    if ($xml.NativeSmoke.value -cne 'synthetic') { throw 'CLI CryXml conversion differs.' }
    Move-P4kxPackageRuntimePhase 'mcp'
    $mcp = $commands['p4kx-mcp']
    $null = Invoke-P4kxPackageProcess $mcp.executable (Get-P4kxPackageArguments $mcp @('--help')) $directory (Join-Path $directory 'mcp-help.log')
    Invoke-P4kxPackageMcpSmoke $mcp.executable $archive $directory $expected $mcp.prefix
    Move-P4kxPackageRuntimePhase 'gui'
    $window = $commands['p4kx-gui']
    $recordGuiLaunch = if ($null -ne $MsiPhaseContext) { ${function:Write-P4kxPackageGuiLaunch} }
    Invoke-P4kxPackageGuiSmoke $window.executable $window.prefix $directory $row.os -OnLaunched $recordGuiLaunch
    Move-P4kxPackageRuntimePhase 'receipt'
    [ordered]@{
        target=$Target; package=$Package; binaries=$binaries
        runtime=@{cli_list='success'; cli_extract='success'; cli_convert='success'; mcp_tools='success'; mcp_read='success'; gui_frames='success'}
    } | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $directory 'runtime.json') -Encoding utf8NoBOM
    Move-P4kxPackageRuntimePhase
} catch {
    if ($null -ne $MsiPhaseContext) {
        $failure = $_.Exception
        if ($null -ne $inventoryPhase) {
            Stop-P4kxMsiPhase $MsiPhaseContext $inventoryPhase.token -Failure $failure -RequiredCleanup
        }
        Stop-P4kxMsiPhase $MsiPhaseContext $runtimePhase.token -Failure $failure
    }
    throw
}
