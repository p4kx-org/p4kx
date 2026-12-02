#Requires -Version 7.5
# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-msi-offhost-status.ps1')

function New-TestStatus([long] $Id, [string] $Description, [string] $Time, [string] $Target = 'x86_64-pc-windows-msvc') {
    @{
        id=$Id
        context="p4kx-msi-diagnostic/1000/1/$Target"
        state='pending'
        description=$Description
        target_url='https://github.com/p4kx-org/p4kx/actions/runs/1000'
        creator=@{ login='github-actions[bot]' }
        created_at=$Time
    }
}

function Assert-StatusRejection([Collections.IDictionary[]] $Trial, [string] $Message) {
    $rejected = $false
    try { [void](New-P4kxMsiOffhostStatusSummary -RunId '1000' -Attempt '1' -Revision ('a' * 40) -Statuses $Trial) }
    catch { $rejected = $true }
    if (!$rejected) { throw $Message }
}

$admission = New-TestStatus 1 'v1 seq=0 admitted' '2026-12-02T08:00:00Z'
$first = New-TestStatus 2 'v1 seq=1 c=r j=r n=24 e=b w=b' '2026-12-02T08:00:30Z'
$later = New-TestStatus 3 'v1 seq=3 c=r j=t n=0 e=u w=u' '2026-12-02T08:01:30Z'
$arm = New-TestStatus 4 'v1 seq=1 c=x j=a n=0 e=u w=u' '2026-12-02T08:00:31Z' 'aarch64-pc-windows-msvc'
$foreignRun = @{ context='p4kx-msi-diagnostic/999/1/x86_64-pc-windows-msvc' }
$report = New-P4kxMsiOffhostStatusSummary -RunId '1000' -Attempt '1' -Revision ('a' * 40) -Statuses @($later,$foreignRun,$arm,$first,$admission)
$x = $report.channels['x86_64-pc-windows-msvc']
$a = $report.channels['aarch64-pc-windows-msvc']
if (!$x.admitted -or ($x.points.sequence -join ',') -cne '0,1,3' -or
    $x.points[1].journalEvents -ne 24 -or $x.points[2].journal -cne 't' -or
    $a.admitted -or $a.points.Count -ne 1) {
    throw 'The summary lost an admission, a bounded observation or an independently missing pulse.'
}

$spoof = New-TestStatus 5 'v1 seq=2 c=r j=r n=24 e=b w=b' '2026-12-02T08:01:00Z'
$spoof.creator.login = 'other-bot'
Assert-StatusRejection @($first,$spoof) 'A foreign actor supplied diagnostic evidence.'
$spoof.creator.login = 'github-actions[bot]'
$spoof.target_url = 'https://github.com/p4kx-org/p4kx/actions/runs/1001'
Assert-StatusRejection @($first,$spoof) 'A marker from a different run supplied diagnostic evidence.'

$duplicate = New-TestStatus 6 'v1 seq=1 c=r j=r n=25 e=e w=b' '2026-12-02T08:00:31Z'
Assert-StatusRejection @($first,$duplicate) 'The summary accepted duplicate sequence numbers.'
$invalid = New-TestStatus 7 'v1 seq=2 c=r j=a n=25 e=e w=b' '2026-12-02T08:01:00Z'
Assert-StatusRejection @($first,$invalid) 'The summary accepted journal evidence from an unavailable sample.'
$invalid.description = 'v1 seq=71 c=r j=r n=25 e=e w=b'
Assert-StatusRejection @($first,$invalid) 'The summary accepted a pulse beyond the configured bound.'
$invalid.description = 'v1 seq=2 c=r j=r n=25 e=e w=b'
$invalid.created_at = '2026-12-02T08:00:25Z'
Assert-StatusRejection @($first,$invalid) 'The summary accepted backward service time.'
Write-Host 'Independent MSI status-summary contracts passed.'
