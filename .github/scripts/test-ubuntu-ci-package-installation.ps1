$ErrorActionPreference = 'Stop'

function Assert-UbuntuAptProgress {
    param([string]$Name, [string[]]$Events, [int]$Attempts, [int]$Retries, [switch]$Installed, [switch]$Refreshed)

    # Each fixture writes an output sentinel before returning to the caller.
    $trace = $Events -join '|'
    for ($attempt = 1; $attempt -le $Attempts; $attempt++) {
        if (!$trace.Contains("Ubuntu APT index refresh $attempt/3 started.|fixture index output|refresh returned")) {
            throw "Missing live output for $Name, refresh $attempt."
        }
    }
    if (@($Events | Where-Object { $_ -like '*Retrying in * seconds.' }).Count -ne $Retries) {
        throw "Missing retry notice for $Name."
    }
    $started = $trace.Contains("refresh $Attempts/3 succeeded.|Ubuntu APT install starting for 2 requested packages.|fixture install output|install returned")
    if ($Refreshed.IsPresent -ne $started -or $Installed.IsPresent -ne ($Events -contains 'Ubuntu APT install succeeded.')) {
        throw "Missing or incorrect install progress for $Name."
    }
}

function Test-UbuntuAptCase {
    param(
        [string]$Name,
        [int[]]$RefreshResults = @(),
        [int[]]$Backoffs = @(),
        [int]$InstallResult = 0,
        [switch]$IncludeRecommended,
        [string]$SourceText,
        [string]$ExpectedSourceWrite,
        [int]$SourceInstallResult = 0,
        [string]$ExpectedFailure
    )

    $calls = [Collections.Generic.List[string]]::new()
    $sleeps = [Collections.Generic.List[int]]::new()
    $events = [Collections.Generic.List[string]]::new()
    $sourceList = '/etc/apt/sources.list.d/ubuntu.sources'
    $withSources = $PSBoundParameters.ContainsKey('SourceText')
    $options = @(
        'apt-get',
        '-o', "Dir::Etc::SourceList=$sourceList",
        '-o', 'Dir::Etc::SourceParts=-',
        '-o', 'Acquire::Retries=2',
        '-o', 'Acquire::http::Timeout=30',
        '-o', 'Acquire::https::Timeout=30'
    )
    $update = ($options + @('update', '--error-on=any', '--no-list-cleanup')) -join [char]0
    $installOptions = @('install', '--yes')
    if (!$IncludeRecommended) { $installOptions += '--no-install-recommends' }
    $packages = @('mesa-vulkan-drivers', 'libvulkan1')
    $install = ($options + $installOptions + $packages) -join [char]0
    $temporary = Join-Path $PSScriptRoot 'p4kx-ubuntu.sources'
    $configure = @('install', '--mode=0644', $temporary, $sourceList) -join [char]0

    function Read-FixtureSource([string]$LiteralPath, [switch]$Raw) {
        if (!$withSources -or $LiteralPath -cne $sourceList -or !$Raw) { throw 'Unexpected Ubuntu source read.' }
        $events.Add('read')
        $SourceText
    }
    function Write-FixtureSource([string]$LiteralPath, [string]$Value, [switch]$NoNewline, [string]$Encoding) {
        if ($LiteralPath -cne $temporary -or $Value -cne $ExpectedSourceWrite -or !$NoNewline -or $Encoding -cne 'utf8NoBOM') {
            throw 'Unexpected Ubuntu source update.'
        }
        $events.Add('write')
    }
    function Invoke-UbuntuAptFixture {
        $command = $args -join [char]0
        if ($command -ceq $configure) {
            $events.Add('configure')
            $global:LASTEXITCODE = $SourceInstallResult
            return
        }
        if ($command -ceq $update -and $calls.Count -lt $RefreshResults.Count) {
            $global:LASTEXITCODE = $RefreshResults[$calls.Count]
            Write-Output 'fixture index output'
            $events.Add('refresh returned')
        } elseif ($command -ceq $install -and $calls.Count -eq $RefreshResults.Count) {
            $global:LASTEXITCODE = $InstallResult
            Write-Output 'fixture install output'
            $events.Add('install returned')
        } else {
            throw "Unexpected APT command or attempt for $Name."
        }
        $calls.Add($command)
    }
    function Register-UbuntuAptBackoff([int]$Seconds) { $sleeps.Add($Seconds) }

    $aliases = @{
        'sudo' = 'Invoke-UbuntuAptFixture'
        'Start-Sleep' = 'Register-UbuntuAptBackoff'
        'Get-Content' = 'Read-FixtureSource'
        'Set-Content' = 'Write-FixtureSource'
    }
    foreach ($key in $aliases.Keys) {
        Set-Alias -Name $key -Value $aliases[$key]
        if ((Get-Command $key).ResolvedCommand.Name -cne $aliases[$key]) {
            throw "Fixture did not resolve $key to the in-memory command."
        }
    }

    $previousExitCode = $global:LASTEXITCODE
    $previousTemp = $env:RUNNER_TEMP
    $failure = $null
    try {
        $env:RUNNER_TEMP = $PSScriptRoot
        $params = @{Packages=$packages; IncludeRecommended=$IncludeRecommended; IncludeSourceIndexes=$withSources}
        & (Join-Path $PSScriptRoot 'install-ubuntu-ci-packages.ps1') @params 6>&1 3>&1 |
            ForEach-Object { $events.Add($_.ToString()) }
    } catch {
        $failure = $_.Exception.Message
    } finally {
        $global:LASTEXITCODE = $previousExitCode
        $env:RUNNER_TEMP = $previousTemp
    }

    $expectedCalls = @($RefreshResults | ForEach-Object { $update })
    if ($RefreshResults -contains 0) { $expectedCalls += $install }
    if (($calls -join [char]1) -cne ($expectedCalls -join [char]1) -or
        ($sleeps -join ',') -cne ($Backoffs -join ',') -or
        [string]$failure -cne [string]$ExpectedFailure) {
        throw "Ubuntu APT $Name failed. Observed $($calls.Count) calls, backoffs $($sleeps -join ',') and error '$failure'."
    }
    $sourceEvents = @($events | Where-Object { $_ -in 'read','write','configure' })
    $expectedSourceEvents = if ($ExpectedSourceWrite) { 'read,write,configure' } elseif ($withSources) { 'read' } else { '' }
    if (($sourceEvents -join ',') -cne $expectedSourceEvents) { throw "Unexpected source operations for $Name." }

    Assert-UbuntuAptProgress -Name $Name -Events $events -Attempts $RefreshResults.Count -Retries $Backoffs.Count `
        -Installed:(!$ExpectedFailure) -Refreshed:($RefreshResults -contains 0)
}

Test-UbuntuAptCase -Name 'initial success' -RefreshResults @(0)
Test-UbuntuAptCase -Name 'mirror refresh recovery' -RefreshResults @(100, 0) -Backoffs @(15) -IncludeRecommended
Test-UbuntuAptCase -Name 'last refresh succeeds' -RefreshResults @(100, 100, 0) -Backoffs @(15, 30)
Test-UbuntuAptCase -Name 'permanent refresh failure' -RefreshResults @(100, 100, 100) -Backoffs @(15, 30) `
    -ExpectedFailure 'Ubuntu APT index refresh failed after 3 attempts with exit 100.'
Test-UbuntuAptCase -Name 'package installation failure' -RefreshResults @(0) -InstallResult 101 `
    -ExpectedFailure 'Ubuntu package installation failed with exit 101.'

$mirrors = @{amd64='archive.ubuntu.com/ubuntu'; arm64='ports.ubuntu.com/ubuntu-ports'}
foreach ($arch in $mirrors.Keys) {
    $mirror = $mirrors[$arch]
    $body = "URIs: http://$mirror/`nArchitectures: $arch`nSigned-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg"
    $first = "$body`nSuites: noble noble-updates`n`nTypes: deb deb-src`n$body`nSuites: noble-security`n"
    $inputText = "Types: deb`n$first"
    $enabled = "Types: deb deb-src`n$first"
    Test-UbuntuAptCase -Name "$arch source indexes" -SourceText $inputText -ExpectedSourceWrite $enabled -RefreshResults @(100, 0) -Backoffs @(15)
    Test-UbuntuAptCase -Name "$arch existing source indexes" -SourceText $enabled -RefreshResults @(0)
}
Test-UbuntuAptCase -Name 'blank stanza separator' -SourceText "Types: deb`r`n`r`nTypes: deb" `
    -ExpectedSourceWrite "Types: deb deb-src`r`n`r`nTypes: deb deb-src" -RefreshResults @(0)
Test-UbuntuAptCase -Name 'missing source type' -SourceText '# Types: deb' `
    -ExpectedFailure 'Missing Types field in the native Ubuntu sources.'
Test-UbuntuAptCase -Name 'invalid later source type' -SourceText "Types: deb`n`nTypes: other" `
    -ExpectedFailure 'Each Ubuntu runner stanza must list deb with optional deb-src in Types.'
Test-UbuntuAptCase -Name 'source update denied' -SourceText 'Types: deb' -ExpectedSourceWrite 'Types: deb deb-src' `
    -SourceInstallResult 1 -ExpectedFailure 'Ubuntu source configuration failed with exit 1.'
Write-Output 'Ubuntu APT source, refresh, progress and terminal failure scenarios passed.'
