param([Parameter(Mandatory)][string]$Directory)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'macos-dmg-image.ps1')
$root = [IO.Path]::GetFullPath($Directory)
$null = New-Item -ItemType Directory -Path $root
$emitter = Join-Path $root 'native-streams.ps1'
@'
param([int]$ExitCode, [string]$OutputLine, [string]$ErrorLine, [string]$LastErrorLine)
if ($OutputLine) { [Console]::Out.WriteLine($OutputLine) }
if ($ErrorLine) { [Console]::Error.WriteLine($ErrorLine) }
if ($LastErrorLine) { [Console]::Error.WriteLine($LastErrorLine) }
exit $ExitCode
'@ | Set-Content -LiteralPath $emitter -Encoding utf8NoBOM

function /usr/bin/hdiutil {
    $current = $script:fixture
    $attempt = $current.attempts++
    $expected = @('create', '-srcfolder', $current.source, '-size', '66m', '-volname', 'P4KX', '-fs', 'APFS', '-format', 'UDZO', $current.unsigned)
    if (($args -join [char]0) -cne ($expected -join [char]0) -or $attempt -ge $current.responses.Count) {
        throw 'Unexpected DMG creation invocation.'
    }
    if ([IO.Path]::Exists($current.unsigned)) { throw 'A previous partial image survived an admitted retry.' }
    $response = $current.responses[$attempt]
    $contents = if ($response.exitCode -eq 0) { 'complete image' } else { 'private partial image' }
    [IO.File]::WriteAllText($current.unsigned, $contents)
    if ($current.collision) { [IO.File]::WriteAllText($current.final, 'existing destination') }
    $nativeArgs = @('-NoLogo', '-NoProfile', '-NonInteractive', '-File', $script:emitter, '-ExitCode', $response.exitCode)
    if ($response.stdout) { $nativeArgs += @('-OutputLine', $response.stdout) }
    if ($response.stderr) { $nativeArgs += @('-ErrorLine', $response.stderr) }
    if ($response.lastError) { $nativeArgs += @('-LastErrorLine', $response.lastError) }
    & ([Environment]::ProcessPath) @nativeArgs
}

function Start-Sleep {
    param([int]$Milliseconds)
    $script:fixture.delays.Add($Milliseconds)
}

function Out-Host {
    param([Parameter(ValueFromPipeline)]$InputObject)
    process { $script:fixture.output.Add([string]$InputObject) }
}

$success = @{ exitCode = 0 }
$busyLine = 'hdiutil: create failed - Resource busy'
$busy = @{ exitCode = 1; stderr = $busyLine }
$fatal = 'hdiutil: create failed - Invalid argument'
$cases = @(
    @{ name = 'clean'; responses = @($success); delays = @() }
    @{ name = 'first retry'; responses = @($busy, $success); delays = @(500) }
    @{ name = 'second retry'; responses = @($busy, $busy, $success); delays = @(500, 1000) }
    @{ name = 'exhaustion'; responses = @($busy, $busy, $busy); delays = @(500, 1000); failure = 1 }
    @{ name = 'different exit'; responses = @(@{ exitCode = 13; stderr = $busyLine }); delays = @(); failure = 13 }
    @{ name = 'lookalike stdout'; responses = @(@{ exitCode = 1; stdout = $busyLine }); delays = @(); failure = 1 }
    @{ name = 'other final stderr'; responses = @(@{ exitCode = 1; stderr = $busyLine; lastError = $fatal }); delays = @(); failure = 1 }
    @{ name = 'different operation'; responses = @(@{ exitCode = 1; stderr = 'hdiutil: verify failed - Resource temporarily unavailable' }); delays = @(); failure = 1 }
    @{ name = 'full volume'; responses = @(@{ exitCode = 1; stderr = 'hdiutil: create failed - No space left on device' }); delays = @(); failure = 1 }
    @{ name = 'destination collision'; responses = @($success); delays = @(); collision = $true }
)

function Assert-CreationOutcome($Case, $Current, $Failure) {
    if ($Current.attempts -ne $Case.responses.Count -or
        ($Current.delays -join ',') -cne ($Case.delays -join ',')) {
        throw "Wrong creation attempts or delays for $($Case.name)."
    }
    $expectedOutput = $Case.responses | ForEach-Object { $_.stdout; $_.stderr; $_.lastError } | Where-Object { $null -ne $_ }
    if (($Current.output -join '|') -cne ($expectedOutput -join '|')) {
        throw "The creation output was lost for $($Case.name)."
    }
    if ($Case.collision) {
        if ($Failure.Exception.InnerException -isnot [IO.IOException] -or
            [IO.File]::ReadAllText($Current.final) -cne 'existing destination' -or
            [IO.File]::ReadAllText($Current.unsigned) -cne 'complete image') {
            throw 'The atomic promotion did not preserve the existing destination and staged image.'
        }
    } elseif ($Case.failure) {
        if ($Failure.Exception.Message -cne "macOS tool '/usr/bin/hdiutil' failed with exit $($Case.failure)." -or
            [IO.Path]::Exists($Current.final) -or [IO.File]::ReadAllText($Current.unsigned) -cne 'private partial image') {
            throw "The native creation failure or private staging was lost for $($Case.name)."
        }
    } elseif ($null -ne $Failure -or [IO.File]::ReadAllText($Current.final) -cne 'complete image' -or
        [IO.Path]::Exists($Current.unsigned)) {
        throw "The complete image was not promoted for $($Case.name): $Failure"
    }
}

$originalExitCode = Get-Variable -Name LASTEXITCODE -Scope Global -ErrorAction SilentlyContinue
$hadExitCode = $null -ne $originalExitCode
$valueBeforeTest = if ($hadExitCode) { $originalExitCode.Value }
try {
    foreach ($case in $cases) {
        $work = Join-Path $root $case.name
        $source = Join-Path $work 'source with spaces'
        $bundle = Join-Path $source 'P4KX.app/Contents'
        $null = New-Item -ItemType Directory -Path $bundle
        [IO.File]::WriteAllBytes((Join-Path $bundle 'p4kx-gui'), [byte[]]::new(1MB))
        [IO.File]::WriteAllText((Join-Path $bundle 'Info.plist'), 'x')
        $script:fixture = @{
            source = $source; final = Join-Path $work 'published.dmg'; unsigned = Join-Path $work 'unsigned.dmg'
            attempts = 0; responses = $case.responses; collision = $case.collision
            delays = [Collections.Generic.List[int]]::new(); output = [Collections.Generic.List[string]]::new()
        }
        $failure = $null
        try { New-P4kxMacDmgImage -ImageRoot $source -TaskDirectory $work -Dmg $script:fixture.final }
        catch { $failure = $_ }
        Assert-CreationOutcome $case $script:fixture $failure
    }
} finally {
    if ($hadExitCode) { $global:LASTEXITCODE = $valueBeforeTest }
    elseif (Test-Path variable:global:LASTEXITCODE) { Remove-Variable -Name LASTEXITCODE -Scope Global }
}
'macOS DMG image creation contract passed.'
