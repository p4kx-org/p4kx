# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-database.ps1')

$baseline = [pscustomobject]@{
    directory_rows = @(
        @('UserPrograms','LocalAppDataFolder','Programs'),
        @('ProgramMenuFolder','TARGETDIR','PMenu'),
        @('APPLICATIONFOLDER','UserPrograms','P4KX'),
        @('LocalAppDataFolder','TARGETDIR','LocalApp'),
        @('TARGETDIR','','SourceDir')
    )
    create_folders = @(@('UserPrograms','Application'), @('APPLICATIONFOLDER','Application'))
    remove_files = @(
        @('RemoveUserPrograms','Application','','P4kxCleanupPrograms','2'),
        @('RemoveApplicationFolder','Application','','P4kxCleanupApplication','2')
    )
    properties = @{}
    ui = @()
    other_sequences = @()
    control_properties = @()
    control_events = @()
    app_search = @()
    upgrade_properties = @()
    custom_actions = @(
        @('SetP4kxCleanupApplication','51','P4kxCleanupApplication','[APPLICATIONFOLDER]'),
        @('SetP4kxCleanupPrograms','51','P4kxCleanupPrograms','[UserPrograms]')
    )
    execute = @(
        @('InstallFiles','','4000'),
        @('RemoveFiles','','3500'),
        @('RemoveFolders','NOT UPGRADINGPRODUCTCODE','3600'),
        @('CreateFolders','NOT WIX_UPGRADE_DETECTED','3700'),
        @('SetP4kxCleanupApplication','NOT UPGRADINGPRODUCTCODE AND $Application = 2','3401'),
        @('SetP4kxCleanupPrograms','NOT UPGRADINGPRODUCTCODE AND $Application = 2','3402')
    )
}
Assert-P4kxMsiFolderLifecycle $baseline
$json = $baseline | ConvertTo-Json -Depth 4

function Assert-RejectedFolderMutation([scriptblock]$Mutation, [string]$Case) {
    $changed = $json | ConvertFrom-Json
    & $Mutation $changed
    try {
        Assert-P4kxMsiFolderLifecycle $changed
    } catch [IO.InvalidDataException] { return }
    throw "Accepted MSI folder mutation: $Case."
}

$changes = [ordered]@{
    missingRoot = { param($m) $m.directory_rows = @($m.directory_rows[0..2]) }
    duplicateDirectory = { param($m) $m.directory_rows += ,$m.directory_rows[2] }
    redirectedApplication = { param($m) $m.directory_rows[2][1] = 'ProgramMenuFolder' }
    renamedApplication = { param($m) $m.directory_rows[2][2] = 'P4KX|Foreign' }
    redirectedPrograms = { param($m) $m.directory_rows[0][1] = 'TARGETDIR' }
    renamedPrograms = { param($m) $m.directory_rows[0][2] = 'Programs:Other' }
    redirectedRoot = { param($m) $m.directory_rows[3][1] = 'ProgramMenuFolder' }
    renamedRoot = { param($m) $m.directory_rows[3][2] = 'Other' }
    missingParent = { param($m) $m.create_folders = ,$m.create_folders[1] }
    missingProduct = { param($m) $m.create_folders = ,$m.create_folders[0] }
    extra = { param($m) $m.create_folders += ,@('Other','Application') }
    duplicate = { param($m) $m.create_folders += ,$m.create_folders[0] }
    directoryCase = { param($m) $m.create_folders[0][0] = 'USERPROGRAMS' }
    wrongOwner = { param($m) $m.create_folders[1][1] = 'RuntimeLibraries' }
    unobservedRemoveFile = { param($m) $m.PSObject.Properties.Remove('remove_files') }
    missingParentRemoval = { param($m) $m.remove_files = ,$m.remove_files[1] }
    missingProductRemoval = { param($m) $m.remove_files = ,$m.remove_files[0] }
    extraRemoval = { param($m) $m.remove_files += ,@('Foreign','Application','','Other','2') }
    duplicateRemoval = { param($m) $m.remove_files[1] = $m.remove_files[0] }
    renamedRemoval = { param($m) $m.remove_files[0][0] = 'REMOVEUSERPROGRAMS' }
    wrongRemovalComponent = { param($m) $m.remove_files[1][1] = 'RuntimeLibraries' }
    wildcardRemoval = { param($m) $m.remove_files[0][2] = '*' }
    namedFileRemoval = { param($m) $m.remove_files[1][2] = 'settings.toml' }
    directRemoval = { param($m) $m.remove_files[1][3] = 'APPLICATIONFOLDER' }
    swappedRemoval = { param($m) $m.remove_files[0][3] = 'P4kxCleanupApplication' }
    forcedUpgrade = { param($m) $m.properties | Add-Member -NotePropertyName UPGRADINGPRODUCTCODE -NotePropertyValue '1' }
    propertyDefault = { param($m) $m.properties | Add-Member -NotePropertyName P4kxCleanupApplication -NotePropertyValue 'foreign' }
    directoryAlias = { param($m) $m.directory_rows += ,@('P4kxCleanupPrograms','TARGETDIR','Other') }
    otherSetter = { param($m) $m.custom_actions += ,@('Overwrite','51','P4kxCleanupApplication','Other') }
    wrongType = { param($m) $m.custom_actions[0][1] = '35' }
    wrongProperty = { param($m) $m.custom_actions[1][2] = 'P4KXCLEANUPPROGRAMS' }
    wrongTarget = { param($m) $m.custom_actions[0][3] = '[UserPrograms]' }
    otherSequence = { param($m) $m.other_sequences += 'SetP4kxCleanupPrograms' }
    uiSequence = { param($m) $m.ui += ,@('SetP4kxCleanupApplication','','100') }
    search = { param($m) $m.app_search += ,@('P4kxCleanupPrograms','Foreign') }
    upgrade = { param($m) $m.upgrade_properties += 'P4kxCleanupPrograms' }
    control = { param($m) $m.control_properties += 'P4kxCleanupPrograms' }
    controlEvent = { param($m) $m.control_events += '[P4kxCleanupApplication]' }
    missingSequenceEvidence = { param($m) $m.PSObject.Properties.Remove('other_sequences') }
    cleanupDuringUpgrade = { param($m) $m.execute[4][1] = '$Application = 2' }
    missingRemovalGuard = { param($m) $m.execute[5][1] = 'NOT UPGRADINGPRODUCTCODE' }
    unconditionalCreation = { param($m) $m.execute[3][1] = '' }
    wrongCreationGuard = { param($m) $m.execute[3][1] = 'NOT UPGRADINGPRODUCTCODE' }
    lateSetter = { param($m) $m.execute[4][2] = '3402' }
    removalBeforeBinding = { param($m) $m.execute[1][2] = '3402' }
    installRemoval = { param($m) $m.remove_files[1][4] = '1' }
    bothModes = { param($m) $m.remove_files[0][4] = '3' }
    incompleteRemoval = { param($m) $m.remove_files[0] = $m.remove_files[0][0..3] }
    unconditionalRemoval = { param($m) $m.execute[2][1] = '' }
    wrongUpgradeCondition = { param($m) $m.execute[2][1] = 'NOT WIX_UPGRADE_DETECTED' }
    removalBeforeFiles = { param($m) $m.execute[2][2] = '3499' }
    simultaneousFolderActions = { param($m) $m.execute[3][2] = '3600' }
    creationAfterInstall = { param($m) $m.execute[3][2] = '4001' }
    disabledRemoval = { param($m) $m.execute[1][2] = '0' }
}
foreach ($case in $changes.Keys) { Assert-RejectedFolderMutation $changes[$case] $case }
foreach ($action in $baseline.execute) {
    $name = $action[0]
    Assert-RejectedFolderMutation { param($m) $m.execute = @($m.execute | Where-Object { $_[0] -cne $name }) } "missing $name"
    Assert-RejectedFolderMutation { param($m) $m.execute += ,$action } "duplicate $name"
    Assert-RejectedFolderMutation { param($m) ($m.execute | Where-Object { $_[0] -ceq $name })[1] = '1' } "condition for $name"
}
$count = $changes.Count + 3 * $baseline.execute.Count
"PASS: $count MSI folder mutations rejected across ownership, empty-folder cleanup and execute order."
