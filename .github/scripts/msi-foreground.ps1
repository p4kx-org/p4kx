param(
    [Parameter(Mandatory)][string]$Invocation,
    [ValidateNotNullOrEmpty()][ValidatePattern('^[a-f0-9]{64}$')][string]$ExpectedProofSha256
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-foreground-evidence.ps1')

if ($env:MSI_COMPARISON_LEG -or $env:P4KX_MSI_SYNC_TRACE -eq 'true') { throw 'Manual comparison cannot supply foreground release evidence.' }
Assert-P4kxNativeHost (Get-P4kxPlatform -Target $env:P4KX_TARGET)
$parameters = Read-P4kxForegroundRecord $Invocation
if ($PSBoundParameters.ContainsKey('ExpectedProofSha256')) {
    return Read-P4kxBoundForegroundProof $Invocation $parameters $ExpectedProofSha256
}

Assert-P4kxMsiStepAdmission $env:P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC $env:P4KX_MSI_STEP_MINUTES $env:P4KX_MSI_STEP_COMPUTED_AT_UTC
$directory = $parameters.OutputDirectory
foreach ($name in @('diagnostics','installer.json','installed','foreground-proof.json')) {
    if (Test-Path -LiteralPath (Join-Path $directory $name)) { throw "Foreground MSI requires fresh output. Found $name." }
}
$admitted = Get-P4kxForegroundAdmission $Invocation $parameters
$console = @{}
$progress = New-P4kxForegroundProgress $console
Write-Host "Starting the bounded native MSI lifecycle for $env:P4KX_TARGET. Console phases are sampled. Completion requires cleanup and a successful worker return."
$began = [DateTimeOffset]::UtcNow.ToString('o')
try {
    Invoke-P4kxMsiDiagnosticWorker (Join-Path $PSScriptRoot 'check-msi.ps1') $parameters -OnProgress $progress
} catch {
    $failure = $_
    try {
        $journal = Read-P4kxMsiPhaseJournal (Join-Path $directory 'diagnostics/phase-journal.jsonl')
        Write-Warning "MSI completion unproven. Last journal event $($journal.events) $($journal.last_event.phase) $($journal.last_event.status). Active phases $($journal.active -join ', ')."
    } catch { Write-Warning "MSI journal unavailable or invalid. $($_.Exception.Message)" }
    throw $failure
} finally {
    if ($console.pending.IsFaulted) { Write-Warning "MSI console sampling failed. $($console.pending.Exception.GetType().Name)" }
}
$returned = [DateTimeOffset]::UtcNow.ToString('o')
$proof = Get-P4kxForegroundProof $Invocation $parameters $PID $began $returned
foreach ($key in $admitted.Keys) {
    if ($proof.sha256[$key] -cne $admitted[$key]) { throw "MSI admission changed during execution at $key." }
}
$path = Join-Path $directory 'foreground-proof.json'
$proof | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $path -Encoding utf8NoBOM
"proof_sha256=$(Get-P4kxForegroundDigest $path)" >> $env:GITHUB_OUTPUT
Write-Host "Native MSI worker returned successfully after cleanup. Checked $($proof.events) journal events and all admitted input digests."
