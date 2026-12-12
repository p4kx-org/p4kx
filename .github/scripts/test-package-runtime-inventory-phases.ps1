# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param(
    [Parameter(Mandatory)][string] $Directory,
    [string] $SourceDirectory = $PSScriptRoot
)

$ErrorActionPreference = 'Stop'
. (Join-Path $SourceDirectory 'msi-diagnostic-phase.ps1')
. (Join-Path $SourceDirectory 'msi-state-evidence.ps1')
. (Join-Path $SourceDirectory 'package-command-observation.ps1')

if ([IO.Path]::Exists($Directory)) {
    throw 'Runtime inventory phase fixtures require a fresh directory.'
}
[void][IO.Directory]::CreateDirectory($Directory)

$tokens = $null
$errors = $null
$runtimeSource = Join-Path $SourceDirectory 'check-package-runtime.ps1'
$runtimeSyntax = [Management.Automation.Language.Parser]::ParseFile($runtimeSource, [ref]$tokens, [ref]$errors)
if ($errors.Count) {
    throw 'The packaged runtime check does not parse.'
}

$scopeParameter = $runtimeSyntax.ParamBlock.Parameters | Where-Object {
    $_.Name.VariablePath.UserPath -ceq 'MsiPhaseScope'
}
$scopeContract = @($scopeParameter.Attributes | Where-Object {
    $_.TypeName.Name -ceq 'ValidateSet'
})
if ($scopeContract.Count -ne 1) {
    throw 'The runtime scope contract is absent or ambiguous.'
}
$runtimeScopes = @($scopeContract[0].PositionalArguments | ForEach-Object Value)
if (($runtimeScopes -join ',') -cne 'historical-upgrade,installed,repaired,rollback-restored,upgraded,native-replacement') {
    throw 'Unexpected MSI runtime scope set.'
}

$phaseInitializers = @($runtimeSyntax.EndBlock.Statements | Where-Object {
    $_ -is [Management.Automation.Language.AssignmentStatementAst] -and
        $_.Left -is [Management.Automation.Language.VariableExpressionAst] -and
        $_.Left.VariablePath.UserPath -cin @('runtimePhase', 'detailPhase')
})
if ($phaseInitializers.Count -ne 2) {
    throw 'The runtime phase states are absent or ambiguous.'
}

foreach ($functionName in 'Move-P4kxPackageRuntimePhase', 'Write-P4kxPackageProcessLaunch', 'Write-P4kxPackageGuiLaunch',
    'Move-P4kxPackageGuiWait', 'Get-P4kxPackageRuntimeScope', 'Complete-P4kxPackageRuntime') {
    $definitions = @($runtimeSyntax.EndBlock.Statements | Where-Object {
        $_ -is [Management.Automation.Language.FunctionDefinitionAst] -and $_.Name -ceq $functionName
    })
    if ($definitions.Count -ne 1) {
        throw 'A runtime phase helper is absent or ambiguous.'
    }
    . ([scriptblock]::Create($definitions[0].Extent.Text))
}

$runtimeGuards = @($runtimeSyntax.EndBlock.Statements | Where-Object {
    $_ -is [Management.Automation.Language.TryStatementAst]
})
if ($runtimeGuards.Count -ne 1 -or $runtimeGuards[0].CatchClauses.Count -ne 1) {
    throw 'The runtime cleanup contract differs.'
}
$cleanupBody = $runtimeGuards[0].CatchClauses[0].Body.Extent.Text
$invokeOriginalCleanup = [scriptblock]::Create('param($ReadFailure) try { throw $ReadFailure } catch ' + $cleanupBody)

$tokens = $null
$errors = $null
$summarySource = Join-Path $SourceDirectory 'windows-msi-summary.ps1'
$summarySyntax = [Management.Automation.Language.Parser]::ParseFile($summarySource, [ref]$tokens, [ref]$errors)
if ($errors.Count) {
    throw 'The MSI summary does not parse.'
}
$summaryFormatters = @($summarySyntax.EndBlock.Statements | Where-Object {
    $_ -is [Management.Automation.Language.FunctionDefinitionAst] -and
        $_.Name -ceq 'Format-P4kxMsiSummaryJournalEvent'
})
if ($summaryFormatters.Count -ne 1) {
    throw 'The fixed summary formatter is absent or ambiguous.'
}
. ([scriptblock]::Create($summaryFormatters[0].Extent.Text))

function Invoke-P4kxPackageGuiSmoke {
    param($Executable, $Arguments, $Directory, $Os, $OnLaunched, $OnWaitPhase)
    $guiCalls.Add($Directory)
    if (!$OnLaunched) { return }
    & $OnLaunched 123
    foreach ($wait in 'process-wait','output-eof') {
        & $OnWaitPhase $wait
        if ($case -ceq $wait) {
            & $OnWaitPhase $null $null $expectedFailure
            throw $expectedFailure
        }
    }
    & $OnWaitPhase
}

function Invoke-CommandObservationFixture {
    $observer = Get-P4kxPackageCommandObserver
    $child = [Diagnostics.Process]::new()
    try {
        $child | Add-Member -Force -NotePropertyMembers @{Id=123; StartTime=[DateTime]::UtcNow; ExitCode=0}
        & $observer.OnLaunched $child.Id
        & $observer.OnWaitPhase 'process-wait' $child
        & $observer.OnWaitPhase 'output-eof' $child
        & $observer.OnWaitPhase $null $child
    } finally {
        $child.Dispose()
    }
}

function Assert-RuntimeReceipt([string]$ExpectedGui) {
    $receipt = Get-Content -LiteralPath (Join-Path $OutputDirectory 'runtime.json') -Raw | ConvertFrom-Json -AsHashtable
    if ($receipt.target -cne $Target -or $receipt.package -cne $Package -or $receipt.runtime.gui_frames -cne $ExpectedGui -or
        $receipt.Contains('msi_phase') -ne [bool]$MsiPhaseScope -or
        ($MsiPhaseScope -and $receipt.msi_phase -cne $MsiPhaseScope)) {
        throw 'The package runtime receipt differs from the executed scope.'
    }
    foreach ($check in 'cli_list','cli_extract','cli_convert','mcp_tools','mcp_read') {
        if ($receipt.runtime[$check] -cne 'success') { throw "Missing required $check outcome." }
    }
    $expectedCalls = if ($ExpectedGui -ceq 'success') { 1 } else { 0 }
    if ($guiCalls.Count -ne $expectedCalls -or ($expectedCalls -and $guiCalls[0] -cne $OutputDirectory)) {
        throw 'The GUI launch count or destination differs from the receipt.'
    }
}

$commands = @{'p4kx-gui'=@{executable='synthetic';prefix=@()}}
$binaries = @()
$row = @{os='windows'}
$Launchers = $null
$Package = 'msi'
$guiCalls = [Collections.Generic.List[string]]::new()
$inventoryChecks = @('setup', 'runtime-dlls', 'distribution', 'binaries')
$cliChecks = @('version', 'help', 'list', 'extract', 'convert')
$mcpChecks = @('help', 'start', 'initialize', 'initialized', 'list-tools', 'read-entry', 'write-receipt', 'close-input', 'shutdown')

foreach ($MsiPhaseScope in $runtimeScopes) {
    $Target = if ($MsiPhaseScope -ceq 'native-replacement') { 'aarch64-pc-windows-msvc' } else { 'x86_64-pc-windows-msvc' }
    $cases = @('success', 'inventory')
    if ($MsiPhaseScope -ceq 'installed') { $cases += 'process-wait', 'output-eof' }
    foreach ($case in $cases) {
        $injectReadFailure = $case -ceq 'inventory'
        $caseName = "$MsiPhaseScope-$case"
        $caseDirectory = Join-Path $Directory $caseName
        [void][IO.Directory]::CreateDirectory($caseDirectory)
        $MsiPhaseContext = New-P4kxMsiPhaseContext $caseDirectory $Target
        $OutputDirectory = [IO.Directory]::CreateDirectory((Join-Path $caseDirectory $MsiPhaseScope)).FullName
        $guiCalls.Clear()

        foreach ($initializer in $phaseInitializers) {
            . ([scriptblock]::Create($initializer.Extent.Text))
        }
        if ($null -eq $detailPhase) {
            throw "Inventory child phases are disabled for $MsiPhaseScope."
        }

        $workerPhase = Start-P4kxMsiPhase $MsiPhaseContext 'worker'
        $runtimeOwner = Start-P4kxMsiPhase $MsiPhaseContext "runtime/$MsiPhaseScope"
        $runtimeScope = Get-P4kxPackageRuntimeScope
        Move-P4kxPackageRuntimePhase 'inventory'
        $actualFailure = $null
        $expectedFailure = switch ($case) {
            'success' { $null }
            'inventory' { [IO.IOException]::new('synthetic inventory read failure') }
            default { [TimeoutException]::new("synthetic GUI $case timeout") }
        }

        try {
            foreach ($inventoryCheck in $inventoryChecks) {
                Move-P4kxPackageRuntimePhase "inventory/$inventoryCheck" $detailPhase
                if ($injectReadFailure -and $inventoryCheck -ceq 'runtime-dlls') {
                    throw $expectedFailure
                }
            }
            Move-P4kxPackageRuntimePhase -State $detailPhase
            Move-P4kxPackageRuntimePhase 'cli'
            foreach ($command in $cliChecks) {
                Move-P4kxPackageRuntimePhase "cli/$command" $detailPhase
                Invoke-CommandObservationFixture
                if ($command -ceq 'convert') {
                    $xml = Join-Path $caseDirectory 'smoke.xml'
                    [IO.File]::WriteAllText($xml, '<NativeSmoke><value>synthetic</value></NativeSmoke>')
                    Assert-P4kxPackageConvertedXml $xml
                }
            }
            Move-P4kxPackageRuntimePhase -State $detailPhase
            Move-P4kxPackageRuntimePhase 'mcp'
            foreach ($check in $mcpChecks) {
                Move-P4kxPackageRuntimePhase "mcp/$check" $detailPhase
                if ($check -ceq 'help') { Invoke-CommandObservationFixture }
                if ($check -ceq 'start') { Write-P4kxPackageProcessLaunch $detailPhase }
            }
            Move-P4kxPackageRuntimePhase -State $detailPhase
            Complete-P4kxPackageRuntime $OutputDirectory
        } catch {
            $caughtFailure = $_.Exception
            try {
                & $invokeOriginalCleanup $caughtFailure
            } catch {
                $actualFailure = $_.Exception
            }
        }

        if (-not [object]::ReferenceEquals($expectedFailure, $actualFailure)) {
            throw 'Runtime cleanup changed the original operation outcome.'
        }
        if ($expectedFailure) {
            if (Test-Path -LiteralPath (Join-Path $OutputDirectory 'runtime.json')) { throw 'A failed check wrote a receipt.' }
        } elseif ($MsiPhaseScope -ceq 'installed') {
            Assert-RuntimeReceipt 'success'
        } else {
            Assert-RuntimeReceipt 'not-run'
        }
        Stop-P4kxMsiPhase $MsiPhaseContext $runtimeOwner -Failure $actualFailure
        Stop-P4kxMsiPhase $MsiPhaseContext $workerPhase -Failure $actualFailure

        $events = [Collections.Generic.List[hashtable]]::new()
        $journal = Read-P4kxMsiPhaseJournal $MsiPhaseContext.journal -ObservedEvents $events
        $expectedTerminal = if ($expectedFailure) { 'error' } else { 'end' }
        if (-not $journal.complete -or $journal.active.Count -ne 0 -or $journal.terminal -cne $expectedTerminal) {
            throw 'Runtime inventory phases did not close the original journal.'
        }

        $inventoryOwners = @($events | Where-Object {
            $_.phase -ceq "runtime/$MsiPhaseScope/inventory" -and $_.status -ceq 'begin'
        })
        if ($inventoryOwners.Count -ne 1) {
            throw 'The runtime inventory does not have exactly one original owner.'
        }
        $expectedChecks = if ($injectReadFailure) { $inventoryChecks[0..1] } else { $inventoryChecks }

        foreach ($inventoryCheck in $expectedChecks) {
            $phaseName = "runtime/$MsiPhaseScope/inventory/$inventoryCheck"
            $phasePair = @($events | Where-Object phase -CEQ $phaseName)
            $expectedEndStatus = if ($injectReadFailure -and $inventoryCheck -ceq 'runtime-dlls') {
                'error'
            } else {
                'end'
            }

            if ($phasePair.Count -ne 2 -or $phasePair[0].status -cne 'begin' -or
                $phasePair[1].status -cne $expectedEndStatus -or $phasePair[0].id -ne $phasePair[1].id -or
                $phasePair[0].parent -ne $inventoryOwners[0].id -or
                $phasePair[1].parent -ne $inventoryOwners[0].id) {
                throw 'An inventory check lost its exact owning scope or completion.'
            }
            if ((Format-P4kxMsiSummaryJournalEvent $phasePair[0]) -cne "$phaseName/begin" -or
                (Format-P4kxMsiSummaryJournalEvent $phasePair[1]) -cne "$phaseName/$expectedEndStatus") {
                throw 'The fixed summary omitted an approved inventory child.'
            }
        }

        if (-not $injectReadFailure) {
            foreach ($group in 'cli','mcp') {
                $detailGroup = "runtime/$MsiPhaseScope/$group"
                $parent = @($events | Where-Object { $_.phase -ceq $detailGroup -and $_.status -ceq 'begin' })
                if ($parent.Count -ne 1) { throw 'A runtime detail group is absent.' }
                $checks = if ($group -ceq 'cli') { $cliChecks } else { $mcpChecks }
                $children = @($events | Where-Object parent -EQ $parent[0].id)
                $openChildren = @($children | Where-Object status -CEQ 'begin')
                $expectedChildren = @($checks | ForEach-Object { "$detailGroup/$_" })
                if ($children.Count -ne (2*$checks.Count) -or
                    ($openChildren.phase -join '|') -cne ($expectedChildren -join '|')) {
                    throw 'A CLI command or MCP protocol phase lost its ordered owning runtime group.'
                }
                foreach ($child in $openChildren) {
                    $phasePair = @($children | Where-Object id -EQ $child.id)
                    if ($phasePair.Count -ne 2 -or $phasePair[1].status -cne 'end') {
                        throw 'An observed runtime detail did not close.'
                    }
                    $details = @($events | Where-Object parent -EQ $child.id)
                    $expected = @()
                    if ($group -ceq 'cli' -or $child.phase -cmatch '/help$') {
                        $expected = @('launched','process-wait','output-eof')
                        if ($child.phase -cmatch '/convert$') { $expected += 'xml-validate' }
                    } elseif ($child.phase -cmatch '/start$') { $expected = @('launched') }
                    if ($details.Count -ne 2 * $expected.Count) { throw 'Unexpected command observation count.' }
                    for ($i=0; $i -lt $expected.Count; $i++) {
                        $begin = $details[2*$i]
                        $end = $details[2*$i+1]
                        $phase = "$($child.phase)/$($expected[$i])"
                        if ($begin.id -ne $end.id -or (Format-P4kxMsiSummaryJournalEvent $begin) -cne "$phase/begin" -or
                            (Format-P4kxMsiSummaryJournalEvent $end) -cne "$phase/end") {
                            throw "An installed command lost its ordered observation ($phase)."
                        }
                    }
                }
            }
            $guiPhases = @($events | Where-Object {
                $_.phase -ceq "runtime/$MsiPhaseScope/gui" -and $_.status -ceq 'begin'
            })
            if ($MsiPhaseScope -cne 'installed') {
                if (@($events | Where-Object phase -CLike "runtime/$MsiPhaseScope/gui*").Count) {
                    throw 'A CLI and MCP transition claimed a GUI phase.'
                }
                continue
            }
            if ($guiPhases.Count -ne 1) { throw 'Missing or duplicate GUI parent.' }
            $actual = @($events | Where-Object parent -EQ $guiPhases[0].id | ForEach-Object {
                Format-P4kxMsiSummaryJournalEvent $_
            })
            $expected = foreach ($step in 'launched', 'process-wait', 'output-eof') {
                "runtime/$MsiPhaseScope/gui/$step/begin"
                if ($case -ceq $step) {
                    "runtime/$MsiPhaseScope/gui/$step/error"
                    break
                }
                "runtime/$MsiPhaseScope/gui/$step/end"
            }
            if (($actual -join '|') -cne ($expected -join '|')) {
                throw "Unexpected GUI journal or summary for $caseName."
            }
        }
    }

    $existingRuntimeChecks = @('inventory', 'cli', 'mcp', 'gui', 'gui/launched', 'receipt', 'profile')
    $existingRuntimeChecks += @($cliChecks | ForEach-Object { "cli/$_"; "cli/$_/launched" })
    $existingRuntimeChecks += @($mcpChecks | ForEach-Object { "mcp/$_" })
    $existingRuntimeChecks += @('mcp/help/launched','mcp/start/launched')
    $existingRuntimePhases = @("runtime/$MsiPhaseScope") + @($existingRuntimeChecks | ForEach-Object {
        "runtime/$MsiPhaseScope/$_"
    })
    foreach ($phaseName in $existingRuntimePhases) {
        foreach ($phaseStatus in 'begin', 'end', 'error') {
            $event = @{phase = $phaseName; status = $phaseStatus}
            if ((Format-P4kxMsiSummaryJournalEvent $event) -cne "$phaseName/$phaseStatus") {
                throw 'The combined summary pattern changed an existing runtime phase.'
            }
        }
    }

    $unapprovedPhases = @(
        "runtime/$MsiPhaseScope/inventory/private-path", 'runtime/private/inventory/setup',
        "runtime/$MsiPhaseScope/cli/private-command", "runtime/$MsiPhaseScope/mcp/read-entry/launched",
        "runtime/$MsiPhaseScope/gui/xml-validate", "runtime/$MsiPhaseScope/gui/process-wait/private"
    )
    foreach ($unapprovedPhase in $unapprovedPhases) {
        if (Format-P4kxMsiSummaryJournalEvent @{phase = $unapprovedPhase; status = 'begin'}) {
            throw 'An unapproved inventory phase reached the summary.'
        }
    }
}

$MsiPhaseContext = $null
$MsiPhaseScope = ''
foreach ($initializer in $phaseInitializers) {
    . ([scriptblock]::Create($initializer.Extent.Text))
}
if ($null -ne $detailPhase) {
    throw 'A non-MSI runtime allocated inventory diagnostics.'
}
if ((Get-P4kxPackageCommandObserver).Count) { throw 'A non-MSI runtime enabled command diagnostics.' }
Move-P4kxPackageRuntimePhase 'inventory'
Move-P4kxPackageRuntimePhase 'inventory/setup' $detailPhase

foreach ($Package in 'portable-zip','msi') {
    $guiCalls.Clear()
    $OutputDirectory = [IO.Directory]::CreateDirectory((Join-Path $Directory $Package)).FullName
    $runtimeScope = Get-P4kxPackageRuntimeScope
    Complete-P4kxPackageRuntime $OutputDirectory
    Assert-RuntimeReceipt 'success'
}

$rejectRoot = [IO.Directory]::CreateDirectory((Join-Path $Directory 'admission')).FullName
$context = New-P4kxMsiPhaseContext $rejectRoot 'x86_64-pc-windows-msvc'
$worker = Start-P4kxMsiPhase $context 'worker'
$owner = Start-P4kxMsiPhase $context 'runtime/repaired'
$valid = @{
    Target=$context.target; Package='msi'; BinaryDirectory=$rejectRoot; FixtureDirectory=$rejectRoot
    OutputDirectory=(Join-Path $rejectRoot 'repaired'); MsiPhaseContext=$context; MsiPhaseScope='repaired'
}
foreach ($override in @(
    @{Package='portable-zip'}, @{Target='aarch64-pc-windows-msvc'}, @{Target='x86_64-unknown-linux-gnu'},
    @{OutputDirectory=(Join-Path $rejectRoot 'installed')}, @{Launchers=@{}},
    @{MsiPhaseScope='upgraded';OutputDirectory=(Join-Path $rejectRoot 'upgraded')},
    @{MsiPhaseContext=$null}, @{MsiPhaseContext=@{}}
)) {
    $invalid = $valid.Clone()
    foreach ($key in $override.Keys) { $invalid[$key] = $override[$key] }
    try {
        & $runtimeSource @invalid
        throw 'An invalid MSI invocation passed admission.'
    } catch {
        if ($_.Exception.Message -notlike 'MSI runtime *requires its matching*') { throw }
    }
}
Stop-P4kxMsiPhase $context $owner
Stop-P4kxMsiPhase $context $worker
if ($context.sequence -ne 4) { throw 'A rejected invocation entered the runtime journal.' }

'PASS: package runtime scopes preserve inventory, CLI, MCP, required GUI checks, journal closure and receipt identity.'
