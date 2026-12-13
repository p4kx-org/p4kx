[CmdletBinding(DefaultParameterSetName='Verify')]
param(
    [Parameter(Mandatory,ParameterSetName='Fixture')]
    [ValidateSet('x86_64-pc-windows-msvc','aarch64-pc-windows-msvc')][string]$FixtureTarget,
    [Parameter(Mandatory,ParameterSetName='Fixture')]
    [ValidatePattern('\A(?:[0-9a-f]{40}|[0-9a-f]{64})\z')][string]$FixtureRevision,
    [Parameter(Mandatory,ParameterSetName='Fixture')]
    [ValidatePattern('\A[0-9a-f]{64}\z')][string]$FixtureMsiSha256,
    [Parameter(ParameterSetName='Fixture')]
    [ValidatePattern('\A[1-9][0-9]*\z')][string]$FixtureRunId = '12',
    [Parameter(ParameterSetName='Fixture')]
    [ValidatePattern('\A[1-9][0-9]*\z')][string]$FixtureAttempt = '3',
    [Parameter(ParameterSetName='Fixture')][switch]$Split
)
$revision=if($PSCmdlet.ParameterSetName -ceq 'Fixture'){$FixtureRevision}else{'1'*40}
$msiHash=if($PSCmdlet.ParameterSetName -ceq 'Fixture'){$FixtureMsiSha256}else{'a'*64}
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'msi-path-verification.ps1')
$checks=0
function Assert-Test([bool]$Value,[string]$Message){if(-not $Value){throw $Message};$script:checks++}
function Copy-TestValue($Value){return $Value | ConvertTo-Json -Depth 12 | ConvertFrom-Json -AsHashtable}
function New-TestImage($Path){
    return @{schema=1;role='disposable-ci-registry-fixture';revision=$revision;run=$FixtureRunId;attempt=$FixtureAttempt;process_arch='x86_64';root='C:\runner\raw';
        image=@{path=$Path;state=$null;sequence=$null;binding=$null;keys=@{environment=$true;installer=$false;ownership=$false;invocation=$false}};
        core=@{status='valid';sequence='4';phase='committed';owner=$null;reserved_binding=$null;reservation_phase=$null;cancelled_binding=$null;journal_binding=$null}}
}
$metadata=@{product='11111111-1111-1111-1111-111111111111';package='22222222-2222-2222-2222-222222222222'}
$context=@{msi='current.msi';metadata=$metadata;upgrade='upgrade';folder='C:\P4KX';shortcut='shortcut';logs=$PSScriptRoot;helper='helper';helper_calls=0}
$fixture=@{}
$original=New-TestImage @{registry_type=2;bytes_hex='41000000'}
$script:state=Copy-TestValue $original
$script:seeds=0;$script:installs=0;$script:failNext=$false;$script:failCleanup=$false;$script:failCleanupAfterInstall=$false
$script:originalFailure=[InvalidOperationException]::new('synthetic original failure')
function Get-P4kxRawMsiImage($Fixture){return Copy-TestValue $script:state}
function Set-P4kxRawMsiPath($Fixture,$Expected,$Path){
    Assert-Test (Test-P4kxRawMsiValueEqual $Expected.image.path $script:state.image.path) 'Mock CAS was not bound to the current raw value.'
    $script:state.image.path=Copy-TestValue $Path;$script:seeds++;return Copy-TestValue $script:state
}
function Restore-P4kxRawMsiImage($Fixture,$Expected,$Original){$script:state=Copy-TestValue $Original;return Copy-TestValue $script:state}
function Get-P4kxInstalledProducts($Upgrade){if($null -ne $script:state.core.owner){return @($metadata.product)};return @()}
function Assert-P4kxInstallationOwnershipAbsent($Upgrade,$Folder,$Shortcut){if($script:failCleanup){throw 'synthetic unresolved ownership'};Assert-Test ($null -eq $script:state.core.owner) 'Cleanup left an owner.'}
function Assert-P4kxInstalledProduct($Metadata,$Folder,$Shortcut){Assert-Test ($null -ne $script:state.core.owner) 'Mock installation has no owner.'}
function Set-TestInstalled {
    $entry=[Convert]::ToHexString([Text.Encoding]::Unicode.GetBytes('C:\P4KX\')).ToLowerInvariant()
    $script:state.image.path=if($null -eq $script:state.image.path){@{registry_type=1;bytes_hex=$entry+'0000'}}else{@{registry_type=$script:state.image.path.registry_type;bytes_hex=$entry+'3b00'+$script:state.image.path.bytes_hex}}
    $script:state.core.owner=@{product=('1'*32);package=('2'*32);claim='inserted'}
    $script:state.core.phase='committed'
}
function Invoke-P4kxMsiexec($Arguments,$Log,$ExpectedCode=0,$RawFixture,$Diagnostics){
    if($Diagnostics){$Diagnostics.events+='invoke '+$Arguments[0]+' '+[IO.Path]::GetFileName($Log)}
    $before=Copy-TestValue $script:state
    if($Arguments[0] -ceq '/i'){
        $script:installs++
        if($script:failNext){$script:failNext=$false;$script:failCleanup=$script:failCleanupAfterInstall;throw $script:originalFailure}
        $script:seeded=Copy-TestValue $script:state
        Set-TestInstalled
    }else{$script:state=Copy-TestValue $script:seeded}
    return @{raw_before=$before;raw_after=(Copy-TestValue $script:state);exit_code=$ExpectedCode}
}
$failures=[Collections.Generic.List[Exception]]::new()
$results=Invoke-P4kxMsiRawPathCases $context $fixture $original $failures
Assert-Test ($results.Count -eq 8 -and $failures.Count -eq 0 -and $script:installs -eq 8) 'The eight original cases did not all run.'
Assert-Test (@($results | Where-Object outcome -CNE success).Count -eq 0) 'A valid pure raw scenario failed.'
& {
    function Start-P4kxMsiPhase($Context,$Name){$Context.events+="begin $Name";return $Name}
    function Stop-P4kxMsiPhase($Context,$Token,$Failure){
        $Context.events+=if($Failure){"error $Token"}else{"end $Token"}
    }
    $traced=$context.Clone()
    $trace=@{events=@()}
    $traced.path_diagnostics=$trace
    $null=Invoke-P4kxMsiRawPathCases $traced $fixture $original $failures
    $expected=@(foreach($case in Get-P4kxPathFixtureCases){
        $phase='raw/'+$case.name.Replace('_','-')
        "begin $phase"
        'begin path-client/install'
        "invoke /i $($case.name)-install.log"
        'end path-client/install'
        'begin path-client/uninstall'
        "invoke /x $($case.name)-uninstall.log"
        'end path-client/uninstall'
        "end $phase"
    })
    Assert-Test ($failures.Count -eq 0 -and ($trace.events -join ',') -ceq ($expected -join ',')) 'PATH scopes must identify the exact live client log.'

    $trace.events=@()
    $script:failNext=$true
    $caught=$null
    try{Invoke-P4kxRawPathClient $traced $fixture 'absent' install | Out-Null}catch{$caught=$_.Exception}
    Assert-Test ([object]::ReferenceEquals($caught,$script:originalFailure)) 'The client phase replaced an installation failure.'
    Assert-Test (($trace.events -join ',') -ceq 'begin path-client/install,invoke /i absent-install.log,error path-client/install') 'A failed PATH client must close before cleanup.'
}
$script:failNext=$true;$script:installs=0;$failures.Clear()
$failedResults=Invoke-P4kxMsiRawPathCases $context $fixture $original $failures
Assert-Test ($failedResults.Count -eq 8 -and $script:installs -eq 8 -and $failures.Count -eq 1) 'One case failure prevented the remaining owned cases.'
Assert-Test ([object]::ReferenceEquals($failures[0],$script:originalFailure)) 'Run-all replaced the original exception.'
$script:failNext=$true;$script:failCleanupAfterInstall=$true;$script:installs=0;$failures.Clear();$caught=$null
try{Invoke-P4kxMsiRawPathCases $context $fixture $original $failures | Out-Null}catch{$caught=$_.Exception}
Assert-Test ($caught -is [AggregateException] -and $script:installs -eq 1 -and [object]::ReferenceEquals($caught.InnerExceptions[0],$script:originalFailure)) 'Unresolved ownership allowed another installer write or replaced its original failure.'
$script:failCleanup=$false;$script:failCleanupAfterInstall=$false
$fixture.interrupted=$true;$blocked=$false
try{Restore-P4kxMsiVerificationBaseline $context $fixture $original | Out-Null}catch{$blocked=$true}
Assert-Test $blocked 'An interrupted MSI transaction allowed a fixture reset.'
$fixture.interrupted=$false
$script:state=Copy-TestValue $original
& {
    $probe = $context.Clone()
    $probe.helper_sha256 = 'a' * 64
    function Get-FileHash { return @{Hash=$probe.helper_sha256} }
    function Invoke-P4kxPortalProcess { return @{exit_code=$status} }
    foreach ($status in 0, 0x20000000, 0x3fffffff, 0x60000001, 0x60000004, 0x60000101, 0x60000107) {
        $observed = Invoke-P4kxMsiPathHelper $probe @('notify') $fixture 6>$null
        Assert-Test ($observed -ceq $status) 'A notification result was discarded.'
    }
    foreach ($status in $null, '0', $true, -1, 1, 0x40000001, 0x50000001, 0x60000005, 0x60000100, 0x60000108) {
        $rejected = $false
        try { Invoke-P4kxMsiPathHelper $probe @('notify') $fixture | Out-Null }
        catch { $rejected = $_.Exception.Message -cmatch 'MSI notification status' }
        Assert-Test $rejected 'An unknown notification status was accepted.'
    }
    $status = 0x60000101
    foreach ($command in 'apply', 'commit', 'rollback', 'reserve') {
        $rejected = $false
        try { Invoke-P4kxMsiPathHelper $probe @($command) $fixture | Out-Null }
        catch { $rejected = $_.Exception.Message -ceq 'Native PATH helper probe failed.' }
        Assert-Test $rejected 'A checked PATH command accepted a delivery failure.'
    }
}
function Invoke-P4kxMsiPathHelper($Context,$Arguments){
    switch($Arguments[0]){
        reserve {
            Assert-Test ($Arguments.Count -eq 3) 'Early helper reserve received costing-dependent arguments.'
            $script:state.core.reservation_phase='neutral'
            $script:state.core.reserved_binding='v1|4|'+('1'*32)+'|'+('2'*32)+'|'+('3'*64)
        }
        seal {
            Assert-Test ($Arguments.Count -eq 7 -and $Arguments[4] -ceq $script:state.core.reserved_binding -and $Arguments[6] -ceq 'C:\P4KX\.') 'Seal did not reuse the captured binding and exact resolved folder.'
            $script:state.core.reservation_phase='sealed'
        }
        prepare {$script:state.core.reservation_phase=$null;$script:state.core.journal_binding=$Arguments[3];$script:state.core.reserved_binding=$null;$script:state.core.phase='prepared'}
        apply {Set-TestInstalled;$script:state.core.phase='applied'}
        rollback {
            $script:state.image.path=@{registry_type=2;bytes_hex=[Convert]::ToHexString([Text.Encoding]::Unicode.GetBytes('C:\P4kxSynthetic\external;C:\P4kxSynthetic\base'+[char]0)).ToLowerInvariant()}
            $script:state.core.owner=$null;$script:state.core.phase='rolledBack'
        }
        notify {
            Assert-Test ($Arguments.Count -eq 1 -and (Test-P4kxRawMsiValueEqual $original.image.path $script:state.image.path)) 'Notify must run without arguments after fixture reset.'
            return 0x60000101
        }
        default {throw 'Unexpected native-helper operation in pure mock.'}
    }
}
$adapter=Invoke-P4kxMsiForeignEditProbe $context $fixture $original
Assert-Test ($adapter.outcome -ceq 'success' -and $adapter.notification_exit_code -eq 0x60000101) 'The narrow external-edit/rollback mock failed.'
$report=@{schema=1;scope='native-synthetic';target='x86_64-pc-windows-msvc';revision=$revision;run=$FixtureRunId;attempt=$FixtureAttempt;raw_root='C:\runner\raw';
    msi_sha256=$msiHash;helper_sha256=('b'*64);fixture_sha256=('c'*64);folder=$context.folder;msi_identity=$metadata;raw_cases=$results;adapter=$adapter;legacy=@{calibration='success';upgrade='success'}}
$report.lifecycle_steps=@(foreach($pair in @{install=0;'feature-noop'=0;'rollback-disabled'=1603;repair=0;rollback=1603;upgrade=0;'downgrade-blocked'=1603;uninstall=0;'wrong-cpu-rejected'=1633}.GetEnumerator()){
    @{name=$pair.Key;exit_code=$pair.Value;before=$original;after=$original}
})
foreach($step in $report.lifecycle_steps | Where-Object name -CIn @('feature-noop','rollback-disabled')){
    $step.after=Copy-TestValue $original
    $step.after.core.cancelled_binding='v1|4|'+('1'*32)+'|'+('2'*32)+'|'+('3'*64)
}
$platform=@{target=$report.target;arch='amd64'}
Assert-P4kxMsiPathVerification $report $platform $report.revision $report.msi_sha256
$checks++
$serialized=@{installer=@{path_contract=$report}} | ConvertTo-Json -Depth 12 | ConvertFrom-Json
Assert-P4kxMsiPathVerification $serialized.installer.path_contract $platform $report.revision $report.msi_sha256
$checks++
$arm=Copy-TestValue $report
$arm.target='aarch64-pc-windows-msvc';$arm.legacy=$null
$arm.lifecycle_steps=@($arm.lifecycle_steps | Where-Object name -CNE wrong-cpu-rejected)
foreach($name in @('amd64-compatibility-install','same-version-native-replacement','same-version-amd64-replacement','replacement-uninstall')){
    $arm.lifecycle_steps+=@(@{name=$name;exit_code=0;before=(Copy-TestValue $original);after=(Copy-TestValue $original)})
}
function Set-TestArm($Value){
    if($Value -is [Collections.IDictionary]){
        if($Value.Contains('process_arch')){$Value.process_arch='aarch64'}
        foreach($child in @($Value.Values)){Set-TestArm $child}
    }elseif($Value -is [array]){foreach($child in $Value){Set-TestArm $child}}
}
Set-TestArm $arm
Assert-P4kxMsiPathVerification $arm @{target=$arm.target;arch='arm64'} $report.revision $report.msi_sha256
$checks++
function New-TestSplitReport($Combined,$Row) {
    $shared=Get-P4kxMsiCommonIdentity $Combined
    $shared.schema=2
    $shared.attempt=$Combined.attempt
    $shared.raw_root=$Combined.raw_root
    $shared.folder=$Combined.folder
    $shared.baseline=$Combined.lifecycle_steps[0].before
    $shared.final_reset=@{fixture_only=$true;before=$shared.baseline;after=$shared.baseline}
    $product=Copy-TestValue $shared
    $product.scenario='Product'
    $product.legacy=$null
    $product.lifecycle_reset=Copy-TestValue $shared.final_reset
    $order=@('install','feature-noop','rollback-disabled','repair','rollback','upgrade','downgrade-blocked','uninstall')
    $steps=@()
    if($Row.arch -ceq 'amd64'){
        $product.legacy=@{calibration='success';upgrade='success';before=$shared.baseline;observed_cleanup_rest=$shared.baseline;after=$shared.baseline;prior_mutation=$false}
        foreach($name in @('legacy-calibration-install','legacy-calibration-uninstall','previous-install','rename-upgrade','historical-uninstall')){
            $steps+=@{name=$name;exit_code=0;before=$shared.baseline;after=$shared.baseline}
        }
        $order+='wrong-cpu-rejected'
    }else{
        $order+=@('amd64-compatibility-install','same-version-native-replacement','same-version-amd64-replacement','replacement-uninstall')
    }
    foreach($name in $order){$steps+=@($Combined.lifecycle_steps | Where-Object name -CEQ $name)}
    $product.lifecycle_steps=Copy-TestValue $steps
    $path=Copy-TestValue $shared
    $path.scenario='Path'
    $path.raw_cases=$Combined.raw_cases
    $path.adapter=$Combined.adapter
    return Join-P4kxMsiPathVerification $product $path $Row $revision $msiHash
}

$armPlatform=@{target=$arm.target;arch='arm64'}
if($PSCmdlet.ParameterSetName -ceq 'Fixture'){
    if($FixtureTarget -ceq $report.target){$selected=$report;$row=$platform}
    else{$selected=$arm;$row=$armPlatform}
    if($Split){return New-TestSplitReport $selected $row}
    return $selected
}

function Set-TestSource($Value){
    if($Value -is [Collections.IDictionary]){
        if($Value.Contains('root')){$Value.root='D:\path-host\raw';$Value.attempt='2'}
        foreach($child in @($Value.Values)){Set-TestSource $child}
    }elseif($Value -is [array]){foreach($child in $Value){Set-TestSource $child}}
}
foreach($combined in @($report,$arm)){
    $row=if($combined.target -ceq $report.target){$platform}else{$armPlatform}
    $joined=Copy-TestValue (New-TestSplitReport $combined $row)
    $joined.path.raw_root='D:\path-host\raw'
    $joined.path.attempt='2'
    Set-TestSource $joined.path
    $json=$joined | ConvertTo-Json -Depth 12 -WarningAction Stop
    foreach($asDictionary in @($true,$false)){
        $wire=ConvertFrom-Json $json -AsHashtable:$asDictionary
        Assert-P4kxMsiPathVerification $wire $row $revision $msiHash
        $checks++
    }
    foreach($change in @(
        {$bad.Remove('path')},
        {$bad.product.scenario='Path'},
        {$bad.path=$bad.product},
        {$bad.path.legacy=$null},
        {$bad.path.raw_cases[0].before.root=$bad.product.raw_root},
        {$bad.product.baseline.attempt=$bad.path.attempt},
        {$bad.product.lifecycle_steps=@($bad.product.lifecycle_steps[1..($bad.product.lifecycle_steps.Count-1)])},
        {[array]::Reverse($bad.product.lifecycle_steps)},
        {$bad.product.lifecycle_reset.fixture_only=$false},
        {$bad.product.final_reset.after.image.keys.environment=$false},
        {$bad.path.final_reset.after.image.path.bytes_hex='0000'},
        {$bad.path.raw_cases[0].fixture_reset.after.image.path=$null},
        {$bad.path.adapter.fixture_reset.after.image.state=@{registry_type=1;bytes_hex='0000'}},
        {$bad.path.adapter.Remove('notification_exit_code')},
        {$bad.path.adapter.notification_exit_code=1},
        {$bad.path.adapter.notification_exit_code='0'},
        {$bad.path.helper_sha256=('e'*64)},
        {$bad.product.fixture_sha256=('f'*64)},
        {$bad.run='99'},
        {$bad.schema=3},
        {$bad.msi_identity.package='33333333-3333-3333-3333-333333333333'}
    )){
        $bad=Copy-TestValue $joined
        & $change
        $wire=$bad | ConvertTo-Json -Depth 12 -WarningAction Stop | ConvertFrom-Json
        $rejected=$false
        try{Assert-P4kxMsiPathVerification $wire $row $revision $msiHash}catch{$rejected=$true}
        Assert-Test $rejected "Accepted invalid split evidence $change"
    }
    $rejected=$false
    try{Join-P4kxMsiPathVerification $joined.path $joined.product $row $revision $msiHash | Out-Null}catch{$rejected=$true}
    Assert-Test $rejected 'The join accepted switched scenario roles.'
}
foreach($mutation in @('seed','active-type','case-missing','case-duplicate','action-missing','exit-code','revision','adapter','foreign-bytes','cleanup','noop-fence','noop-receipt','disabled-owner','downgrade-binding')){
    $bad=Copy-TestValue $report
    switch($mutation){
        seed {$bad.raw_cases[0].before.image.path.bytes_hex='0000'}
        'active-type' {$bad.raw_cases[0].installed.image.path.registry_type=1}
        'case-missing' {$bad.raw_cases=@($bad.raw_cases | Select-Object -Skip 1)}
        'case-duplicate' {$bad.raw_cases+=@($bad.raw_cases[0])}
        'action-missing' {$bad.lifecycle_steps=@($bad.lifecycle_steps | Where-Object name -CNE repair)}
        'exit-code' {$bad.lifecycle_steps[0].exit_code=37}
        revision {$bad.raw_cases[0].installed.revision=('2'*40)}
        adapter {$bad.adapter.outcome='skipped'}
        'foreign-bytes' {$bad.adapter.after.image.path.bytes_hex='0000'}
        cleanup {$bad.raw_cases[0].fixture_reset.fixture_only=$false}
        'noop-fence' {($bad.lifecycle_steps | Where-Object name -CEQ feature-noop).after.core.cancelled_binding=$null}
        'noop-receipt' {($bad.lifecycle_steps | Where-Object name -CEQ feature-noop).after.core.sequence='5'}
        'disabled-owner' {($bad.lifecycle_steps | Where-Object name -CEQ rollback-disabled).after.core.owner=@{product=('1'*32);package=('2'*32);claim='borrowed'}}
        'downgrade-binding' {($bad.lifecycle_steps | Where-Object name -CEQ downgrade-blocked).after=Copy-TestValue $original;($bad.lifecycle_steps | Where-Object name -CEQ downgrade-blocked).after.image.binding=@{registry_type=1;bytes_hex='0000'}}
    }
    $rejected=$false;try{Assert-P4kxMsiPathVerification $bad $platform $report.revision $report.msi_sha256}catch{$rejected=$true}
    Assert-Test $rejected 'A mutated or incomplete MSI PATH report was accepted.'
}
"Reduced MSI pure/mock checks passed: $checks; no COM, Registry, MSI, helper or notification execution."
& (Join-Path $PSScriptRoot 'test-msi-invocation-uncertainty.ps1')
