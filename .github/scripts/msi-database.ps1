$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-package-code.ps1')
. (Join-Path $PSScriptRoot 'msi-transport-contract.ps1')

function Close-P4kxComObject {
    param($Object)
    if ($null -ne $Object) { [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($Object) }
}

function Get-P4kxComProperty {
    param($Object, [string]$Name, [object[]]$Arguments)
    return ,$Object.GetType().InvokeMember($Name, [Reflection.BindingFlags]::GetProperty, $null, $Object, $Arguments)
}

function Invoke-P4kxComMethod {
    param($Object, [string]$Name, [object[]]$Arguments)
    return ,$Object.GetType().InvokeMember($Name, [Reflection.BindingFlags]::InvokeMethod, $null, $Object, $Arguments)
}

function Read-P4kxMsiRows {
    param($Database, [string]$Query, [int]$Columns)
    $view = Invoke-P4kxComMethod $Database 'OpenView' @($Query)
    try {
        [void](Invoke-P4kxComMethod $view 'Execute' @())
        while ($record = Invoke-P4kxComMethod $view 'Fetch' @()) {
            try { $row = @(for ($index = 1; $index -le $Columns; $index++) { Get-P4kxComProperty $record 'StringData' @($index) }) }
            finally { Close-P4kxComObject $record }
            Write-Output -NoEnumerate $row
        }
    }
    finally { [void](Invoke-P4kxComMethod $view 'Close' @()); Close-P4kxComObject $view }
}

function Get-P4kxMsiMetadata {
    param([string]$Path)
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $database = Invoke-P4kxComMethod $installer 'OpenDatabase' @((Resolve-Path -LiteralPath $Path).Path, 0)
    $summary = $null
    try {
        $properties = [Collections.Generic.Dictionary[string,string]]::new([StringComparer]::Ordinal)
        foreach ($row in Read-P4kxMsiRows $database 'SELECT `Property`, `Value` FROM `Property`' 2) { $properties.Add($row[0],$row[1]) }
        $tables = @(Read-P4kxMsiRows $database 'SELECT `Name` FROM `_Tables`' 1 | ForEach-Object { $_[0] })
        $directories = @(Read-P4kxMsiRows $database 'SELECT `Directory`, `Directory_Parent`, `DefaultDir` FROM `Directory`' 3)
        $execute = @(Read-P4kxMsiRows $database 'SELECT `Action`, `Condition`, `Sequence` FROM `InstallExecuteSequence`' 3)
        $otherSequences = @(foreach ($name in 'AdminExecuteSequence','AdminUISequence','AdvtExecuteSequence') {
            if ($name -cin $tables) {
                Read-P4kxMsiRows $database ('SELECT `Action` FROM `{0}`' -f $name) 1 | ForEach-Object { $_[0] }
            }
        })
        $summary = Get-P4kxComProperty $database 'SummaryInformation' @(0)
        return [pscustomobject]@{
            product=$properties.ProductCode; upgrade=$properties.UpgradeCode; version=$properties.ProductVersion
            template=(Get-P4kxComProperty $summary 'Property' @(7)); package=(Get-P4kxComProperty $summary 'Property' @(9))
            components=@(Read-P4kxMsiRows $database 'SELECT `ComponentId`, `Attributes` FROM `Component`' 2)
            files=@(Read-P4kxMsiRows $database 'SELECT `FileName` FROM `File`' 1 | ForEach-Object { $_[0] -replace '^.*\|', '' })
            properties=$properties
            sequence=@(foreach ($row in $execute) { Write-Output -NoEnumerate @($row[0], $row[2]) })
            execute=$execute
            ui=@(if ('InstallUISequence' -in $tables) { Read-P4kxMsiRows $database 'SELECT `Action`, `Condition`, `Sequence` FROM `InstallUISequence`' 3 })
            custom_actions=@(if ('CustomAction' -in $tables) { Read-P4kxMsiRows $database 'SELECT `Action`, `Type`, `Source`, `Target` FROM `CustomAction`' 4 })
            app_search=@(if ('AppSearch' -in $tables) { Read-P4kxMsiRows $database 'SELECT `Property`, `Signature_` FROM `AppSearch`' 2 })
            reg_locator=@(if ('RegLocator' -in $tables) { Read-P4kxMsiRows $database 'SELECT `Signature_`, `Root`, `Key`, `Name`, `Type` FROM `RegLocator`' 5 })
            upgrade_properties=@(Read-P4kxMsiRows $database 'SELECT `ActionProperty` FROM `Upgrade`' 1 | ForEach-Object { $_[0] } | Sort-Object -Unique)
            binary_names=@(if ('Binary' -in $tables) { Read-P4kxMsiRows $database 'SELECT `Name` FROM `Binary`' 1 | ForEach-Object { $_[0] } })
            create_folders=@(if ('CreateFolder' -cin $tables) { Read-P4kxMsiRows $database 'SELECT `Directory_`, `Component_` FROM `CreateFolder`' 2 })
            remove_files=@(if ('RemoveFile' -cin $tables) { Read-P4kxMsiRows $database 'SELECT `FileKey`, `Component_`, `FileName`, `DirProperty`, `InstallMode` FROM `RemoveFile`' 5 })
            other_sequences=$otherSequences
            control_properties=@(if ('Control' -cin $tables) { Read-P4kxMsiRows $database 'SELECT `Property` FROM `Control`' 1 | ForEach-Object { $_[0] } })
            control_events=@(if ('ControlEvent' -cin $tables) { Read-P4kxMsiRows $database 'SELECT `Event` FROM `ControlEvent`' 1 | ForEach-Object { $_[0] } })
            directory_rows=$directories
            directories=@($directories | ForEach-Object { $_[0] })
            registry=@(Read-P4kxMsiRows $database 'SELECT `Root`, `Key`, `Name` FROM `Registry`' 3)
            environment=@(if ('Environment' -in $tables) { Read-P4kxMsiRows $database 'SELECT `Name`, `Value`, `Component_` FROM `Environment`' 3 })
        }
    }
    finally { Close-P4kxComObject $summary; Close-P4kxComObject $database; Close-P4kxComObject $installer }
}

function Assert-P4kxMsiFolderRows($Table, $Rows, $Expected, [switch]$AllowOtherKeys) {
    if ($Rows -isnot [array] -or (!$AllowOtherKeys -and $Rows.Count -ne $Expected.Count)) {
        throw [IO.InvalidDataException]::new("Unexpected MSI $Table row count.")
    }
    foreach ($entry in $Expected) {
        $matchesForKey = @($Rows | Where-Object { [object]::Equals($_[0], $entry[0]) })
        if ($matchesForKey.Count -ne 1 -or $matchesForKey[0].Count -ne $entry.Count) {
            throw [IO.InvalidDataException]::new("Expected one complete MSI $Table row for $($entry[0]).")
        }
        for ($column = 1; $column -lt $entry.Count; $column++) {
            if (![object]::Equals($matchesForKey[0][$column], $entry[$column])) {
                throw [IO.InvalidDataException]::new("Unexpected MSI $Table binding for $($entry[0]).")
            }
        }
    }
}

function Assert-P4kxMsiCleanupBindings($Metadata) {
    if ($null -eq $Metadata.properties -or $Metadata.other_sequences -isnot [array] -or
        $Metadata.ui -isnot [array] -or $Metadata.app_search -isnot [array] -or $Metadata.upgrade_properties -isnot [array] -or
        $Metadata.control_properties -isnot [array] -or $Metadata.control_events -isnot [array]) {
        throw [IO.InvalidDataException]::new('Missing MSI cleanup property sources.')
    }
    $defaults = if ($Metadata.properties -is [Collections.IDictionary]) {
        $Metadata.properties.Keys
    } else {
        $Metadata.properties.PSObject.Properties.Name
    }
    if ('UPGRADINGPRODUCTCODE' -cin $defaults) {
        throw [IO.InvalidDataException]::new('MSI must leave upgrade removal detection to Windows Installer.')
    }
    foreach ($action in Get-P4kxMsiCleanupActions) {
        $alias = $action.source
        $writers = @($Metadata.custom_actions | Where-Object { $_[2] -ceq $alias })
        if ($alias -cin $defaults -or $alias -cin $Metadata.upgrade_properties -or
            $alias -cin $Metadata.control_properties -or "[$alias]" -cin $Metadata.control_events -or
            $Metadata.app_search.Where({ $_[0] -ceq $alias }).Count -or
            $Metadata.directory_rows.Where({ $_[0] -ceq $alias }).Count -or
            $writers.Count -ne 1 -or $writers[0][0] -cne $action.name -or
            $action.name -cin $Metadata.other_sequences -or $Metadata.ui.Where({ $_[0] -ceq $action.name }).Count) {
            throw [IO.InvalidDataException]::new("MSI cleanup property has an unexpected binding: $alias.")
        }
        Assert-P4kxMsiFolderRows CustomAction $Metadata.custom_actions (,@(
            $action.name, [string]$action.type, $alias, $action.target
        )) -AllowOtherKeys
        Assert-P4kxMsiFolderRows InstallExecuteSequence $Metadata.execute (,@(
            $action.name, $action.condition, [string]$action.sequence
        )) -AllowOtherKeys
    }
}

<#
.SYNOPSIS
Requires explicit per-user folder ownership and uninstall-only cleanup of the two empty folders.
#>
function Assert-P4kxMsiFolderLifecycle {
    param([Parameter(Mandatory)]$Metadata)
    Assert-P4kxMsiFolderRows Directory $Metadata.directory_rows @(
        @('APPLICATIONFOLDER','UserPrograms','P4KX'),
        @('UserPrograms','LocalAppDataFolder','Programs'),
        @('LocalAppDataFolder','TARGETDIR','LocalApp'),
        @('TARGETDIR','','SourceDir')
    ) -AllowOtherKeys
    Assert-P4kxMsiFolderRows CreateFolder $Metadata.create_folders @(
        @('APPLICATIONFOLDER','Application'),
        @('UserPrograms','Application')
    )
    # StringData exposes a null FileName as ''. Mode 2 runs only on component removal.
    Assert-P4kxMsiFolderRows RemoveFile $Metadata.remove_files @(
        @('RemoveApplicationFolder','Application','','P4kxCleanupApplication','2'),
        @('RemoveUserPrograms','Application','','P4kxCleanupPrograms','2')
    )

    Assert-P4kxMsiCleanupBindings $Metadata
    $conditions = [ordered]@{
        RemoveFiles=''
        RemoveFolders='NOT UPGRADINGPRODUCTCODE'
        CreateFolders='NOT WIX_UPGRADE_DETECTED'
        InstallFiles=''
    }
    $previous = ((Get-P4kxMsiCleanupActions).sequence | Measure-Object -Maximum).Maximum
    foreach ($name in $conditions.Keys) {
        $rows = @($Metadata.execute | Where-Object { [object]::Equals($_[0], $name) })
        if ($rows.Count -ne 1 -or $rows[0].Count -ne 3 -or
            ![object]::Equals($rows[0][1], $conditions[$name]) -or
            $rows[0][2] -cnotmatch '\A[1-9][0-9]*\z' -or [int]$rows[0][2] -le $previous) {
            throw [IO.InvalidDataException]::new("Missing, misordered or incorrectly guarded MSI folder action: $name.")
        }
        $previous = [int]$rows[0][2]
    }
}

function Assert-P4kxMsiMetadata {
    param($Metadata, $Platform, [string]$Version, [string]$UpgradeCode)
    $cpu = if ($Platform.msi_arch -eq 'arm64') { 'Arm64' } else { $Platform.msi_arch }
    if ($Metadata.template -cne "$cpu;1033" -or $Metadata.version -cne $Version -or
        $Metadata.upgrade.Trim('{}') -ine $UpgradeCode.Trim('{}') -or
        $Metadata.product -notmatch '^\{[0-9A-F-]{36}\}$') { throw 'MSI CPU/product/version/upgrade identity mismatch.' }
    if (@($Metadata.components | Where-Object { ([int]$_[1] -band 256) -eq 0 }).Count -gt 0) { throw 'MSI contains a non-64-bit component.' }
    foreach ($file in @('p4kx.exe', 'p4kx-gui.exe', 'p4kx-mcp.exe', 'p4kx-distribution.json',
        'THIRD-PARTY-NOTICES.md', 'windows-runtime.json', 'MICROSOFT-REDISTRIBUTABLE-NOTICE.txt')) {
        if (@($Metadata.files | Where-Object { $_ -ceq $file }).Count -ne 1) { throw "Missing or duplicate MSI file: $file" }
    }
    if (@($Metadata.files | Where-Object { $_ -match '^(settings\.toml|.*key.*)$' }).Count -ne 0 -or
        'AppDataFolder' -in $Metadata.directories) { throw 'MSI must not own profile/key files.' }
    $sequence = @{}
    foreach ($action in $Metadata.sequence) { $sequence[$action[0]] = [int]$action[1] }
    if ($sequence.RemoveExistingProducts -le $sequence.InstallInitialize -or
        $sequence.RemoveExistingProducts -ge $sequence.ProcessComponents) { throw 'MSI upgrade removal is not early and transactional.' }
    Assert-P4kxMsiTransport $Metadata
    Assert-P4kxMsiFolderLifecycle $Metadata
}

function New-P4kxRollbackMsi {
    param([string]$Source, [string]$Destination, [ValidateSet('after-execute', 'after-commit')][string]$FailureAt = 'after-execute')
    Copy-Item -LiteralPath $Source -Destination $Destination
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $database = Invoke-P4kxComMethod $installer 'OpenDatabase' @([IO.Path]::GetFullPath($Destination), 1)
    $summary = $null
    try {
        $queries = @()
        $actions = @(Read-P4kxMsiRows $database 'SELECT `Name` FROM `_Tables` WHERE `Name` = ''CustomAction''' 1)
        if ($actions.Count -eq 0) {
            $queries += 'CREATE TABLE `CustomAction` (`Action` CHAR(72) NOT NULL, `Type` SHORT NOT NULL, `Source` CHAR(72), `Target` CHAR(255) LOCALIZABLE, `ExtendedType` LONG PRIMARY KEY `Action`)'
        }
        $failureQuery = if ($FailureAt -ceq 'after-commit') {
            'INSERT INTO `CustomAction` (`Action`, `Type`, `Source`, `Target`) VALUES (''P4kxRollbackProbe'', 9730, ''P4kxPathHelper'', ''invalid-injected-commit-command'')'
        } else {
            'INSERT INTO `CustomAction` (`Action`, `Type`, `Target`) VALUES (''P4kxRollbackProbe'', 19, ''P4KX rollback verification failure'')'
        }
        $queries += @(
            ('UPDATE `Property` SET `Value` = ''{0}'' WHERE `Property` = ''ProductCode''' -f "{$([guid]::NewGuid())}"),
            $failureQuery,
            'INSERT INTO `InstallExecuteSequence` (`Action`, `Condition`, `Sequence`) VALUES (''P4kxRollbackProbe'', ''1'', 6550)'
        )
        $execute = @(Read-P4kxMsiRows $database 'SELECT `Action` FROM `InstallExecuteSequence` WHERE `Action` = ''InstallExecute''' 1)
        if ($execute.Count -eq 0) {
            $queries += 'INSERT INTO `InstallExecuteSequence` (`Action`, `Sequence`) VALUES (''InstallExecute'', 6500)'
        }
        foreach ($query in $queries) {
            $view = Invoke-P4kxComMethod $database 'OpenView' @($query)
            try { [void](Invoke-P4kxComMethod $view 'Execute' @()) }
            finally { [void](Invoke-P4kxComMethod $view 'Close' @()); Close-P4kxComObject $view }
        }
        $summary = Get-P4kxComProperty $database 'SummaryInformation' @(1)
        $package = "{$([guid]::NewGuid())}"
        [void]$summary.GetType().InvokeMember('Property', [Reflection.BindingFlags]::SetProperty, $null, $summary, @(9, $package))
        Set-P4kxMsiPrivatePackageCode $database $package
        [void](Invoke-P4kxComMethod $summary 'Persist' @())
        [void](Invoke-P4kxComMethod $database 'Commit' @())
    }
    finally { Close-P4kxComObject $summary; Close-P4kxComObject $database; Close-P4kxComObject $installer }
}

<#
.SYNOPSIS
Returns the installer-owned per-user registry keys of the supported predecessor MSI.
#>
function Get-P4kxPredecessorRegistryKeys {
    param([Parameter(Mandatory)]$Metadata)
    $keys = @($Metadata.registry | Where-Object { $_[0] -eq '1' -and $_[1] -match '^Software\\KRT\\P4K-Extractor(?:\\|$)' } | ForEach-Object { $_[1] } | Select-Object -Unique)
    if ($keys.Count -eq 0) { throw 'Historical MSI has no expected per-user installer identity.' }
    return $keys
}
