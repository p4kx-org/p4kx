param([Parameter(Mandatory)][string]$Directory)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'release-scan-evidence.ps1')

$version = '0.5.0'
$revision = 'a' * 40
$runId = '123456'
$scanner = Join-Path $PSScriptRoot 'virustotal-scan.ps1'
$assets = Join-Path $Directory 'assets'
New-Item -ItemType Directory -Path $assets -Force | Out-Null
$contract = Get-P4kxPlatformContract
foreach ($row in $contract.targets) {
    foreach ($package in $row.packages) {
        $name = Get-P4kxAssetName -Target $row.target -Version $version -Package $package
        Set-Content -LiteralPath (Join-Path $assets $name) -Value "synthetic bytes for $name" -Encoding utf8NoBOM
    }
}
Set-Content -LiteralPath (Join-Path $assets 'architecture-neutral-addon.zip') -Value 'outside the native scan matrix'
$files = @(Get-P4kxReleaseScanAssets $assets $version | Select-Object -ExpandProperty FullName)
$dmg = Get-P4kxAssetName -Target aarch64-apple-darwin -Version $version -Package dmg
if ($files.Count -ne 13 -or (Join-Path $assets $dmg) -cnotin $files -or
    (Join-Path $assets 'architecture-neutral-addon.zip') -cin $files) {
    throw 'The scan matrix must contain the thirteen native packages including the ARM64 DMG.'
}
$digests = @($files | ForEach-Object {
    (Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash.ToLowerInvariant()
})
$state = @{ mode = 'complete'; requests = 0; uploads = 0; polls = 0; confirmed = 0 }
. (Join-Path $PSScriptRoot 'release-scan-queue.ps1')
. (Join-Path $PSScriptRoot 'test-release-scan-http.ps1')

function Assert-Rejected([scriptblock]$Action, [string]$Message) {
    try { & $Action | Out-Null }
    catch {
        if ($_.Exception.Message -like $Message) { return }
        throw
    }
    throw "The required release policy accepted a rejected fixture: $Message"
}

Invoke-Scan 'complete' 'offline-fixture' $true
$complete = Join-Path $Directory 'complete.json'
Assert-P4kxReleaseScanEvidence $complete $assets $version $revision $runId
if ($state.requests -ne $files.Count) { throw 'Each genuine fixture digest must be queried exactly once.' }
$notes = Get-Content -LiteralPath (Join-Path $Directory 'complete.md') -Raw
if ($notes -notmatch '1 of 14 engines') { throw 'Completed reports retain their actual detection counts.' }

foreach ($uploadMode in @('uploaded', 'wrong-analysis')) {
    $state.mode = $uploadMode
    $state.uploads = 0
    $state.polls = 0
    $state.confirmed = 0
    if ($uploadMode -ceq 'uploaded') {
        Invoke-Scan $uploadMode 'offline-fixture' $true
        Assert-P4kxReleaseScanEvidence (Join-Path $Directory "$uploadMode.json") $assets $version $revision $runId
        if ($state.confirmed -ne 1) { throw 'Uploaded evidence requires the final digest-bound report.' }
    } else {
        Assert-Rejected { Invoke-Scan $uploadMode 'offline-fixture' $true } 'Required VirusTotal reports are missing or pending*'
        $note = Get-Content -LiteralPath (Join-Path $Directory "$uploadMode.md") -Raw
        if ($state.confirmed -ne 0 -or (Test-Path -LiteralPath (Join-Path $Directory "$uploadMode.json")) -or
            $note -notmatch 'invalid poll response') {
            throw 'A foreign analysis cannot authorize a final file report.'
        }
    }
    if ($state.uploads -ne 1 -or $state.polls -ne 1) { throw 'The offline upload must complete the actual analysis request path.' }
}

$state.mode = 'upload-rejected'
foreach ($rejection in @(
    @{ name='request'; code='BadRequestError'; expected='HTTP 400 BadRequestError' }
    @{ name='argument'; code='InvalidArgumentError'; expected='HTTP 400 InvalidArgumentError' }
    @{ name='private'; code='private-upload-token'; expected='HTTP 400' }
    @{ name='invisible'; code="BadRequest`u{00ad}Error"; expected='HTTP 400' }
    @{ name='array'; code=@('BadRequestError'); expected='HTTP 400' }
)) {
    $state.errorCode = $rejection.code
    $case = "rejected-$($rejection.name)"
    Assert-Rejected { Invoke-Scan $case 'offline-fixture' $true } 'Required VirusTotal reports are missing or pending*'
    $note = Get-Content -LiteralPath (Join-Path $Directory "$case.md") -Raw
    if ($state.uploads -ne 1 -or $state.polls -or !$note.Contains("not scanned ($($rejection.expected), failed)") -or
        $note -match 'private-|offline-fixture' -or (Test-Path -LiteralPath (Join-Path $Directory "$case.json"))) {
        throw 'Retain only known error codes without retrying rejected uploads or issuing evidence.'
    }
}

foreach ($mode in @('pending', 'transport', 'wrong-hash', 'invalid', 'wrapped-attributes', 'partial-stats')) {
    $state.mode = $mode
    Assert-Rejected { Invoke-Scan $mode 'offline-fixture' $true } 'Required VirusTotal reports are missing or pending*'
    if ($mode -eq 'transport' -and $state.lookups[$digests[-1]] -ne 4) { throw 'Bound transport retries.' }
    $note = Get-Content -LiteralPath (Join-Path $Directory "$mode.md") -Raw
    if ((Test-Path -LiteralPath (Join-Path $Directory "$mode.json")) -or
        $note -notmatch 'analysis pending|not scanned' -or $note.Contains('offline-fixture')) {
        throw "Required scan case '$mode' lost its diagnostic or admitted incomplete evidence."
    }
}
& $scanner -Path $files -NotePath (Join-Path $Directory 'no-key-entry.md') -ApiKey ''
Assert-Rejected { Invoke-Scan 'no-secret' '' $true } 'Required VirusTotal scan is unavailable*'
if (Test-Path -LiteralPath (Join-Path $Directory 'no-secret.json')) {
    throw 'A missing secret cannot produce scan evidence.'
}
Invoke-Scan 'manual' 'offline-fixture' $false
$manual = Get-Content -LiteralPath (Join-Path $Directory 'manual.md') -Raw
if ($manual -notmatch 'not scanned' -or (Test-Path -LiteralPath (Join-Path $Directory 'manual.json'))) {
    throw 'The manual dry-run diagnostic cannot masquerade as a complete tag scan.'
}

$known = Get-Content -LiteralPath (Join-Path $Directory 'complete.md') -Raw
Set-Content -LiteralPath (Join-Path $Directory 'complete.md') -Value 'stale note'
Assert-P4kxReleaseScanEvidence $complete $assets $version $revision $runId -NotePath (Join-Path $Directory 'complete.md')
if ((Get-Content -LiteralPath (Join-Path $Directory 'complete.md') -Raw) -cne $known) {
    throw 'Tag assembly must derive every public row from the validated reports.'
}
foreach ($mode in 'known-pending','late-report','queued','transient','rate','all-cold') {
    $state.mode = $mode
    Invoke-Scan $mode 'offline-fixture' $true
    Assert-P4kxReleaseScanEvidence (Join-Path $Directory "$mode.json") $assets $version $revision $runId
    switch ($mode) {
        'known-pending' { if ($state.uploads -or $state.now -ne 30) { throw 'Retry a known pending digest without uploading it.' } }
        'late-report' { if ($state.polls -ne 1 -or $state.confirmed -ne 1 -or $state.now -ne 60) { throw 'Wait for the digest after analysis.' } }
        'queued' { if ($state.polls -ne 2 -or $state.confirmed -ne 1) { throw 'Wait for completion.' } }
        'transient' { if ($state.now -ne 30) { throw 'Retry transient errors after backoff.' } }
        'rate' { if ($state.times[1] -lt 75) { throw 'Honor Retry-After across packages.' } }
        'all-cold' { if ($state.uploads -ne 13 -or $state.confirmed -ne 13 -or $state.now -ne 30) { throw 'Overlap server analyses in one worker.' } }
    }
}
$state.mode = 'queued-slow'
Invoke-Scan 'queued-slow' 'offline-fixture' $true 4800
if ($state.uploads -ne 13 -or $state.confirmed -ne 13 -or
    ($state.firstPolls -join ',') -cne '500,750,780') {
    throw 'Poll the first queued analysis before a fourth long upload consumes its deadline.'
}
Assert-P4kxReleaseScanEvidence (Join-Path $Directory 'queued-slow.json') $assets $version $revision $runId
$state.mode = 'empty-pending'
Invoke-Scan 'empty-pending' 'offline-fixture' $true
if ($state.uploads -or $state.lookups[$digests[-1]] -ne 2 -or $state.now -ne 30) {
    throw 'An empty statistics object must wait for the digest without uploading the known file.'
}
Assert-P4kxReleaseScanEvidence (Join-Path $Directory 'empty-pending.json') $assets $version $revision $runId
$state.mode = 'slow-uploads'
Invoke-Scan 'slow-uploads' 'offline-fixture' $true 4800
if ($state.uploads -ne 13 -or $state.confirmed -ne 13) { throw 'Long uploads starved earlier pending analyses.' }
Assert-P4kxReleaseScanEvidence (Join-Path $Directory 'slow-uploads.json') $assets $version $revision $runId
$future = [DateTimeOffset]::UtcNow.AddMinutes(2)
$dateHeader = [Net.Http.Headers.RetryConditionHeaderValue]::new($future)
if ((Get-P4kxRetryDelay $dateHeader) -lt 110) { throw 'Honor an HTTP date as well as delta seconds.' }
foreach ($mode in 'clock-get','clock-upload','pending','denied','quota','ambiguous') {
    $state.mode = $mode
    $case = "bounded-$mode"
    $budget = if ($mode -eq 'ambiguous') { 500 } else { 50 }
    Assert-Rejected { Invoke-Scan $case 'offline-fixture' $true $budget } 'Required VirusTotal reports are missing or pending*'
    $note = Get-Content -LiteralPath (Join-Path $Directory "$case.md") -Raw
    if ((Test-Path -LiteralPath (Join-Path $Directory "$case.json")) -or
        $note -match 'private-|offline-fixture' -or $note -notmatch 'not scanned') {
        throw 'A partial run must retain only sanitized diagnostics.'
    }
    if ($mode -ne 'denied' -and $note -notmatch '1 of 14 engines') { throw 'Preserve completed rows.' }
    switch ($mode) {
        'pending' { if ($state.now -ne 50) { throw 'Clip waits to the remaining budget.' } }
        'denied' { if ($state.requests -ne 1) { throw 'Stop after rejected credentials.' } }
        'quota' { if ($state.now -ne 0) { throw 'Do not sleep beyond the global budget.' } }
        'clock-upload' { if ($state.uploads) { throw 'Do not start a shortened POST.' } }
        'ambiguous' { if ($state.uploads -ne 1) { throw 'Do not repeat uncertain uploads.' } }
    }
}
$plain = [IO.File]::ReadAllBytes($files[-1])
try {
    $stream = [IO.File]::OpenWrite($files[-1])
    try { $stream.SetLength(32MB + 1) } finally { $stream.Dispose() }
    $digests[-1] = (Get-FileHash $files[-1]).Hash.ToLowerInvariant()
    $state.mode = 'uploaded'
    Invoke-Scan 'large' 'offline-fixture' $true
    if ($state.tickets -ne 1 -or $state.uploads -ne 1) { throw 'Large packages require an upload endpoint.' }
    $state.mode = 'foreign-url'
    Assert-Rejected { Invoke-Scan 'foreign' 'offline-fixture' $true } 'Required VirusTotal reports are missing or pending*'
    if ($state.uploads) { throw 'Do not transmit credentials to a foreign endpoint.' }
} finally {
    [IO.File]::WriteAllBytes($files[-1], $plain)
    $digests[-1] = (Get-FileHash $files[-1]).Hash.ToLowerInvariant()
}

$original = Get-Content -LiteralPath $complete -Raw
$mutant = Join-Path $Directory 'mutant.json'
foreach ($mutate in @(
    { param($proof) $proof.rows = @($proof.rows | Select-Object -Skip 1) },
    { param($proof) $proof.rows[0] = @($proof.rows[0]) },
    { param($proof) $proof.rows[-1].name = $proof.rows[0].name },
    { param($proof) $proof.rows[-1].name = 'architecture-neutral-addon.zip' },
    { param($proof) $proof.rows[0].sha256 = 'f' * 64 },
    { param($proof) $proof.rows[0].engines = 0 },
    { param($proof) $proof.rows[0].engines = '14' },
    { param($proof) $proof.rows[0].flagged = $true },
    { param($proof) $proof.rows[0].flagged = 1.0 },
    { param($proof) $proof.rows[0].flagged = -1 },
    { param($proof) $proof.rows[0].flagged = $proof.rows[0].engines + 1 },
    { param($proof) $proof.version += [char]0 },
    { param($proof) $proof.run_id = [long]$proof.run_id },
    { param($proof) $proof.revision = 'b' * 40 },
    { param($proof) $proof.run_id = '123457' },
    { param($proof) $proof.version = '0.5.1' }
)) {
    $proof = $original | ConvertFrom-Json
    & $mutate $proof
    $proof | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $mutant -Encoding utf8NoBOM
    Assert-Rejected { Assert-P4kxReleaseScanEvidence $mutant $assets $version $revision $runId } 'VirusTotal evidence*'
}
foreach ($json in @(
    "[$original]",
    ($original.Replace('"schema":', '"SCHEMA":')),
    ($original.Replace('"name":', '"Name":')),
    ($original.Replace('"schema":', '"schema": 2, "schema":')),
    ($original.Replace('"sha256":', '"sha256": "wrong", "sha\u003256":'))
)) {
    if ($json -ceq $original) { throw 'Expected a changed JSON scan fixture.' }
    Set-Content -LiteralPath $mutant -Value $json -Encoding utf8NoBOM
    Assert-Rejected { Assert-P4kxReleaseScanEvidence $mutant $assets $version $revision $runId } 'VirusTotal evidence*'
}
Assert-Rejected { Assert-P4kxReleaseScanEvidence (Join-Path $Directory 'missing.json') $assets $version $revision $runId } '*missing.json*'
Add-Content -LiteralPath $files[0] -Value 'changed package bytes'
Assert-Rejected { Assert-P4kxReleaseScanEvidence $complete $assets $version $revision $runId } 'VirusTotal evidence does not identify the exact bytes*'

$workflow = Get-Content -LiteralPath (Join-Path $PSScriptRoot '../workflows/release.yml') -Raw
$assemble = [regex]::Match($workflow, '(?ms)^  assemble:\s*\r?\n(.*?)^  publish:')
if (-not $assemble.Success -or
    $assemble.Value -notmatch "needs\.scan\.result == 'success'" -or
    $assemble.Value -notmatch 'artifact-ids: \$\{\{ needs\.scan\.outputs\.report-id \}\}' -or
    $workflow -notmatch 'name: virustotal-note-\$\{\{ github\.run_attempt \}\}' -or
    $workflow -notmatch 'report-id: \$\{\{ steps\.report\.outputs\.artifact-id \}\}' -or
    $assemble.Value -notmatch '(?s)Assert-P4kxReleaseScanEvidence.*assemble-release\.ps1' -or
    $workflow -notmatch 'continue-on-error: \$\{\{ github\.ref_type != ''tag''' -or
    $workflow -notmatch '(?m)^    needs: \[prepare, assemble\]\r?$') {
    throw 'The required scan must gate tag assembly before the publishing dependency can succeed.'
}
Write-Output 'Native release scan evidence and dry-run policies passed offline.'
