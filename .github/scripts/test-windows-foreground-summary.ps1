# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

function New-ForegroundZip([string]$Name, [string]$Json, [switch]$Extra) {
    $memory = [IO.MemoryStream]::new()
    try {
        $zip = [IO.Compression.ZipArchive]::new($memory, [IO.Compression.ZipArchiveMode]::Create, $true)
        try {
            $writer = [IO.StreamWriter]::new($zip.CreateEntry($Name).Open())
            try { $writer.Write($Json) } finally { $writer.Dispose() }
            if ($Extra) { [void]$zip.CreateEntry('extra.json') }
        } finally { $zip.Dispose() }
        return ,$memory.ToArray()
    } finally { $memory.Dispose() }
}

function Set-ForegroundArchive($Artifact, [byte[]]$Bytes) {
    $script:archives[[string]$Artifact.id] = $Bytes
    $Artifact.size_in_bytes = $Bytes.Length
    $Artifact.digest = 'sha256:' + [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($Bytes)).ToLowerInvariant()
}

function New-P4kxMsiSummaryClient { return [Net.Http.HttpClient]::new() }

function Get-P4kxMsiArtifactResponse($Client, $Uri, $Cancellation) {
    if (!$Cancellation.CanBeCanceled -or $Uri -cnotmatch '^https://api\.github\.com/repos/p4kx-org/p4kx/actions/artifacts/([0-9]+)/zip\z') {
        throw 'Unexpected summary download.'
    }
    $id = $Matches[1]
    $script:requested.Add($id)
    $response = [Net.Http.HttpResponseMessage]::new([Net.HttpStatusCode]::OK)
    $response.Content = [Net.Http.ByteArrayContent]::new($script:archives[$id])
    return $response
}

function New-ForegroundSample([string]$Attempt, [int]$Sequence) {
    $record = @{
        schema=1; run='42'; attempt=$Attempt; target=$target; revision=$env:GITHUB_SHA; scenario='Product'
        diagnostic_only=$true; native_completion_unproven=$true; mutation_authority=$false
        observed_utc='2026-12-04T14:30:39.203Z'
        journal=@{
            status='observed'; events=401; active=@('worker','lifecycle/rollback','msiexec/wait')
            trailing_incomplete=$false; last_progress_age_ms=2130
            recent=@(@{sequence=401; phase='msiexec/wait'; status='begin'; elapsed_ms=38512})
        }
    }
    if ($Sequence) {
        $record.role = 'native-msi-foreground-progress'
        $record.sequence = $Sequence
    } else {
        $record.role = 'native-msi-foreground-return'
        $record.shell_exit_code = 0
        $record.shell_signal = $null
        $record.proof_file = 'present'
        $record.journal = @{status='unreadable'}
    }
    return $record
}

function Initialize-ForegroundArchives($Artifacts) {
    $script:archives = @{}
    $script:requested = [Collections.Generic.List[string]]::new()
    foreach ($artifact in $Artifacts) {
        if ($artifact.id -notin 28,33,36,37,38) { continue }
        $parts = $artifact.name.Split('-')
        $sequence = if ($parts[2] -ceq 'progress') { [int]$parts[-1] } else { 0 }
        $record = New-ForegroundSample $parts[3] $sequence
        if ($artifact.id -eq 38) {
            $record.shell_exit_code = $null
            $record.shell_signal = 'SIGTERM'
            $record.proof_file = 'missing'
        }
        Set-ForegroundArchive $artifact (New-ForegroundZip "$($parts[2]).json" ($record | ConvertTo-Json -Depth 8))
    }
}

function Test-ForegroundSampling($Artifact, $Identity) {
    $sample = New-ForegroundSample '2' 10
    $sample.sampling = @{
        elapsed_ms = 21903; available_mib = 0
        previous = @{sequence=9; status='timeout'; duration_ms=10008; unconfirmed=2}
    }
    $render = {
        Set-ForegroundArchive $Artifact (New-ForegroundZip 'progress.json' ($sample | ConvertTo-Json -Depth 8))
        Format-P4kxForegroundSample $Artifact $Identity 10
    }
    $text = & $render
    Assert-Summary ($text.Contains('observer +21903 ms, available RAM 0 MiB') -and
        $text.Contains('transfer 9 timeout in 10008 ms, 2 unconfirmed through 9')) 'Missing bounded sampling context.'
    $sample.sampling.Remove('available_mib')
    $sample.sampling.previous.status = 'acknowledged'
    $text = & $render
    Assert-Summary ($text.Contains('transfer 9 acknowledged') -and !$text.Contains('available RAM')) 'Missing memory must not become zero.'
    foreach ($edit in @(
        {$s.elapsed_ms='123'}, {$s.elapsed_ms=1800001}, {$s.available_mib=-1}, {$s.available_mib=4294967296L},
        {$s.available_mib=@('private')}, {$s.previous.sequence=8}, {$s.previous.duration_ms=21904},
        {$s.previous.status='timeout|private'}, {$s.previous.unconfirmed=9}, {$s.previous.unconfirmed=0.5},
        {$s.previous.status='failed';$s.previous.unconfirmed=0}, {$s.previous='private'}
    )) {
        $s = @{elapsed_ms=21903; previous=@{sequence=9; status='acknowledged'; duration_ms=250; unconfirmed=0}}
        & $edit
        $sample.sampling = $s
        $text = & $render
        Assert-Summary ($text.Contains('401 events') -and $text -cnotmatch 'observer|private|transfer') "Invalid context leaked or hid the journal for $edit."
    }
    $sample.sampling = @{elapsed_ms=100}
    Assert-Summary ((& $render).Contains('observer +100 ms')) 'A partial observation must remain readable.'
}

function Test-ForegroundRejections {
    $identity = @{
        run='42'; attempt='2'; target=$target; scenario='Product'; revision=$env:GITHUB_SHA
        suffix="2-$target-Product"; clock=[Diagnostics.Stopwatch]::StartNew()
    }
    $artifact = @{id=80L; name="windows-msi-progress-2-$target-Product-010"}
    Test-ForegroundSampling $artifact $identity
    $invalid = ' (details unavailable)'
    $valid = New-ForegroundSample '2' 10 | ConvertTo-Json -Depth 8 -Compress
    foreach ($bytes in @(
        (New-ForegroundZip 'progress.json' $valid -Extra)
        (New-ForegroundZip '../progress.json' $valid)
        (New-ForegroundZip 'progress.json' ($valid + (' ' * 8192)))
        (New-ForegroundZip 'progress.json' "[$valid]")
        (New-ForegroundZip 'progress.json' ('{"run":"43",' + $valid.Substring(1)))
        ([byte[]]@(1,2,3))
    )) {
        Set-ForegroundArchive $artifact $bytes
        Assert-Summary ((Format-P4kxForegroundSample $artifact $identity 10) -ceq $invalid) 'Unexpected foreground archive accepted.'
    }
    foreach ($edit in @(
        {$r.run='43'}, {$r.attempt='1'}, {$r.target='aarch64-pc-windows-msvc'}, {$r.revision='b'*40},
        {$r.scenario='Path'}, {$r.sequence=11}, {$r.role='native-msi-foreground-return'},
        {$r.diagnostic_only='true'}, {$r.mutation_authority=$true}, {$r.native_completion_unproven=$false},
        {$r.observed_utc='[link](private)'}, {$r.journal.recent[0].phase='worker|private'},
        {$r.journal.recent[0].sequence=400}, {$r.journal.last_progress_age_ms=-1}
    )) {
        $r = New-ForegroundSample '2' 10
        & $edit
        Set-ForegroundArchive $artifact (New-ForegroundZip 'progress.json' ($r | ConvertTo-Json -Depth 8))
        Assert-Summary ((Format-P4kxForegroundSample $artifact $identity 10) -ceq $invalid) "Unexpected sample accepted for $edit."
    }
    Set-ForegroundArchive $artifact (New-ForegroundZip 'progress.json' $valid)
    $count = $script:requested.Count
    $identity.clock = @{Elapsed=[TimeSpan]::FromMinutes(1)}
    Assert-Summary ((Format-P4kxForegroundSample $artifact $identity 10) -ceq $invalid -and
        $script:requested.Count -eq $count) 'Exhausting the shared budget must prevent further downloads.'
    $identity.clock = [Diagnostics.Stopwatch]::StartNew()
    $artifact.digest = 'sha256:' + ('0' * 64)
    Assert-Summary ((Format-P4kxForegroundSample $artifact $identity 10 3>$null) -ceq $invalid) 'A mismatched digest must fail closed.'
    $artifact.name = "windows-msi-return-2-$target-Product"
    $r = New-ForegroundSample '2' 10
    $r.journal.active = @()
    $r.journal.recent[-1].phase = 'worker'
    $r.journal.recent[-1].status = 'end'
    $returned = New-ForegroundSample '2' 0
    $returned.journal = $r.journal
    $returned.sampling = @{
        elapsed_ms=820000; previous=@{sequence=64; status='failed'; duration_ms=120; unconfirmed=4}
    }
    Set-ForegroundArchive $artifact (New-ForegroundZip 'return.json' ($returned | ConvertTo-Json -Depth 8))
    $text = Format-P4kxForegroundSample $artifact $identity
    Assert-Summary ($text.Contains('last worker/end') -and $text.Contains('transfer 64 failed in 120 ms')) 'Return details must preserve the final event and last settled transfer.'
    foreach ($edit in @({$r.shell_signal='SIG|private'}, {$r.shell_exit_code='0'}, {$r.proof_file='success'}, {$r.sequence=1})) {
        $r = New-ForegroundSample '2' 0
        & $edit
        Set-ForegroundArchive $artifact (New-ForegroundZip 'return.json' ($r | ConvertTo-Json -Depth 8))
        Assert-Summary ((Format-P4kxForegroundSample $artifact $identity) -ceq $invalid) "Unexpected return accepted for $edit."
    }
}
