function Read-P4kxMsiSummaryZipJson {
    param([IO.Compression.ZipArchive]$Archive, [string]$Name, [int]$MaximumBytes, [switch]$WithDigest, [switch]$SingleObject)

    if ($SingleObject -and ($Archive.Entries.Count -ne 1 -or !$Archive.Entries[0].FullName.Equals($Name))) { return }
    $entries = @($Archive.Entries | Where-Object { $_.FullName -ceq $Name })
    if ($entries.Count -ne 1 -or $entries[0].Length -lt 1 -or $entries[0].Length -gt $MaximumBytes) { return }
    $bytes = [byte[]]::new([int]$entries[0].Length)
    $stream = $null
    try {
        $stream = $entries[0].Open()
        $stream.ReadExactly($bytes, 0, $bytes.Length)
        if ($stream.ReadByte() -ne -1) { return }
        $utf8 = [Text.UTF8Encoding]::new($false, $true)
        $json = $utf8.GetString($bytes)
        if ($SingleObject) {
            $settings = [Newtonsoft.Json.Linq.JsonLoadSettings]::new()
            $settings.DuplicatePropertyNameHandling = 'Error'
            [void][Newtonsoft.Json.Linq.JObject]::Parse($json, $settings)
        }
        $record = $json | ConvertFrom-Json -AsHashtable -DateKind String -ErrorAction Stop
        if ($WithDigest -and $record) {
            $sha256 = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()
            return @{record=$record; sha256=$sha256}
        }
        return $record
    } catch {
        return
    } finally {
        if ($stream) { $stream.Dispose() }
    }
}

function ConvertFrom-P4kxMsiSummaryPreFinishArchive {
    param([byte[]]$Wire)

    if ($Wire.Length -lt 1 -or $Wire.Length -gt 64KB) { return }
    $memory = [IO.MemoryStream]::new($Wire, $false)
    $archive = $null
    try {
        $archive = [IO.Compression.ZipArchive]::new($memory, [IO.Compression.ZipArchiveMode]::Read)
        $relay = Read-P4kxMsiSummaryZipJson $archive 'relay-status.json' 2048
        $checkpoints = @(foreach ($sequence in 3, 2, 1) {
            $name = 'checkpoints/{0:d2}/checkpoint.json' -f $sequence
            $anchored = Read-P4kxMsiSummaryZipJson $archive $name 16KB -WithDigest
            if ($anchored) { @{sequence=$sequence; record=$anchored.record; sha256=$anchored.sha256} }
        })
        if ($relay -or $checkpoints.Count -gt 0) {
            $installed = Read-P4kxMsiSummaryZipJson $archive 'checkpoints/03/installed-runtime.json' 4KB
            return @{relay=$relay; checkpoints=$checkpoints; installed_runtime=$installed}
        }
    } catch {
        return
    } finally {
        if ($archive) { $archive.Dispose() }
        $memory.Dispose()
    }
}

function Read-P4kxMsiSummaryPreFinishEvidence {
    param([string]$Repository, $Artifact)

    $bytes = Read-P4kxMsiSummaryArtifactBytes $Repository $Artifact 64KB
    if ($null -eq $bytes) { return }
    $evidence = ConvertFrom-P4kxMsiSummaryPreFinishArchive $bytes
    if (!$evidence) { Write-Warning "MSI artifact $($Artifact.id) has no readable pre-Finish evidence." }
    return $evidence
}

function ConvertTo-P4kxMsiSummaryCheckpoint {
    param($Record, [string]$Revision, [string]$Run, [string]$Attempt, [string]$Target, [int]$Sequence)

    if ($Record -isnot [Collections.IDictionary] -or !(Test-P4kxMsiSummaryNumber $Record.schema 1 1) -or
        !(Test-P4kxMsiSummaryNumber $Record.sequence $Sequence $Sequence)) { return }
    foreach ($key in @('role', 'mode', 'revision', 'run', 'attempt', 'target', 'request_sha256')) {
        if ($Record[$key] -isnot [string]) { return }
    }
    if ($Record.role -cne 'native-msi-observer-checkpoint' -or $Record.mode -cne 'Lifecycle' -or
        $Record.revision -cne $Revision -or $Record.run -cne $Run -or
        $Record.attempt -cne $Attempt -or $Record.target -cne $Target -or
        $Record.request_sha256 -cnotmatch '^[0-9a-f]{64}\z' -or
        $Record.completed_success -isnot [bool] -or $Record.completed_success -or
        $Record.native_completion_unproven -isnot [bool] -or !$Record.native_completion_unproven -or
        $Record.mutation_authority -isnot [bool] -or $Record.mutation_authority) { return }

    $observed = ConvertFrom-P4kxMsiSummaryUtc $Record.observed_utc
    $journal = $Record.journal
    if ($null -eq $observed -or $journal -isnot [Collections.IDictionary] -or
        $journal.present -isnot [bool] -or !$journal.present -or $journal.complete -isnot [bool]) { return }
    $event = Get-P4kxMsiJournalBoundary $journal $observed
    if (!$event) { return }
    return @{at=$event.at; text=('Pre-Finish checkpoint {0:d2}, {1}, {2}' -f $Sequence, $event.utc, $event.phase)
        request_sha256=$Record.request_sha256}
}

function Get-P4kxMsiSummaryPreFinishObservations {
    param($Evidence, [string]$Revision, [string]$Run, [string]$Attempt, [string]$Target)

    $relay = ConvertTo-P4kxMsiSummaryRelayStatus $Evidence.relay $Revision $Run $Attempt $Target
    if ($relay) { @{at=(ConvertFrom-P4kxMsiSummaryUtc $Evidence.relay.observed_utc); text=$relay} }
    foreach ($checkpoint in $Evidence.checkpoints) {
        $event = ConvertTo-P4kxMsiSummaryCheckpoint $checkpoint.record $Revision $Run $Attempt $Target $checkpoint.sequence
        if (!$event) { continue }
        $event
        if ($checkpoint.sequence -eq 3) {
            ConvertTo-P4kxMsiSummaryInstalledRuntime $Evidence.installed_runtime $checkpoint $event
        }
        break
    }
}

function ConvertTo-P4kxMsiSummaryRelayStatus {
    param($Record, [string]$Revision, [string]$Run, [string]$Attempt, [string]$Target)

    $observed = Get-P4kxMsiRelayStatusTime $Record $Revision $Run $Attempt $Target
    if ($null -eq $observed) { return }
    $time = $observed.UtcDateTime.ToString("yyyy-MM-dd HH:mm:ss 'UTC'", [Globalization.CultureInfo]::InvariantCulture)
    return "Pre-Finish relay $time, $($Record.phase), request $($Record.request_status), last upload $($Record.last_result), $($Record.failed_uploads)/$($Record.publish_attempt) failed"
}

function Get-P4kxMsiRelayStatusTime {
    param($Record, [string]$Revision, [string]$Run, [string]$Attempt, [string]$Target)

    $keys = @('schema', 'role', 'revision', 'run', 'attempt', 'target', 'phase', 'publish_attempt',
        'last_result', 'failed_uploads', 'request_status', 'observed_utc', 'diagnostic_only',
        'native_completion_unproven', 'mutation_authority')
    if ($Record -isnot [Collections.IDictionary] -or $Record.Count -ne $keys.Count -or
        @($Record.Keys | Where-Object { $_ -cnotin $keys }).Count -ne 0) { return }
    foreach ($key in @('role', 'revision', 'run', 'attempt', 'target', 'phase', 'last_result', 'request_status')) {
        if ($Record[$key] -isnot [string]) { return }
    }
    if (!(Test-P4kxMsiSummaryNumber $Record.schema 1 1) -or $Record.role -cne 'native-msi-relay-status' -or
        $Record.revision -cne $Revision -or $Record.run -cne $Run -or
        $Record.attempt -cne $Attempt -or $Record.target -cne $Target -or
        $Record.phase -cnotin @('launcher-entered', 'launcher-failed', 'relay-entered', 'relay-failed', 'publish-entered', 'publish-returned') -or
        $Record.last_result -cnotin @('not-attempted', 'uploaded', 'failed', 'timed-out', 'oversized') -or
        $Record.request_status -cnotin @('pending', 'bound', 'unreadable') -or
        !(Test-P4kxMsiSummaryNumber $Record.publish_attempt 224) -or
        !(Test-P4kxMsiSummaryNumber $Record.failed_uploads $Record.publish_attempt) -or
        $Record.diagnostic_only -isnot [bool] -or !$Record.diagnostic_only -or
        $Record.native_completion_unproven -isnot [bool] -or !$Record.native_completion_unproven -or
        $Record.mutation_authority -isnot [bool] -or $Record.mutation_authority) { return }
    return ConvertFrom-P4kxMsiSummaryUtc $Record.observed_utc
}

function Read-P4kxMsiRelayStatus {
    param([string]$Path, [Collections.IDictionary]$Identity)

    if (![IO.File]::Exists($Path)) { return }
    $stream = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::Read -bor [IO.FileShare]::Delete))
    try {
        $length = $stream.Length
        if ($length -lt 1 -or $length -gt 2048) { throw 'Relay status is empty or oversized.' }
        $bytes = [byte[]]::new([int]$length)
        $stream.ReadExactly($bytes, 0, $bytes.Length)
        if ($stream.ReadByte() -ne -1) { throw 'Relay status exceeded its checked size.' }
    } finally { $stream.Dispose() }
    $utf8 = [Text.UTF8Encoding]::new($false, $true)
    $record = $utf8.GetString($bytes) | ConvertFrom-Json -AsHashtable -DateKind String -ErrorAction Stop
    if (Get-P4kxMsiRelayStatusTime $record $Identity.revision $Identity.run $Identity.attempt $Identity.target) {
        return $record
    }
    throw 'Relay status identity or fields did not validate.'
}

function Copy-P4kxMsiRelayStatus {
    param([string]$Destination)

    $identity = @{revision=$env:GITHUB_SHA; run=$env:GITHUB_RUN_ID; attempt=$env:GITHUB_RUN_ATTEMPT; target=$env:P4KX_TARGET}
    try {
        $record = Read-P4kxMsiRelayStatus (Join-Path $env:P4KX_PACKAGE_TASK 'finish-relay/relay-status.json') $identity
        if ($record) { [IO.File]::WriteAllText($Destination, ($record | ConvertTo-Json -Compress)) }
    } catch { Write-Warning "Native relay status unavailable ($($_.Exception.GetType().Name))." }
}

function Test-P4kxMsiSummaryIdentity {
    param($Record, [string]$Revision, [string]$Run, [string]$Attempt, [string]$Target, [string[]]$Keys)

    if ($Record -isnot [Collections.IDictionary] -or $Record.Count -ne $Keys.Count -or
        @($Record.Keys | Where-Object { $_ -cnotin $Keys }).Count -ne 0 -or
        !(Test-P4kxMsiSummaryNumber $Record.schema 1 1)) { return $false }
    foreach ($key in @('role', 'revision', 'run', 'attempt', 'target', 'request_sha256', 'launch_sha256', 'stage', 'status')) {
        if ($Record[$key] -isnot [string]) { return $false }
    }
    return $Record.revision -ceq $Revision -and $Record.run -ceq $Run -and $Record.attempt -ceq $Attempt -and
        $Record.target -ceq $Target -and $Record.request_sha256 -cmatch '^[0-9a-f]{64}\z' -and
        $Record.launch_sha256 -cmatch '^[0-9a-f]{64}\z'
}

function ConvertTo-P4kxMsiSummaryWaitBinding {
    param($Record, [string]$Revision, [string]$Run, [string]$Attempt, [string]$Target, [string[]]$RequestDigests)

    $keys = @('schema', 'role', 'revision', 'run', 'attempt', 'target', 'request_sha256', 'launch_sha256',
        'sequence', 'stage', 'status', 'at_utc', 'collection_cutoff_utc')
    if (!(Test-P4kxMsiSummaryIdentity $Record $Revision $Run $Attempt $Target $keys) -or
        $Record.role -cne 'native-msi-finish-stamp' -or !(Test-P4kxMsiSummaryNumber $Record.sequence 6 6) -or
        $Record.stage -cne 'wait' -or $Record.status -cne 'enter' -or
        $RequestDigests.Count -gt 1 -or ($RequestDigests.Count -eq 1 -and $Record.request_sha256 -cnotin $RequestDigests)) { return }
    $entered = ConvertFrom-P4kxMsiSummaryUtc $Record.at_utc
    $cutoff = ConvertFrom-P4kxMsiSummaryUtc $Record.collection_cutoff_utc
    if ($null -eq $entered -or $null -eq $cutoff -or $entered -gt $cutoff -or
        $cutoff -gt [DateTimeOffset]::MaxValue.AddMinutes(-1) -or ($cutoff - $entered).TotalMinutes -gt 35) { return }
    return @{request_sha256=$Record.request_sha256; launch_sha256=$Record.launch_sha256
        entered=$entered; deadline=$cutoff.AddMinutes(1)}
}

function ConvertTo-P4kxMsiSummaryWaitObservation {
    param($Record, $Binding, [string]$Phase, [string]$Revision, [string]$Run, [string]$Attempt, [string]$Target)

    $keys = @('schema', 'role', 'revision', 'run', 'attempt', 'target', 'request_sha256', 'launch_sha256',
        'stage', 'status', 'observed_utc', 'binding_unproven', 'completed_success',
        'native_completion_unproven', 'mutation_authority')
    if (!(Test-P4kxMsiSummaryIdentity $Record $Revision $Run $Attempt $Target $keys) -or
        $Record.role -cne 'native-msi-observer-progress' -or "$($Record.stage)-$($Record.status)" -cne $Phase -or
        $Record.request_sha256 -cne $Binding.request_sha256 -or $Record.launch_sha256 -cne $Binding.launch_sha256 -or
        $Record.binding_unproven -isnot [bool] -or !$Record.binding_unproven -or
        $Record.completed_success -isnot [bool] -or $Record.completed_success -or
        $Record.native_completion_unproven -isnot [bool] -or !$Record.native_completion_unproven -or
        $Record.mutation_authority -isnot [bool] -or $Record.mutation_authority) { return }
    $observed = ConvertFrom-P4kxMsiSummaryUtc $Record.observed_utc
    if ($null -eq $observed -or $observed -lt $Binding.entered -or $observed -gt $Binding.deadline) { return }
    $date = $observed.UtcDateTime.ToString("yyyy-MM-dd HH:mm:ss.fff 'UTC'", [Globalization.CultureInfo]::InvariantCulture)
    return @{at=$observed; text="Wait worker $date, $($Record.stage)/$($Record.status)"}
}

function Get-P4kxMsiSummaryWaitObservation {
    param($Artifacts, [string]$Revision, [string]$Run, [string]$Attempt, [string]$Target,
        [string[]]$RequestDigests, [scriptblock]$ReadEvidence)

    $prefix = "windows-msi-finish-relay-$Run-$Attempt-$Target"
    $phases = @('Binding-begin', 'Binding-end', 'Poll-begin', 'FirstProbe-begin', 'FirstProbe-end',
        'Poll-end', 'Digest-begin', 'Digest-end', 'Receipt-begin', 'Receipt-end')
    $names = @($phases | ForEach-Object { "$prefix-worker-finishWait$_.json" })
    $pattern = '^(?:' + (($names | ForEach-Object { [regex]::Escape($_) }) -join '|') + ')\z'
    $candidates = @(Find-P4kxWindowsSummaryArtifacts $Artifacts ([long]$Run) $pattern |
        Sort-Object -Property @{ Expression = { [array]::IndexOf($names, $_.name) } }, id -Descending |
        Select-Object -First 3)
    if ($candidates.Count -eq 0) { return }
    $enters = @(Find-P4kxWindowsSummaryArtifacts $Artifacts ([long]$Run) ('^' + [regex]::Escape("$prefix-06.json") + '\z'))
    if ($enters.Count -ne 1) { return }
    $binding = ConvertTo-P4kxMsiSummaryWaitBinding (& $ReadEvidence $enters[0]) $Revision $Run $Attempt $Target $RequestDigests
    if (!$binding) { return }
    foreach ($candidate in $candidates) {
        $phase = 'finishWait' + $phases[[array]::IndexOf($names, $candidate.name)]
        $observation = ConvertTo-P4kxMsiSummaryWaitObservation (& $ReadEvidence $candidate) $binding $phase $Revision $Run $Attempt $Target
        if ($observation) { return $observation + @{id=$candidate.id} }
    }
}
