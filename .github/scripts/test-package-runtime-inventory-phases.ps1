# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param(
    [Parameter(Mandatory)][string] $Directory,
    [string] $SourceDirectory = $PSScriptRoot
)

$ErrorActionPreference = 'Stop'
. (Join-Path $SourceDirectory 'msi-diagnostic-phase.ps1')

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

$phaseInitializers = @($runtimeSyntax.EndBlock.Statements | Where-Object {
    $_ -is [Management.Automation.Language.AssignmentStatementAst] -and
        $_.Left -is [Management.Automation.Language.VariableExpressionAst] -and
        $_.Left.VariablePath.UserPath -cin @('runtimePhase', 'detailPhase')
})
if ($phaseInitializers.Count -ne 2) {
    throw 'The runtime phase states are absent or ambiguous.'
}

foreach ($functionName in 'Move-P4kxPackageRuntimePhase', 'Write-P4kxPackageProcessLaunch', 'Write-P4kxPackageGuiLaunch', 'Move-P4kxPackageGuiWait') {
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

$nativeTarget = if ([Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture -eq 'Arm64') {
    'aarch64-pc-windows-msvc'
} else {
    'x86_64-pc-windows-msvc'
}
$inventoryChecks = @('setup', 'runtime-dlls', 'distribution', 'binaries')
$cliChecks = @('version', 'help', 'list', 'extract', 'convert')
$mcpChecks = @('help', 'start', 'initialize', 'initialized', 'list-tools', 'read-entry', 'write-receipt', 'close-input', 'shutdown')

foreach ($MsiPhaseScope in $runtimeScopes) {
    $cases = @('success', 'inventory')
    if ($MsiPhaseScope -ceq 'rollback-restored') { $cases += 'process-wait', 'output-eof' }
    foreach ($case in $cases) {
        $injectReadFailure = $case -ceq 'inventory'
        $caseName = "$MsiPhaseScope-$case"
        $caseDirectory = Join-Path $Directory $caseName
        [void][IO.Directory]::CreateDirectory($caseDirectory)
        $MsiPhaseContext = New-P4kxMsiPhaseContext $caseDirectory $nativeTarget

        foreach ($initializer in $phaseInitializers) {
            . ([scriptblock]::Create($initializer.Extent.Text))
        }
        if ($null -eq $detailPhase) {
            throw "Inventory child phases are disabled for $MsiPhaseScope."
        }

        $workerPhase = Start-P4kxMsiPhase $MsiPhaseContext 'worker'
        $runtimeOwner = Start-P4kxMsiPhase $MsiPhaseContext "runtime/$MsiPhaseScope"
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
                Write-P4kxPackageProcessLaunch $detailPhase
            }
            Move-P4kxPackageRuntimePhase -State $detailPhase
            Move-P4kxPackageRuntimePhase 'mcp'
            foreach ($check in $mcpChecks) {
                Move-P4kxPackageRuntimePhase "mcp/$check" $detailPhase
                if ($check -cin @('help', 'start')) { Write-P4kxPackageProcessLaunch $detailPhase }
            }
            Move-P4kxPackageRuntimePhase -State $detailPhase
            Move-P4kxPackageRuntimePhase 'gui'
            Write-P4kxPackageGuiLaunch 123
            foreach ($wait in 'process-wait', 'output-eof') {
                Move-P4kxPackageGuiWait $wait
                if ($case -ceq $wait) {
                    Move-P4kxPackageGuiWait $null $null $expectedFailure
                    throw $expectedFailure
                }
            }
            Move-P4kxPackageGuiWait
            Move-P4kxPackageRuntimePhase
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
                    $launches = @($events | Where-Object parent -EQ $child.id)
                    $expectsLaunch = $group -ceq 'cli' -or $child.phase -cmatch '/(help|start)$'
                    if ($expectsLaunch) {
                        if ($launches.Count -ne 2 -or $launches[0].phase -cne "$($child.phase)/launched" -or
                            $launches[0].id -ne $launches[1].id -or $launches[0].status -cne 'begin' -or $launches[1].status -cne 'end') {
                            throw 'The packaged child launch lost its exact owning command or receipt.'
                        }
                    } elseif ($launches.Count) {
                        throw 'An MCP protocol phase incorrectly claims a child process launch.'
                    }
                }
            }
            $guiPhases = @($events | Where-Object {
                $_.phase -ceq "runtime/$MsiPhaseScope/gui" -and $_.status -ceq 'begin'
            })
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
Move-P4kxPackageRuntimePhase 'inventory'
Move-P4kxPackageRuntimePhase 'inventory/setup' $detailPhase

'PASS: every declared MSI runtime scope preserves inventory, CLI, MCP and GUI child parentage, closure, error propagation and fixed summary names; no package application or installer executed.'
