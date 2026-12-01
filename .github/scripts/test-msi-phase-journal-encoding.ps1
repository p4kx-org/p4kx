param(
    [Parameter(Mandatory)][string]$Directory,
    [string]$SourceDirectory=$PSScriptRoot
)
$ErrorActionPreference='Stop'
. (Join-Path $SourceDirectory 'msi-observer-evidence.ps1')
. (Join-Path $SourceDirectory 'msi-snapshot-console.ps1')
if(Test-Path -LiteralPath $Directory){throw 'Journal encoding fixture directory must be new.'}
New-Item -ItemType Directory -Path $Directory -Force | Out-Null
$utf8=[Text.UTF8Encoding]::new($false,$true)
$target=if([Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture -eq 'Arm64'){'aarch64-pc-windows-msvc'}else{'x86_64-pc-windows-msvc'}

function Assert-JournalEncoding([bool]$Condition,[string]$Message) {
    if(-not $Condition){throw $Message}
}
function New-JournalEncodingFixture([string]$Name,[int]$Children) {
    $folder=Join-Path $Directory $Name
    New-Item -ItemType Directory -Path $folder | Out-Null
    $context=New-P4kxMsiPhaseContext $folder $target
    $console=[Console]::Out
    try{
        [Console]::SetOut([IO.TextWriter]::Null)
        $worker=Start-P4kxMsiPhase $context 'worker'
        for($index=0;$index -lt $Children;$index++){
            $child=Start-P4kxMsiPhase $context 'fixture/read'
            Stop-P4kxMsiPhase $context $child
        }
        Stop-P4kxMsiPhase $context $worker
    }finally{[Console]::SetOut($console)}
    return $context.journal
}
function Assert-JournalDecodeRejected([string]$Name,[byte[]]$Bytes) {
    $path=Join-Path $Directory ($Name+'.jsonl')
    [IO.File]::WriteAllBytes($path,$Bytes)
    $failure=$null
    try{Read-P4kxMsiPhaseJournal $path | Out-Null}catch{$failure=$_.Exception}
    Assert-JournalEncoding ($null -ne $failure -and $failure.GetBaseException() -is [Text.DecoderFallbackException]) ($Name+': actual journal reader must reject strict decoding, not promote another encoding or fail only JSON shape.')
}
$original=New-JournalEncodingFixture 'original' 1
$bytes=[IO.File]::ReadAllBytes($original)
$text=$utf8.GetString($bytes)
$baseline=Read-P4kxMsiPhaseJournal $original
Assert-JournalEncoding ($baseline.present -and $baseline.complete -and $baseline.events -eq 4 -and $baseline.active.Count -eq 0 -and $baseline.terminal -ceq 'end') 'Actual original writer did not produce its four closed UTF8 events.'
$failures=[Collections.Generic.List[Exception]]::new()
$cases=@(
    @{name='utf8-and-utf8-bom';action={
        $path=Join-Path $Directory 'utf8-bom.jsonl'
        [IO.File]::WriteAllBytes($path,([byte[]]@(0xEF,0xBB,0xBF)+$bytes))
        $actual=Read-P4kxMsiPhaseJournal $path
        Assert-JournalEncoding ($actual.complete -and $actual.events -eq 4 -and $actual.active.Count -eq 0 -and $actual.terminal -ceq 'end') 'Actual reader changed a genuine UTF8 BOM journal.'
    }},
    @{name='utf16-original-events';action={
        $encoded=[byte[]]([Text.Encoding]::Unicode.GetPreamble()+[Text.Encoding]::Unicode.GetBytes($text))
        Assert-JournalDecodeRejected 'utf16-original-events' $encoded
    }},
    @{name='invalid-utf8-tail';action={
        Assert-JournalDecodeRejected 'invalid-utf8-tail' ([byte[]]($bytes+[byte]0xFF))
    }},
    @{name='incomplete-line-and-missing';action={
        $path=Join-Path $Directory 'incomplete.jsonl'
        $lines=$text.Split([char]10)
        $prefix=$lines[0]+[char]10+$lines[1]+[char]10+'{"incomplete":'
        [IO.File]::WriteAllBytes($path,$utf8.GetBytes($prefix))
        $actual=Read-P4kxMsiPhaseJournal $path
        Assert-JournalEncoding ($actual.present -and -not $actual.complete -and $actual.events -eq 2 -and $actual.active.Count -eq 2 -and $actual.active -ccontains 'worker' -and $actual.active -ccontains 'fixture/read' -and $null -eq $actual.terminal) 'Incomplete trailing UTF8 changed the actual open-scope contract.'
        Assert-JournalEncoding ($actual.last_event.sequence -eq 2 -and $actual.last_event.phase -ceq 'fixture/read' -and
            $actual.last_event.status -ceq 'begin') 'The partial tail displaced the last complete event.'
        $missing=Read-P4kxMsiPhaseJournal (Join-Path $Directory 'missing.jsonl')
        Assert-JournalEncoding (-not $missing.present -and -not $missing.complete -and $missing.events -eq 0 -and
            $null -eq $missing.last_event) 'Missing journal changed its original observation.'
    }},
    @{name='passive-original-raw-checkpoint';action={
        $root=Join-Path $Directory 'passive-checkpoint'
        $diagnostics=Join-Path $root 'original/diagnostics'
        New-Item -ItemType Directory -Force -Path $diagnostics | Out-Null
        $context=New-P4kxMsiPhaseContext $diagnostics $target
        $worker=Start-P4kxMsiPhase $context 'worker'
        $capture=Start-P4kxMsiPhase $context 'preamble/original-raw'
        $before=Read-P4kxMsiOriginalBoundary $context.journal $target 'preamble/original-raw'
        Assert-JournalEncoding ($before.status -ceq 'notObserved') 'Opening the registry capture must not be counted as reaching its boundary.'
        Stop-P4kxMsiPhase $context $capture
        $prefix=[IO.File]::ReadAllText($context.journal,$utf8)
        [IO.File]::WriteAllText($context.journal,$prefix.TrimEnd([char]10),$utf8)
        $partial=Read-P4kxMsiOriginalBoundary $context.journal $target 'preamble/original-raw'
        Assert-JournalEncoding ($partial.status -ceq 'notObserved' -and -not $partial.journal.complete) 'An uncommitted last line must not prove the raw capture.'
        [IO.File]::WriteAllText($context.journal,$prefix,$utf8)
        $request=@{directory=$root;output_directory=(Join-Path $root 'original');target=$target;mode='Lifecycle'}
        $handle=@{request_sha256='synthetic-journal-fixture'}
        $state=@{state='running';lifetime_ended=$false}
        $writer=[IO.File]::Open($context.journal,[IO.FileMode]::Append,[IO.FileAccess]::Write,[IO.FileShare]::Read)
        try {
            $checkpoint=Save-P4kxMsiObserverCheckpoint $request $handle 2 $state -OriginalBoundary 'preamble/original-raw'
        } finally { $writer.Dispose() }
        Stop-P4kxMsiPhase $context $worker
        $actual=Read-P4kxDetachedReceipt (Join-Path $checkpoint 'checkpoint.json')
        Assert-JournalEncoding ($actual.original_raw_capture -ceq 'reached' -and $actual.journal.events -eq 3 -and
            $actual.journal.active -ccontains 'worker' -and $actual.completed_success -eq $false -and
            $actual.native_completion_unproven -eq $true -and $actual.mutation_authority -eq $false) 'The shared writer checkpoint must retain the copied boundary without claiming lifecycle proof.'
        $other=if($target -ceq 'x86_64-pc-windows-msvc'){'aarch64-pc-windows-msvc'}else{'x86_64-pc-windows-msvc'}
        $refused=$false
        try{Read-P4kxMsiOriginalBoundary (Join-Path $checkpoint 'phase-journal.jsonl') $other 'preamble/original-raw' | Out-Null}catch{$refused=$true}
        Assert-JournalEncoding $refused 'A foreign target must not prove the original capture boundary.'
    }},
    @{name='last-persisted-install-event';action={
        $root=Join-Path $Directory 'open-install'
        $originalDirectory=Join-Path $root 'original'
        $diagnostics=Join-Path $originalDirectory 'diagnostics'
        New-Item -ItemType Directory -Force -Path $diagnostics | Out-Null
        $context=New-P4kxMsiPhaseContext $diagnostics $target
        $worker=Start-P4kxMsiPhase $context 'worker'
        $installName=if($target -ceq 'x86_64-pc-windows-msvc'){'lifecycle/previous-install'}else{'lifecycle/install'}
        $install=Start-P4kxMsiPhase $context $installName
        $wait=Start-P4kxMsiPhase $context 'msiexec/wait'
        $request=@{directory=$root;output_directory=$originalDirectory;target=$target;mode='Lifecycle'}
        $handle=@{request_sha256='synthetic-open-install-journal-fixture'}
        $state=@{state='running';lifetime_ended=$false}
        $checkpoint=Save-P4kxMsiObserverCheckpoint $request $handle 3 $state -OriginalBoundary 'lifecycle/install'
        $approved=Read-P4kxDetachedReceipt (Join-Path $checkpoint 'checkpoint.json')
        $tail=$approved.journal.last_event
        $events=[Collections.Generic.List[hashtable]]::new()
        Read-P4kxMsiPhaseJournal (Join-Path $checkpoint 'phase-journal.jsonl') -ObservedEvents $events | Out-Null
        $written=$events[2]
        Assert-JournalEncoding ($tail -is [hashtable] -and $tail.Count -eq 7 -and $tail.sequence -eq 3 -and
            $tail.id -eq $wait.id -and $tail.parent -eq $install.id -and $tail.phase -ceq 'msiexec/wait' -and
            $tail.status -ceq 'begin' -and $tail.utc_ms -eq $written.utc_ms -and
            $tail.elapsed_ms -eq $written.elapsed_ms) 'The durable checkpoint lost the exact last observation.'
        Assert-JournalEncoding ($approved.original_install_phase -ceq 'notObserved' -and
            $approved.native_completion_unproven -eq $true -and $null -eq $approved.journal.terminal) 'The checkpoint must describe progress without granting a completion verdict.'
        Stop-P4kxMsiPhase $context $wait
        Stop-P4kxMsiPhase $context $install
        Stop-P4kxMsiPhase $context $worker
        $closed=Read-P4kxMsiPhaseJournal $context.journal
        Assert-JournalEncoding ($closed.last_event.sequence -eq 6 -and $closed.last_event.phase -ceq 'worker' -and
            $closed.last_event.status -ceq 'end' -and $tail.status -ceq 'begin') 'The old checkpoint must retain only its captured observation.'
    }},
    @{name='first-original-install-outcome';action={
        $firstPhases = @('lifecycle/install')
        if ($target -ceq 'x86_64-pc-windows-msvc') {
            $firstPhases += 'lifecycle/previous-install'
        }
        foreach ($firstPhase in $firstPhases) {
            $laterPhase = if ($firstPhase -ceq 'lifecycle/previous-install') {
                'lifecycle/rename-upgrade'
            } else {
                $firstPhase
            }
            foreach ($status in @('reached','failed')) {
                $root=Join-Path $Directory ([IO.Path]::GetFileName($firstPhase)+'-'+$status)
                $diagnostics=Join-Path $root 'original/diagnostics'
                New-Item -ItemType Directory -Force -Path $diagnostics | Out-Null
                $context=New-P4kxMsiPhaseContext $diagnostics $target
                $worker=Start-P4kxMsiPhase $context 'worker'
                $install=Start-P4kxMsiPhase $context $firstPhase
                $wait=Start-P4kxMsiPhase $context 'msiexec/wait'
                Stop-P4kxMsiPhase $context $wait
                $reported=Read-P4kxMsiOriginalBoundary $context.journal $target 'lifecycle/install'
                Assert-JournalEncoding ($reported.status -ceq 'notObserved' -and $reported.phase -ceq $firstPhase) 'A child wait ending identifies its parent phase without establishing the original install outcome.'
                $failure=if ($status -ceq 'failed') { [InvalidOperationException]::new('Synthetic first install failure') }
                Stop-P4kxMsiPhase $context $install -Failure $failure
                $later=Start-P4kxMsiPhase $context $laterPhase
                Stop-P4kxMsiPhase $context $later
                $request=@{directory=$root;output_directory=(Join-Path $root 'original');target=$target;mode='Lifecycle'}
                $handle=@{request_sha256='synthetic-install-journal-fixture'}
                $state=@{state='running';lifetime_ended=$false}
                $checkpoint=Save-P4kxMsiObserverCheckpoint $request $handle 3 $state -OriginalBoundary 'lifecycle/install'
                $actual=Read-P4kxDetachedReceipt (Join-Path $checkpoint 'checkpoint.json')
                Assert-JournalEncoding ($actual.original_install_phase -ceq $status -and $actual.journal.events -eq 7 -and
                    $actual.journal.active -ccontains 'worker' -and $actual.completed_success -eq $false -and
                    $actual.native_completion_unproven -eq $true -and $actual.mutation_authority -eq $false) 'Sequence 3 must retain the first original install outcome with observation-only authority.'
                Stop-P4kxMsiPhase $context $worker
            }
        }
    }},
    @{name='supplemental-installed-runtime';action={
        $root=Join-Path $Directory 'installed-runtime'
        $originalDirectory=Join-Path $root 'original'
        $diagnostics=Join-Path $originalDirectory 'diagnostics'
        $progress=Join-Path $root 'snapshots/03'
        New-Item -ItemType Directory -Force -Path $diagnostics,$progress | Out-Null
        $context=New-P4kxMsiPhaseContext $diagnostics $target
        $worker=Start-P4kxMsiPhase $context 'worker'
        $install=Start-P4kxMsiPhase $context 'lifecycle/install'
        Stop-P4kxMsiPhase $context $install
        $runtime=Start-P4kxMsiPhase $context 'runtime/installed'
        $request=@{directory=$root;output_directory=$originalDirectory;target=$target;mode='Lifecycle'
            revision='synthetic';run='1';attempt='1';observer_deadline_utc=[DateTimeOffset]::UtcNow.AddMinutes(1).ToString('o')}
        $handle=@{request_sha256='synthetic-runtime-fixture'}
        $state=@{state='absent';lifetime_ended=$true}
        $frame=[string](& { Save-P4kxMsiObserverCheckpoint $request $handle 3 $state -OriginalBoundary 'lifecycle/install' | Out-Null } 6>&1)
        $checkpoint=Join-Path $root 'checkpoints/03'
        $checkpointPath=Join-Path $checkpoint 'checkpoint.json'
        $checkpointDigest=Get-P4kxDetachedReceiptDigest $checkpointPath
        $frameState=@{install_boundary=$true;sequence=3;revision=$request.revision;run=$request.run;attempt=$request.attempt;
            target=$target;request_sha256=$handle.request_sha256}
        $inventory=Start-P4kxMsiPhase $context 'runtime/installed/inventory'
        $dlls=Start-P4kxMsiPhase $context 'runtime/installed/inventory/runtime-dlls'
        Save-P4kxMsiInstalledRuntimeObservation $request $checkpoint $progress
        $supplementPath=Join-Path $checkpoint 'installed-runtime.json'
        $actual=Read-P4kxDetachedReceipt $supplementPath
        Assert-JournalEncoding ($actual.checkpoint_sha256 -ceq $checkpointDigest -and $actual.sequence -eq 3 -and
            $actual.runtime.status -ceq 'begin' -and $actual.last_leaf.id -eq $dlls.id -and
            $actual.last_leaf.parent -eq $inventory.id -and $actual.last_leaf.phase -ceq 'runtime/installed/inventory/runtime-dlls' -and
            $actual.last_leaf.status -ceq 'begin' -and $actual.journal_events -eq 6 -and
            $actual.completed_success -eq $false -and $actual.native_completion_unproven -eq $true -and
            $actual.mutation_authority -eq $false) 'The supplemental sample must capture the open check without granting completion or mutation authority.'
        Move-Item -LiteralPath $supplementPath -Destination (Join-Path $root 'moved-supplement.json')
        $failure=[IO.IOException]::new('synthetic inventory read failure')
        Stop-P4kxMsiPhase $context $dlls -Failure $failure
        Stop-P4kxMsiPhase $context $inventory -Failure $failure
        Stop-P4kxMsiPhase $context $runtime -Failure $failure
        $later=Start-P4kxMsiPhase $context 'runtime/repaired'
        $terminal=Read-P4kxMsiInstalledRuntime $context.journal $target
        Assert-JournalEncoding ($terminal.runtime.status -ceq 'error' -and $terminal.last_leaf.status -ceq 'error' -and
            $terminal.last_leaf.id -eq $dlls.id -and $terminal.journal_events -eq 10) 'Closing a failed inventory must preserve its most specific original check.'
        [IO.File]::WriteAllText($supplementPath,'invalid optional evidence',$utf8)
        $sampleWarnings=@(Save-P4kxMsiInstalledRuntimeObservation $request $checkpoint $progress 3>&1)
        Assert-JournalEncoding ($sampleWarnings.Count -eq 1 -and [IO.File]::ReadAllText($supplementPath,$utf8) -ceq 'invalid optional evidence') 'An unwritable supplemental path must not replace its existing contents.'
        foreach ($artifactState in @('invalid','missing')) {
            if ($artifactState -ceq 'missing') { [IO.File]::Delete($supplementPath) }
            $original=Read-P4kxDetachedReceipt $checkpointPath
            $console=Read-P4kxMsiInstallCheckpointFrame $frameState $frame
            Assert-JournalEncoding ((Get-P4kxDetachedReceiptDigest $checkpointPath) -ceq $checkpointDigest -and
                $original.original_install_phase -ceq 'reached' -and $original.journal.events -eq 4 -and
                $console.install_outcome -ceq 'reached' -and $console.journal_events -eq 4) "The $artifactState supplement must not affect the immutable original checkpoint or console control."
        }
        Stop-P4kxMsiPhase $context $later
        Stop-P4kxMsiPhase $context $worker
    }},
    @{name='installed-and-repaired-runtime-leaves';action={
        $file = Join-Path $SourceDirectory 'check-package-runtime.ps1'
        $tokens = $null; $errors = $null
        $script = [Management.Automation.Language.Parser]::ParseFile($file, [ref]$tokens, [ref]$errors)
        Assert-JournalEncoding ($errors.Count -eq 0) 'The packaged runtime check does not parse.'
        $runtimeFunctions = $script.FindAll({param($node)
            $node -is [Management.Automation.Language.FunctionDefinitionAst] -and
                $node.Name -cin @('Move-P4kxPackageRuntimePhase', 'Write-P4kxPackageGuiLaunch')
        }, $true)
        foreach ($function in $runtimeFunctions) { . ([scriptblock]::Create($function.Extent.Text)) }
        $folder = (New-Item -ItemType Directory -Path (Join-Path $Directory 'payload-check-leaves')).FullName
        $MsiPhaseContext = New-P4kxMsiPhaseContext $folder $target
        $worker = Start-P4kxMsiPhase $MsiPhaseContext 'worker'
        $runtimePhase = @{token=$null}
        foreach ($MsiPhaseScope in @('installed','repaired')) {
            $runtime = Start-P4kxMsiPhase $MsiPhaseContext "runtime/$MsiPhaseScope"
            Move-P4kxPackageRuntimePhase 'inventory'
            Move-P4kxPackageRuntimePhase 'gui'
            & ${function:Write-P4kxPackageGuiLaunch} 123
            Move-P4kxPackageRuntimePhase
            Stop-P4kxMsiPhase $MsiPhaseContext $runtime
        }
        Stop-P4kxMsiPhase $MsiPhaseContext $worker
        $events = [Collections.Generic.List[hashtable]]::new()
        $journal = Read-P4kxMsiPhaseJournal $MsiPhaseContext.journal -ObservedEvents $events
        Assert-JournalEncoding ($journal.complete -and $journal.events -eq 18 -and $journal.active.Count -eq 0) 'Runtime check transitions did not close the original journal.'
        foreach ($scope in @('installed','repaired')) {
            $owner = @($events | Where-Object { $_.phase -ceq "runtime/$scope" -and $_.status -ceq 'begin' })
            $leaves = @($events | Where-Object { $_.phase -cin @("runtime/$scope/inventory","runtime/$scope/gui") })
            Assert-JournalEncoding ($owner.Count -eq 1 -and $leaves.Count -eq 4 -and @($leaves | Where-Object { $_.parent -ne $owner[0].id }).Count -eq 0) 'Runtime check leaves moved to a different original scope.'
            $gui = $leaves | Where-Object { $_.phase -ceq "runtime/$scope/gui" -and $_.status -ceq 'begin' }
            $launch = @($events | Where-Object { $_.phase -ceq "runtime/$scope/gui/launched" })
            Assert-JournalEncoding ($launch.Count -eq 2 -and @($launch | Where-Object { $_.parent -ne $gui.id }).Count -eq 0) 'The launch observation must belong to the still-open GUI check.'
        }
    }},
    @{name='rollback-preparation-boundaries';action={
        $tokens=$null; $errors=$null
        $script = [Management.Automation.Language.Parser]::ParseFile((Join-Path $SourceDirectory 'check-msi.ps1'), [ref]$tokens, [ref]$errors)
        Assert-JournalEncoding ($errors.Count -eq 0) 'The MSI worker does not parse.'
        $section = $script.Find({param($node)
            $node -is [Management.Automation.Language.TryStatementAst] -and
                @($node.Body.Statements | Where-Object { $_.Extent.Text -ceq "Test-InstalledPayload 'repaired'" }).Count -eq 1
        }, $true)
        Assert-JournalEncoding ($null -ne $section) 'Missing the genuine rollback lifecycle block.'
        $statements = @($section.Body.Statements | ForEach-Object { $_.Extent.Text })
        $repair = [array]::IndexOf($statements, "Test-InstalledPayload 'repaired'")
        $rollback = [array]::IndexOf($statements, 'Invoke-LifecycleMsi @(''/i'',$rollbackMsi) ''rollback'' 1603 | Out-Null')
        Assert-JournalEncoding ($rollback -gt $repair+1) 'Missing the rollback preparation statements.'
        $prepare = [scriptblock]::Create(($statements[($repair+1)..($rollback-1)] -join "`n"))
        function Get-FileHash([string]$Path) {
            if ($fault -ceq 'hash') { throw $operationFailure }
            Microsoft.PowerShell.Utility\Get-FileHash -LiteralPath $Path
        }
        function New-P4kxRollbackMsi([string]$Source,[string]$Destination) {
            if ($fault -ceq 'database') { throw $operationFailure }
            [IO.File]::WriteAllText($Destination, $Source)
        }
        foreach ($fault in 'none','hash','database') {
            $logs = (New-Item -ItemType Directory -Path (Join-Path $Directory "rollback-preparation-$fault")).FullName
            $folder = (New-Item -ItemType Directory -Path (Join-Path $logs 'payload')).FullName
            $payload = Join-Path $folder 'p4kx.exe'
            [IO.File]::WriteAllText($payload, 'synthetic payload')
            $NextMsi = Join-Path $logs 'next.msi'
            $diagnostics = New-P4kxMsiPhaseContext $logs $target
            $worker = Start-P4kxMsiPhase $diagnostics 'worker'
            $operationFailure = [IO.IOException]::new("Synthetic rollback preparation $fault failure.")
            $failure = $null
            try { . $prepare } catch { $failure = $_.Exception }
            Stop-P4kxMsiPhase $diagnostics $worker -Failure $failure
            $expected = @('worker/begin','rollback-prepare/payload-hashes/begin')
            if ($fault -ceq 'hash') {
                $expected += 'rollback-prepare/payload-hashes/error','worker/error'
            } else {
                $expected += 'rollback-prepare/payload-hashes/end','rollback-prepare/probe-database/begin'
                Assert-JournalEncoding ($before['p4kx.exe'] -ceq (Microsoft.PowerShell.Utility\Get-FileHash -LiteralPath $payload).Hash) 'The probe baseline must hash the actual payload.'
                if ($fault -ceq 'database') {
                    $expected += 'rollback-prepare/probe-database/error','worker/error'
                } else {
                    $expected += 'rollback-prepare/probe-database/end','worker/end'
                    Assert-JournalEncoding ([IO.File]::ReadAllText($rollbackMsi) -ceq $NextMsi) 'The probe adapter must receive the original source and destination.'
                }
            }
            Assert-JournalEncoding (($fault -ceq 'none' -and $null -eq $failure) -or [object]::ReferenceEquals($operationFailure,$failure)) 'The original MSI preparation outcome must propagate unchanged.'
            $events = [Collections.Generic.List[hashtable]]::new()
            $result = Read-P4kxMsiPhaseJournal $diagnostics.journal -ObservedEvents $events
            $observed = @($events | ForEach-Object { "$($_.phase)/$($_.status)" })
            Assert-JournalEncoding ($result.complete -and $result.active.Count -eq 0 -and ($observed -join '|') -ceq ($expected -join '|')) "The original $fault preparation path needs exact durable phase boundaries."
        }
    }},
    @{name='exact-one-mib-cap';action={
        $source=New-JournalEncodingFixture 'cap-original' 1023
        $padded=[Text.StringBuilder]::new(1MB)
        foreach($line in [IO.File]::ReadAllLines($source,$utf8)){
            $padding=511-$utf8.GetByteCount($line)
            Assert-JournalEncoding ($padding -ge 0) 'Original bounded event unexpectedly exceeds the fixed cap-fixture line width.'
            [void]$padded.Append($line).Append(' '*$padding).Append([char]10)
        }
        $path=Join-Path $Directory 'exact-cap.jsonl'
        $payload=$utf8.GetBytes($padded.ToString())
        Assert-JournalEncoding ($payload.Length -eq 1MB) 'Cap fixture is not exactly the original one-MiB bound.'
        [IO.File]::WriteAllBytes($path,$payload)
        $actual=Read-P4kxMsiPhaseJournal $path
        Assert-JournalEncoding ($actual.complete -and $actual.events -eq 2048 -and $actual.active.Count -eq 0 -and $actual.terminal -ceq 'end') 'Actual reader refused valid original events exactly at one MiB.'
        [IO.File]::WriteAllBytes($path,([byte[]]($payload+[byte]0x20)))
        $message=$null
        try{Read-P4kxMsiPhaseJournal $path | Out-Null}catch{$message=$_.Exception.Message}
        Assert-JournalEncoding ($message -ceq 'MSI phase journal exceeds its byte bound.') 'Actual reader changed or failed to enforce its original one-MiB cap.'
    }}
)
foreach($case in $cases){
    try{& $case.action;Write-Host ('PASS: '+$case.name)}
    catch{$failures.Add($_.Exception);Write-Host ('FAIL: '+$case.name)}
}
if($failures.Count){throw [AggregateException]::new('Actual phase journal strict-encoding controls failed.',$failures)}
'PASS: original journal writer/reader encoding, incomplete line and byte-cap controls only; no native installer or timeout-cause evidence.'
