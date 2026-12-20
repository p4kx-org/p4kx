<#
.SYNOPSIS
Checks native-completion uncertainty using actual source functions and mocked adapters.
#>
[CmdletBinding()]
param(
    [string]$SourceDirectory=$PSScriptRoot,
    [ValidateSet('Red','Green')][string]$Expectation='Green',
    [string]$JournalDirectory=[IO.Path]::GetTempPath()
)
$ErrorActionPreference='Stop'
$script:checks=0;$script:defects=0
if($Expectation -ceq 'Green'){
    . (Join-Path $SourceDirectory 'msi-diagnostic-budget.ps1')
    . (Join-Path $SourceDirectory 'msi-diagnostic-phase.ps1')
}
$definitions=@{
    'msi-raw-fixture.ps1'=@('Assert-P4kxMsiMutationReady','New-P4kxRawMsiName','Invoke-P4kxRawMsiFixture','Assert-P4kxRawMsiEnvelope','Get-P4kxRawMsiImage','Test-P4kxRawMsiValueEqual','Set-P4kxRawMsiPath','Restore-P4kxRawMsiImage')
    'msi-path-verification.ps1'=@('ConvertTo-P4kxRawPathFixture','Restore-P4kxMsiVerificationBaseline','Invoke-P4kxMsiRawPathCases','Invoke-P4kxMsiPathHelper','Invoke-P4kxMsiForeignEditProbe')
    'msi-installation.ps1'=@('Invoke-P4kxMsiexec')
}
if($Expectation -ceq 'Green'){
    $definitions['msi-installation.ps1']+='Start-P4kxMsiInvocationPhase'
}
foreach($file in $definitions.Keys){
    $tokens=$null;$errors=$null
    $ast=[Management.Automation.Language.Parser]::ParseFile((Join-Path $SourceDirectory $file),[ref]$tokens,[ref]$errors)
    if($errors.Count -ne 0){throw 'Actual candidate source has parse errors.'}
    foreach($name in $definitions[$file]){
        $found=@($ast.FindAll({param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -ceq $name},$true))
        if($found.Count -eq 0 -and $name -ceq 'Assert-P4kxMsiMutationReady' -and $Expectation -ceq 'Red'){continue}
        if($found.Count -ne 1){throw "Expected one actual source function: $name"}
        . ([ScriptBlock]::Create($found[0].Extent.Text))
    }
}

function Copy-TestValue($Value){return $Value | ConvertTo-Json -Depth 12 | ConvertFrom-Json -AsHashtable}
function Assert-Test([bool]$Value,[string]$Message){if(-not $Value){throw $Message};$script:checks++}
function Test-ContainsIdentity($Failure,$Expected){
    if([object]::ReferenceEquals($Failure,$Expected)){return $true}
    if($Failure -is [AggregateException]){foreach($inner in $Failure.InnerExceptions){if(Test-ContainsIdentity $inner $Expected){return $true}}}
    elseif($null -ne $Failure.InnerException){return Test-ContainsIdentity $Failure.InnerException $Expected}
    return $false
}
function Reset-Test([string]$Role,[string]$Phase,[string]$Mode='unknown'){
    $script:faultRole=$Role;$script:faultPhase=$Phase;$script:mode=$Mode;$script:fired=$false;$script:unknown=$false
    $script:commands=[Collections.Generic.List[object]]::new();$script:after=[Collections.Generic.List[string]]::new()
    $script:inputs=@{};$script:outputs=@{};$script:seed=$null;$script:waits=0;$script:kills=0;$script:disposed=0;$script:starts=0;$script:jsonWrites=0;$script:rawBudget=$null
    $script:waitMilliseconds=[Collections.Generic.List[int]]::new()
    $script:original=[AggregateException]::new('Synthetic native completion is unproven.',[Exception[]]@([InvalidOperationException]::new('Synthetic teardown failed.')))
    $script:disposeFailure=[IO.IOException]::new('Synthetic disposal failure.')
    $script:binding='v1|4|'+('1'*32)+'|'+('2'*32)+'|'+('3'*64)
    $script:state=@{schema=1;role='disposable-ci-registry-fixture';revision=('1'*40);run='12';attempt='3';process_arch='x86_64';root='C:\runner\raw';
        image=@{path=@{registry_type=2;bytes_hex='41000000'};state=$null;sequence=$null;binding=$null;keys=@{environment=$true;installer=$false;ownership=$false;invocation=$false}};
        core=@{status='valid';phase='committed';owner=$null;reserved_binding=$null;journal_binding=$null}}
    $script:originalImage=Copy-TestValue $script:state
    $script:fixture=@{interrupted=$false;executable='fixture';sha256=('a'*64);root='C:\runner\raw';counter=0;revision=('1'*40);run='12';attempt='3';arch='x86_64';
        worker_deadline_utc=[DateTimeOffset]::UtcNow.AddMinutes(2).ToString('o')}
    $script:context=@{metadata=@{product='11111111-1111-1111-1111-111111111111';package='22222222-2222-2222-2222-222222222222'};
        msi='not-executed.msi';folder='C:\P4KX';upgrade='synthetic';shortcut='synthetic';logs='C:\runner';helper='helper';helper_sha256=('a'*64);helper_calls=0}
}
function Record-TestCommand([string]$Role,[string]$Phase){
    $script:commands.Add(@{role=$Role;phase=$Phase})
    if($script:unknown -and $Phase -cne 'capture'){$script:after.Add($Role+':'+$Phase)}
}
function Get-FileHash {param($LiteralPath,$Algorithm) return @{Hash=('a'*64)}}
function Get-Item {param($LiteralPath) return @{Length=128}}
function Test-Path {param($LiteralPath) return [IO.File]::Exists($LiteralPath)}
function Get-Content {param($LiteralPath,[switch]$Raw,$Tail) if(-not $script:outputs.ContainsKey($LiteralPath)){throw 'Unmocked file read.'};return $script:outputs[$LiteralPath]}
function Write-P4kxRawMsiJson {param($Path,$Value) $script:jsonWrites++;$script:inputs[$Path]=Copy-TestValue $Value}
function Assert-P4kxInstallationOwnershipAbsent {}
function Assert-P4kxLegacyOwnershipAbsent {}
function Assert-P4kxInstalledProduct {}
function Assert-P4kxRawMsiInstalled {}
function Assert-P4kxRawMsiPathEqual {}
function Get-P4kxInstalledProducts {return @()}
function Get-P4kxUserPathState {return @{exists=$false}}
function Write-P4kxPathTransition {
    if($script:faultPhase -ceq 'post-capture'){throw $script:original}
}
function New-P4kxMsiexecStartInfo {param($Arguments,$Log,[switch]$PackageUI) return @{arguments=$Arguments;log=$Log}}
function Get-P4kxPathFixtureCases {return @(@{name='first';state=@{exists=$false}},@{name='second';state=@{exists=$false}},@{name='third';state=@{exists=$false}})}
function New-Object {throw 'NATIVE SENTINEL: COM construction is forbidden.'}
function Set-TestInstalled {
    $script:seed=Copy-TestValue $script:state.image.path
    $prefix=[Convert]::ToHexString([Text.Encoding]::Unicode.GetBytes('C:\P4KX\;')).ToLowerInvariant()
    $script:state.image.path=@{registry_type=2;bytes_hex=$prefix+$script:seed.bytes_hex}
    $script:state.core.owner=@{product=('1'*32);package=('2'*32);claim='inserted'};$script:state.core.phase='applied'
}
function Invoke-P4kxPortalProcess {
    param($Executable,$Arguments,$Directory,$Name,$Environment,$Milliseconds,$CleanupMilliseconds)
    if($Executable -cnotin @('helper','fixture')){throw 'NATIVE SENTINEL: unexpected executable.'}
    if($Executable -ceq 'fixture'){
        Assert-Test ($Environment.MSI_PATH_GUARD_NATIVE_REGISTRY_FIXTURE -ceq 'msi-path-guard:12:3') 'Fixture acknowledgement does not match the run and attempt.'
        $script:rawBudget=@{capture_ms=$Milliseconds;cleanup_ms=$CleanupMilliseconds}
    }
    $phase=$Arguments[0];Record-TestCommand $Executable $phase
    if(-not $script:fired -and $Executable -ceq $script:faultRole -and $phase -ceq $script:faultPhase){
        $script:fired=$true
        if($script:mode -ceq 'exit37'){return @{exit_code=37}}
        $script:unknown=$true;throw $script:original
    }
    if($Executable -ceq 'helper'){
        switch -CaseSensitive ($phase){
            reserve {$script:state.core.reserved_binding=$script:binding;$script:state.core.reservation_phase='neutral'}
            seal {$script:state.core.reservation_phase='sealed'}
            prepare {$script:state.core.reserved_binding=$null;$script:state.core.journal_binding=$script:binding;$script:state.core.phase='prepared'}
            apply {Set-TestInstalled}
            rollback {
                $prefix=[Convert]::ToHexString([Text.Encoding]::Unicode.GetBytes('C:\P4kxSynthetic\external;')).ToLowerInvariant()
                $tail=if($null -ne $script:seed){$script:seed.bytes_hex}else{$script:state.image.path.bytes_hex}
                $script:state.image.path=@{registry_type=2;bytes_hex=$prefix+$tail};$script:state.core.owner=$null
                $script:state.core.reserved_binding=$null;$script:state.core.phase='rolledBack'
            }
            default {throw 'NATIVE SENTINEL: unexpected helper command.'}
        }
    }else{
        switch -CaseSensitive ($phase){
            capture {
                if ($script:faultPhase -ceq 'budget-before-launch') {
                    $script:fixture.worker_deadline_utc = [DateTimeOffset]::UtcNow.AddSeconds(12).ToString('o')
                }
            }
            'seed-path' {$script:state.image.path=Copy-TestValue $script:inputs[(Join-Path $Directory $Arguments[3])].path}
            restore {$script:state=Copy-TestValue $script:inputs[(Join-Path $Directory $Arguments[3])]}
            default {throw 'NATIVE SENTINEL: unexpected fixture command.'}
        }
        $script:outputs[(Join-Path $Directory $Arguments[-1])]=$script:state | ConvertTo-Json -Depth 12
    }
    return @{exit_code=0}
}
function Send-P4kxMsiSyncMarker($Trace,$Phase,$Status,[int]$ClientPid) {
    $Trace.seen.Add("$Phase/$Status/$ClientPid")
    if ($Trace.refuse -ceq "$Phase/$Status") { throw $Trace.failure }
}

function Test-SyncClientOwnership($Directory,$Target) {
    foreach ($scope in 'feature-noop','upgrade') {
        foreach ($case in 'confirmed','refuse-launch','refuse-wait','wait-and-marker-fail') {
            $nativeFault=if($case -ceq 'wait-and-marker-fail'){'wait'}else{'none'}
            Reset-Test msi $nativeFault
            $trace=@{seen=[Collections.Generic.List[string]]::new();failure=[IO.IOException]::new('Synthetic provider refused the marker.')
                refuse=$(if($case -ceq 'refuse-launch'){"$scope-client/begin"}elseif($case -ne 'confirmed'){"$scope-wait/begin"}else{''})}
            $diagnostics=New-P4kxMsiPhaseContext $Directory $Target
            $diagnostics.sync_trace=$trace
            $phase=Start-P4kxMsiPhase $diagnostics "lifecycle/$scope"
            $caught=$null
            try { Invoke-P4kxMsiexec @('/i','not-executed') 'not-written.log' -RawFixture $script:fixture -Diagnostics $diagnostics | Out-Null }
            catch { $caught=$_.Exception }
            Stop-P4kxMsiPhase $diagnostics $phase -Failure $caught
            [IO.File]::Delete($diagnostics.journal)
            if ($case -ceq 'confirmed') {
                $expected=@("$scope-client/begin/0","$scope-wait/begin/4268","$scope-wait/end/4268","$scope-client/end/0")
                Assert-Test ($null -eq $caught -and ($trace.seen -join ',') -ceq ($expected -join ',')) 'Confirmed marker sequence or native client PID changed.'
            } else {
                Assert-Test (Test-ContainsIdentity $caught $trace.failure) 'The marker failure was lost.'
            }
            $launched=if($case -ceq 'refuse-launch'){0}else{1}
            Assert-Test ($script:starts -eq $launched -and $script:waits -eq $launched -and $script:disposed -eq $launched) 'Unconfirmed launch or missing ownership of an already started client.'
            Assert-Test ($script:fixture.interrupted -eq ($nativeFault -ceq 'wait')) 'Marker failure changed the native completion uncertainty latch.'
            if ($nativeFault -ceq 'wait') { Assert-Test (Test-ContainsIdentity $caught $script:original) 'Marker failure shadowed native wait failure.' }
        }
    }
}

function Start-P4kxMsiProcess {
    param($StartInfo)
    $script:starts++;Record-TestCommand msi start
    if($script:faultPhase -ceq 'start'){$script:unknown=$true;throw $script:original}
    $process=[pscustomobject]@{Id=4268; StartTime=[DateTime]::UtcNow.AddMilliseconds(-1); ExitCode=$(if($script:mode -ceq 'exit37'){37}else{0})}
    $process | Add-Member ScriptMethod WaitForExit {
        param($Milliseconds)
        $script:waits++
        $script:waitMilliseconds.Add($Milliseconds)
        if($script:faultPhase -ceq 'wait'){$script:unknown=$true;throw $script:original}
        if($script:faultPhase -cin @('timeout','terminate') -and $script:waits -eq 1){return $false}
        return $true
    }
    $process | Add-Member ScriptMethod Kill {
        param($Tree)
        $script:kills++
        if ($script:faultPhase -ceq 'terminate') { throw $script:original }
    }
    $process | Add-Member ScriptMethod Dispose {$script:disposed++;if($script:mode -ceq 'dispose-error'){throw $script:disposeFailure}}
    return $process
}
if($Expectation -ceq 'Red'){
    function Invoke-P4kxMsiexec {Record-TestCommand msi forbidden;throw 'NATIVE SENTINEL: the frozen static MSI process adapter is not executed.'}
}

function Assert-UnknownOutcome($Caught,[string]$Label){
    Assert-Test (Test-ContainsIdentity $Caught $script:original) "$Label replaced the original aggregate error identity."
    if($Expectation -ceq 'Red'){
        if($script:after.Count -ne 0 -or -not $script:fixture.interrupted){$script:defects++;Write-Output "RED $Label`: interrupted=$($script:fixture.interrupted), later=$($script:after -join ',')"}
        else{throw "$Label unexpectedly reproduced no defect in the frozen source."}
    }else{
        Assert-Test ($script:fixture.interrupted -and $script:after.Count -eq 0) "$Label allowed another mutation after unproven completion."
    }
}
foreach($phase in @('reserve','seal','prepare','apply','rollback')){
    Reset-Test helper $phase
    $caught=$null;try{Invoke-P4kxMsiForeignEditProbe $script:context $script:fixture $script:originalImage|Out-Null}catch{$caught=$_.Exception}
    Assert-UnknownOutcome $caught "helper-$phase"
}
foreach($phase in @('capture','seed-path','restore')){
    Reset-Test fixture $phase
    $caught=$null;try{Invoke-P4kxMsiForeignEditProbe $script:context $script:fixture $script:originalImage|Out-Null}catch{$caught=$_.Exception}
    if($phase -ceq 'restore'){
        $later=$null;try{Invoke-P4kxMsiRawPathCases $script:context $script:fixture $script:originalImage ([Collections.Generic.List[Exception]]::new())|Out-Null}catch{$later=$_.Exception}
    }
    Assert-UnknownOutcome $caught "fixture-$phase"
}
Reset-Test fixture seed-path
$failures=[Collections.Generic.List[Exception]]::new();$caught=$null
try{Invoke-P4kxMsiRawPathCases $script:context $script:fixture $script:originalImage $failures|Out-Null}catch{$caught=$_.Exception}
if($Expectation -ceq 'Red'){
    Assert-Test ($failures.Count -gt 0 -and (Test-ContainsIdentity $failures[0] $script:original)) 'The raw-case primary aggregate disappeared.'
    Assert-Test (@($script:commands | Where-Object {$_.role -ceq 'fixture' -and $_.phase -ceq 'seed-path'}).Count -gt 1) 'The expected next-case defect did not reproduce.'
    $script:defects++;Write-Output 'RED raw-next-case: later cases mutated after fixture uncertainty.'
}else{
    Assert-UnknownOutcome $caught raw-next-case
    Assert-Test (@($script:commands | Where-Object {$_.role -ceq 'fixture' -and $_.phase -ceq 'seed-path'}).Count -eq 1) 'Another raw case seeded Registry inputs.'
}

if($Expectation -ceq 'Green'){
    Reset-Test none none
    Get-P4kxRawMsiImage $script:fixture | Out-Null
    Assert-Test ($script:rawBudget.capture_ms -gt 5000 -and $script:rawBudget.capture_ms -le 110000 -and $script:rawBudget.cleanup_ms -eq 5000) 'The raw fixture process did not receive the bounded worker remainder.'
    $script:fixture.worker_deadline_utc=[DateTimeOffset]::UtcNow.AddSeconds(-1).ToString('o')
    $invocations=$script:commands.Count
    $counter=$script:fixture.counter
    $caught=$null
    try{Invoke-P4kxRawMsiFixture $script:fixture restore | Out-Null}catch{$caught=$_.Exception}
    Assert-Test ($null -ne $caught -and $script:commands.Count -eq $invocations -and $script:fixture.counter -eq $counter) 'Expired raw fixture invocation advanced or started a process.'
    Assert-Test (-not $script:fixture.interrupted) 'An expired invocation that did not start fabricated uncertain native completion.'
    foreach($role in @('helper','fixture')){
        $phase=if($role -ceq 'helper'){'apply'}else{'seed-path'}
        Reset-Test $role $phase exit37
        $caught=$null;try{Invoke-P4kxMsiForeignEditProbe $script:context $script:fixture $script:originalImage|Out-Null}catch{$caught=$_.Exception}
        Assert-Test ($null -ne $caught -and $caught.Data['result'].exit_code -eq 37) 'The actual nonzero completed exit code was lost.'
        Assert-Test (-not $script:fixture.interrupted) 'A proven completed nonzero exit was treated as an unknown process.'
        Assert-Test (@($script:commands | Where-Object {$_.role -ceq 'fixture' -and $_.phase -ceq 'restore'}).Count -eq 1) 'Completed failures no longer allow owned fixture restoration.'
    }
    foreach($phase in @('start','wait')){
        Reset-Test msi $phase
        $caught=$null;try{Invoke-P4kxMsiexec @('/i','not-executed') 'not-written.log' -RawFixture $script:fixture|Out-Null}catch{$caught=$_.Exception}
        Assert-UnknownOutcome $caught "msi-$phase"
        $before=$script:jsonWrites
        $blocked=$null;try{Set-P4kxRawMsiPath $script:fixture $script:state $null|Out-Null}catch{$blocked=$_.Exception}
        Assert-Test ($null -ne $blocked -and $script:jsonWrites -eq $before -and $script:after.Count -eq 0) 'MSI uncertainty allowed fixture mutation or input publication.'
    }
    Reset-Test none none
    $script:fixture.worker_deadline_utc = [DateTimeOffset]::UtcNow.AddSeconds(24).ToString('o')
    Invoke-P4kxMsiexec @('/i','not-executed') 'not-written.log' -RawFixture $script:fixture | Out-Null
    Assert-Test ($script:starts -eq 1 -and $script:waitMilliseconds.Count -eq 1 -and
        $script:waitMilliseconds[0] -gt 0 -and $script:waitMilliseconds[0] -le 9000) 'The MSI wait must fit the remaining worker budget and leave time for post-capture.'
    Reset-Test fixture budget-before-launch
    $caught = $null
    try {
        Invoke-P4kxMsiexec @('/i','not-executed') 'not-written.log' -RawFixture $script:fixture | Out-Null
    } catch { $caught = $_.Exception }
    Assert-Test ($null -ne $caught -and $script:starts -eq 0 -and -not $script:fixture.interrupted) 'Pre-launch deadline refusal must neither start MSI nor latch uncertain native completion.'
    Reset-Test msi completed exit37
    $caught=$null;try{Invoke-P4kxMsiexec @('/i','not-executed') 'not-written.log' -RawFixture $script:fixture|Out-Null}catch{$caught=$_.Exception}
    Assert-Test ($null -ne $caught -and $caught.Message -match 'MSI exited 37, expected 0' -and -not $script:fixture.interrupted) 'A completed MSI failure lost its code or unnecessarily blocked recovery.'
    Reset-Test helper apply
    try{Invoke-P4kxMsiForeignEditProbe $script:context $script:fixture $script:originalImage|Out-Null}catch{$caught=$_.Exception}
    Get-P4kxRawMsiImage $script:fixture|Out-Null
    Assert-Test ($script:fixture.interrupted -and $script:after.Count -eq 0) 'Read-only observation cleared the uncertainty latch.'
    Reset-Test msi timeout
    $caught=$null;try{Invoke-P4kxMsiexec @('/i','not-executed') 'not-written.log' -RawFixture $script:fixture|Out-Null}catch{$caught=$_.Exception}
    Assert-Test ($null -ne $caught -and $script:kills -eq 1 -and $script:waits -eq 2 -and $script:fixture.interrupted) 'A returned Kill and later wait erased the timeout uncertainty.'
    Reset-Test msi wait dispose-error
    $caught=$null;try{Invoke-P4kxMsiexec @('/i','not-executed') 'not-written.log' -RawFixture $script:fixture|Out-Null}catch{$caught=$_.Exception}
    Assert-Test (Test-ContainsIdentity $caught $script:original) 'Disposal hid the original incomplete-process aggregate.'
    Assert-Test ($script:fixture.interrupted -and $script:disposed -eq 1) 'Disposal skipped the uncertainty latch or ran twice.'
}
if($Expectation -ceq 'Green'){
    $target=if([Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture -eq 'Arm64'){'aarch64-pc-windows-msvc'}else{'x86_64-pc-windows-msvc'}
    $casePrefix=@('pre-capture:begin','pre-capture:end')
    $launched=$casePrefix+@('start:begin','start:end')
    $exited=$launched+@('wait:begin','wait:end')
    $cases=@(
        @{role='fixture'; fault='capture'; started=0; interrupted=$true; events=@('pre-capture:begin','pre-capture:error')}
        @{role='fixture'; fault='budget-before-launch'; started=0; interrupted=$false; events=$casePrefix+@('start:begin','start:error')}
        @{role='msi'; fault='start'; started=1; interrupted=$true; events=$casePrefix+@('start:begin','start:error')}
        @{role='msi'; fault='timeout'; started=1; interrupted=$true; events=$launched+@('wait:begin','terminate:begin','terminate:end','wait:error')}
        @{role='msi'; fault='terminate'; started=1; interrupted=$true; events=$launched+@('wait:begin','terminate:begin','terminate:error','wait:error')}
        @{role='msi'; fault='post-capture'; started=1; interrupted=$false; events=$exited+@('post-capture:begin','post-capture:error')}
        @{role='msi'; fault='none'; started=1; interrupted=$false; events=$exited+@('post-capture:begin','post-capture:end')}
    )
    $directory=Join-Path $JournalDirectory ('p4kx-msi-invocation-'+[Guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($directory)
    try{
        foreach($case in $cases){
            Reset-Test $case.role $case.fault
            $diagnostics=New-P4kxMsiPhaseContext $directory $target
            $invocation=Start-P4kxMsiPhase $diagnostics 'lifecycle/install'
            $caught=$null
            try{
                Invoke-P4kxMsiexec @('/i','not-executed') 'not-written.log' -RawFixture $script:fixture -Diagnostics $diagnostics | Out-Null
            }catch{$caught=$_.Exception}
            Stop-P4kxMsiPhase $diagnostics $invocation -Failure $caught
            $events=[Collections.Generic.List[hashtable]]::new()
            $journal=Read-P4kxMsiPhaseJournal $diagnostics.journal -ObservedEvents $events
            $observed=@($events | Where-Object {$_.phase.StartsWith('msiexec/')} | ForEach-Object {$_.phase.Substring('msiexec/'.Length)+':'+$_.status})
            Assert-Test ($journal.complete -and $journal.active.Count -eq 0 -and ($observed -join ',') -ceq ($case.events -join ',')) "Incorrect invocation phase order for $($case.fault)."
            $wait = $events | Where-Object {$_.phase -ceq 'msiexec/wait' -and $_.status -ceq 'begin'}
            $stop = @($events | Where-Object {$_.phase -ceq 'msiexec/terminate'})
            Assert-Test (@($events | Where-Object {$_.phase.StartsWith('msiexec/') -and $_.phase -cne 'msiexec/terminate' -and $_.parent -ne $invocation.id}).Count -eq 0) 'Invocation phases lost the original lifecycle parent.'
            Assert-Test (@($stop | Where-Object {$_.parent -ne $wait.id}).Count -eq 0) 'Client termination lost its original wait parent.'
            if ($wait) {
                Assert-Test ($wait.native_client.pid -eq 4268 -and $wait.native_client.started_utc_ms -gt 0 -and $wait.native_client.started_utc_ms -le $wait.utc_ms) 'The durable wait entry lost its native client identity.'
                $returned = $events | Where-Object {$_.phase -ceq 'msiexec/wait' -and $_.status -ceq 'end'}
                if ($returned) { Assert-Test ($returned.native_client.exit_code -eq 0) 'The durable wait return lost the observed native exit code.' }
            }
            Assert-Test ($script:starts -eq $case.started -and $script:fixture.interrupted -eq $case.interrupted -and ($null -eq $caught) -eq ($case.fault -ceq 'none')) "Invocation phase capture changed process or recovery behavior for $($case.fault)."
            [IO.File]::Delete($diagnostics.journal)
        }
        Test-SyncClientOwnership $directory $target
    }finally{
        [IO.File]::Delete((Join-Path $directory 'phase-journal.jsonl'))
        [IO.Directory]::Delete($directory)
    }
}
if($Expectation -ceq 'Red'){Assert-Test ($script:defects -eq 8) 'Not all eight uncertain-completion defects reproduced.'}
"$Expectation checks passed: $script:checks; reproduced defects: $script:defects. Actual source functions, mocked processes, and synthetic phase journals only."
