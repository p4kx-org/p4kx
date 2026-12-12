# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

<#
.SYNOPSIS
Checks the summary vocabulary and returns the native state events for journal replay.
#>
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-msi-summary.ps1')
. (Join-Path $PSScriptRoot 'msi-transition.ps1')
. (Join-Path $PSScriptRoot 'test-msi-state-fixture.ps1')

# Capture the journal names at the filesystem boundary.
function Read-P4kxTransitionState($Journal, $Name, $Capture, $Reference) {
    $Journal.Add($Name)
    return $Capture.state
}

$observations = foreach ($platform in (Get-P4kxPlatformContract).targets | Where-Object os -CEQ 'windows') {
    $phases = [Collections.Generic.List[string]]::new()
    $records = [Collections.Generic.List[object]]::new()
    foreach ($entry in New-TestMsiStates $platform) {
        $exercise = if ($entry.runtime -cne 'state-only') {
            { param($Phase) @{runtime=Get-P4kxMsiRuntimeScope $Phase; runtime_sha256=('e' * 64)} }
        }
        $capture = @{Platform=@{target=$entry.state.target}; state=$entry.state}
        Add-P4kxMsiTransition $phases $records $entry.phase $capture $exercise
        if ($records[-1].runtime -cne $entry.runtime) { throw "Unexpected scope for $($entry.phase)." }
    }
    foreach ($phase in $phases) {
        foreach ($status in 'begin','end','error') {
            $text = Format-P4kxMsiSummaryJournalEvent @{phase=$phase;status=$status}
            if ($text -cne "$phase/$status") { throw "Missing summary for $phase/$status." }
        }
    }
    @{target=$platform.target; phases=$phases}
}
foreach ($phase in 'state/unknown/check','state/installed/private','state/installed/check/extra',
    'state/feature-noop/after-runtime','state/Installed/check',"state/installed/check`n") {
    if (Format-P4kxMsiSummaryJournalEvent @{phase=$phase;status='begin'}) {
        throw 'An unapproved state observation reached the summary.'
    }
}
$observations | ConvertTo-Json -Depth 3 -AsArray -Compress
