$ErrorActionPreference='Stop'

function Assert-P4kxMsiFields($Record,[string[]]$Expected) {
    if($Record -is [Collections.IDictionary]){$names=@($Record.Keys)}
    elseif($Record -is [System.Management.Automation.PSCustomObject]){$names=@($Record.PSObject.Properties.Name)}
    else{throw 'Expected an MSI evidence object.'}
    if($names.Count -ne $Expected.Count -or @($Expected | Where-Object { $_ -cnotin $names }).Count){
        throw 'Missing or unexpected MSI evidence field.'
    }
}

function Get-P4kxMsiCommonIdentity($Report) {
    return @{
        schema=$Report.schema;scope=$Report.scope;target=$Report.target;revision=$Report.revision;run=$Report.run
        msi_sha256=$Report.msi_sha256;helper_sha256=$Report.helper_sha256;fixture_sha256=$Report.fixture_sha256
        msi_identity=$Report.msi_identity
    }
}

function Assert-P4kxMsiIdentity($Report,$Platform,[string]$Revision,[string]$MsiHash) {
    foreach($key in @('scope','target','revision','run','msi_sha256','helper_sha256','fixture_sha256')){
        if($Report.$key -isnot [string]){throw "Expected a string for MSI $key."}
    }
    if($Report.schema -isnot [int] -and $Report.schema -isnot [long] -or
        $Report.scope -cne 'native-synthetic' -or $Report.target -cne $Platform.target -or $Platform.arch -cnotin @('amd64','arm64') -or
        $Report.revision -cne $Revision -or $Revision -cnotmatch '\A[a-f0-9]{40}(?:[a-f0-9]{24})?\z' -or
        $Report.run -cnotmatch '\A[1-9][0-9]*\z' -or $Report.msi_sha256 -cne $MsiHash -or
        $MsiHash -cnotmatch '\A[a-f0-9]{64}\z' -or $Report.helper_sha256 -cnotmatch '\A[a-f0-9]{64}\z' -or
        $Report.fixture_sha256 -cnotmatch '\A[a-f0-9]{64}\z'){
        throw 'MSI evidence source or target differs.'
    }
    Assert-P4kxMsiFields $Report.msi_identity @('product','package')
    foreach($key in @('product','package')){
        if($Report.msi_identity.$key -isnot [string] -or [guid]$Report.msi_identity.$key -eq [guid]::Empty){throw "Invalid MSI $key identity."}
    }
}

function Get-P4kxMsiImageContext($Report,$Platform) {
    if($Report.attempt -isnot [string] -or $Report.attempt -cnotmatch '\A[1-9][0-9]*\z' -or
        $Report.folder -isnot [string] -or [string]::IsNullOrWhiteSpace($Report.folder) -or
        $Report.raw_root -isnot [string] -or [string]::IsNullOrWhiteSpace($Report.raw_root)){
        throw 'Missing local MSI image context.'
    }
    return @{revision=$Report.revision;run=$Report.run;attempt=$Report.attempt;root=$Report.raw_root;arch=$(if($Platform.arch -ceq 'amd64'){'x86_64'}else{'aarch64'})}
}

function Assert-P4kxMsiReset($Reset,$Baseline,$Context) {
    if($Reset.fixture_only -isnot [bool] -or -not $Reset.fixture_only){throw 'Missing independent fixture reset.'}
    foreach($snapshot in @($Reset.before,$Reset.after)){Assert-P4kxRawMsiEnvelope $Context $snapshot}
    foreach($slot in @('path','state','sequence','binding')){
        if(-not (Test-P4kxRawMsiValueEqual $Reset.after.image.$slot $Baseline.image.$slot)){throw "Reset changed the original $slot."}
    }
    foreach($key in @('environment','installer','ownership','invocation')){
        if($null -eq $Baseline.image.keys.$key -or $Reset.after.image.keys.$key -cne $Baseline.image.keys.$key){
            throw "Reset changed the original $key key."
        }
    }
}

function Assert-P4kxMsiLegacyEvidence($Legacy,$Context) {
    foreach($snapshot in @($Legacy.before,$Legacy.observed_cleanup_rest,$Legacy.after)){Assert-P4kxRawMsiEnvelope $Context $snapshot}
    Assert-P4kxRawMsiPathEqual $Legacy.observed_cleanup_rest $Legacy.after
    $changed=-not (Test-P4kxRawMsiValueEqual $Legacy.before.image.path $Legacy.observed_cleanup_rest.image.path)
    if($Legacy.prior_mutation -isnot [bool] -or $Legacy.prior_mutation -ne $changed){throw 'Historical calibration differs from its original observation.'}
}

function Assert-P4kxMsiRawCases($Report,$Context) {
    if($Report.adapter.outcome -cne 'success'){throw 'Native helper probe failed.'}
    $expected=@(Get-P4kxPathFixtureCases)
    if((($Report.raw_cases.name | Sort-Object) -join ',') -cne (($expected.name | Sort-Object) -join ',')){throw 'The eight exact PATH cases did not execute exactly once.'}
    foreach($case in $Report.raw_cases){
        if($case.outcome -cne 'success' -or $null -ne $case.error -or $case.fixture_reset.fixture_only -isnot [bool] -or -not $case.fixture_reset.fixture_only){throw 'A raw PATH case failed or lacks independent cleanup/reset.'}
        foreach($snapshot in @($case.before,$case.installed,$case.after,$case.fixture_reset.before,$case.fixture_reset.after)){Assert-P4kxRawMsiEnvelope $context $snapshot}
        if($Report.schema -eq 2){Assert-P4kxMsiReset $case.fixture_reset $Report.baseline $context}
        $definition=@($expected | Where-Object name -CEQ $case.name)[0]
        if(-not (Test-P4kxRawMsiValueEqual $case.before.image.path (ConvertTo-P4kxRawPathFixture $definition.state))){throw 'Observed raw seed differs from the declared original eight cases.'}
        Assert-P4kxRawMsiPathEqual $case.before $case.after
        Assert-P4kxRawMsiInstalled $case.before $case.installed $Report.msi_identity $Report.folder
        if($case.installed.core.owner.claim -cne 'inserted'){throw 'Synthetic PATH case lacks an actual insertion claim.'}
    }
    if($Report.schema -eq 2){Assert-P4kxMsiReset $Report.adapter.fixture_reset $Report.baseline $context}
    Assert-P4kxMsiAdapterEvidence $Report.adapter $Report $context
}

function Assert-P4kxMsiProductEvidence($Report,$Platform,$Context) {
    $required=[ordered]@{}
    if($Report.schema -eq 2){
        Assert-P4kxMsiReset $Report.lifecycle_reset $Report.baseline $context
        if($Platform.arch -ceq 'amd64'){
            foreach($name in @('legacy-calibration-install','legacy-calibration-uninstall','previous-install','rename-upgrade','historical-uninstall')){$required[$name]=0}
            Assert-P4kxMsiLegacyEvidence $Report.legacy $context
        }elseif($null -ne $Report.legacy){throw 'ARM64 cannot supply x64 migration evidence.'}
    }
    $required+=[ordered]@{install=0;'feature-noop'=0;'rollback-disabled'=1603;repair=0;rollback=1603;upgrade=0;'downgrade-blocked'=1603;uninstall=0}
    if($Platform.arch -ceq 'arm64'){
        foreach($name in @('amd64-compatibility-install','same-version-native-replacement','same-version-amd64-replacement','replacement-uninstall')){$required[$name]=0}
    }else{$required['wrong-cpu-rejected']=1633}
    if($Report.schema -eq 2 -and (($Report.lifecycle_steps.name -join ',') -cne ($required.Keys -join ','))){
        throw 'Unexpected, missing or out-of-order MSI lifecycle action.'
    }
    foreach($name in $required.Keys){
        $steps=@($Report.lifecycle_steps | Where-Object name -CEQ $name)
        if($steps.Count -ne 1 -or $steps[0].exit_code -isnot [int] -and $steps[0].exit_code -isnot [long] -or $steps[0].exit_code -ne $required[$name]){throw 'Required MSI lifecycle action or actual exit code is missing.'}
        Assert-P4kxRawMsiEnvelope $context $steps[0].before
        Assert-P4kxRawMsiEnvelope $context $steps[0].after
        if($name -cin @('feature-noop','rollback-disabled')){Assert-P4kxMsiReservedCleanup $steps[0].before $steps[0].after $Report.msi_identity}
        if($name -ceq 'downgrade-blocked'){
            foreach($slot in @('path','state','sequence','binding')){
                if(-not (Test-P4kxRawMsiValueEqual $steps[0].before.image.$slot $steps[0].after.image.$slot)){throw 'Downgrade mutated the invocation store.'}
            }
        }
    }
    if($Platform.arch -ceq 'amd64' -and ($Report.legacy.calibration -cne 'success' -or $Report.legacy.upgrade -cne 'success')){throw 'Historical observed-cleanup calibration or migration failed.'}
}

<#
.SYNOPSIS
Accepts only success or a delivery diagnostic from the private notification command.
#>
function Assert-P4kxMsiNotificationStatus($Status) {
    if ($Status -isnot [int] -and $Status -isnot [long]) { throw 'Expected a numeric MSI notification status.' }
    if ($Status -eq 0 -or
        ($Status -ge 0x20000000 -and $Status -le 0x3fffffff) -or
        ($Status -ge 0x60000001 -and $Status -le 0x60000004) -or
        ($Status -ge 0x60000101 -and $Status -le 0x60000107)) { return }
    throw "Unexpected MSI notification status $Status."
}

function Assert-P4kxMsiAdapterEvidence {
    param($Adapter,$Report,$Context)
    Assert-P4kxMsiNotificationStatus $Adapter.notification_exit_code
    foreach($snapshot in @($Adapter.before,$Adapter.applied,$Adapter.foreign,$Adapter.after,$Adapter.fixture_reset.before,$Adapter.fixture_reset.after)){Assert-P4kxRawMsiEnvelope $Context $snapshot}
    Assert-P4kxRawMsiInstalled $Adapter.before $Adapter.applied $Report.msi_identity $Report.folder applied
    $prefix=[Convert]::ToHexString([Text.Encoding]::Unicode.GetBytes('C:\P4kxSynthetic\external;')).ToLowerInvariant()
    if($Adapter.after.core.phase -cne 'rolledBack' -or $null -ne $Adapter.after.core.owner -or
        $Adapter.applied.core.journal_binding -cnotmatch '\Av1\|[0-9]+\|[0-9a-f]{32}\|[0-9a-f]{32}\|[0-9a-f]{64}\z' -or
        $Adapter.after.core.journal_binding -cne $Adapter.applied.core.journal_binding -or
        -not (Test-P4kxRawMsiValueEqual $Adapter.foreign.image.path @{registry_type=2;bytes_hex=$prefix+$Adapter.applied.image.path.bytes_hex}) -or
        -not (Test-P4kxRawMsiValueEqual $Adapter.after.image.path @{registry_type=2;bytes_hex=$prefix+$Adapter.before.image.path.bytes_hex}) -or
        $Adapter.fixture_reset.fixture_only -isnot [bool] -or -not $Adapter.fixture_reset.fixture_only){throw 'Native helper rollback did not preserve the external raw edit and captured binding.'}
}


<#
.SYNOPSIS
Validates a single host's product or PATH report against the selected release MSI.
#>
function Assert-P4kxMsiScenarioVerification {
    param($Report,[ValidateSet('Product','Path',IgnoreCase=$false)][string]$Scenario,$Platform,[string]$Revision,[string]$MsiHash)
    Assert-P4kxMsiIdentity $Report $Platform $Revision $MsiHash
    if($Report.schema -ne 2 -or $Report.scenario -isnot [string] -or $Report.scenario -cne $Scenario){throw 'Unexpected MSI scenario or schema.'}
    $fields=@((Get-P4kxMsiCommonIdentity $Report).Keys)+@('scenario','attempt','folder','raw_root','baseline','final_reset')
    $context=Get-P4kxMsiImageContext $Report $Platform
    Assert-P4kxRawMsiEnvelope $context $Report.baseline
    Assert-P4kxMsiReset $Report.final_reset $Report.baseline $context
    if($Scenario -ceq 'Product'){
        Assert-P4kxMsiFields $Report ($fields+@('lifecycle_reset','lifecycle_steps','legacy'))
        Assert-P4kxMsiProductEvidence $Report $Platform $context
    }else{
        Assert-P4kxMsiFields $Report ($fields+@('raw_cases','adapter'))
        Assert-P4kxMsiRawCases $Report $context
    }
}

<#
.SYNOPSIS
Joins two independently verified hosts without rewriting either Registry context.
#>
function Join-P4kxMsiPathVerification {
    param($Product,$Path,$Platform,[string]$Revision,[string]$MsiHash)
    $report=Get-P4kxMsiCommonIdentity $Product
    $report.product=$Product
    $report.path=$Path
    Assert-P4kxMsiPathVerification $report $Platform $Revision $MsiHash
    return $report
}

<#
.SYNOPSIS
Validates a complete combined or two-host MSI report.
#>
function Assert-P4kxMsiPathVerification {
    param($Report,$Platform,[string]$Revision,[string]$MsiHash)
    Assert-P4kxMsiIdentity $Report $Platform $Revision $MsiHash
    if($Report.schema -eq 1){
        $context=Get-P4kxMsiImageContext $Report $Platform
        Assert-P4kxMsiRawCases $Report $context
        Assert-P4kxMsiProductEvidence $Report $Platform $context
        return
    }
    if($Report.schema -ne 2){throw 'Unsupported MSI report schema.'}
    $common=Get-P4kxMsiCommonIdentity $Report
    Assert-P4kxMsiFields $Report (@($common.Keys)+@('product','path'))
    foreach($scenario in @('Product','Path')){
        $part=$Report.($scenario.ToLowerInvariant())
        Assert-P4kxMsiScenarioVerification $part $scenario $Platform $Revision $MsiHash
        foreach($key in $common.Keys){
            if($key -cne 'msi_identity' -and $part.$key -cne $Report.$key){throw "MSI $scenario differs at $key."}
        }
        foreach($key in @('product','package')){
            if($part.msi_identity.$key -cne $Report.msi_identity.$key){throw "MSI $scenario differs at $key identity."}
        }
    }
}
