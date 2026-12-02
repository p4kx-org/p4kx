$ErrorActionPreference = 'Stop'

function Test-UbuntuAptCase {
    param(
        [string]$Name,
        [int[]]$RefreshResults,
        [int[]]$Backoffs,
        [int]$InstallResult = 0,
        [switch]$IncludeRecommended,
        [string]$ExpectedFailure
    )

    $calls = [Collections.Generic.List[string]]::new()
    $sleeps = [Collections.Generic.List[int]]::new()
    $sources = @(
        'apt-get',
        '-o', 'Dir::Etc::SourceList=/etc/apt/sources.list.d/ubuntu.sources',
        '-o', 'Dir::Etc::SourceParts=-'
    )
    $update = ($sources + @('update', '--no-list-cleanup')) -join [char]0
    $installOptions = @('install', '--yes')
    if (!$IncludeRecommended) { $installOptions += '--no-install-recommends' }
    $packages = @('mesa-vulkan-drivers', 'libvulkan1')
    $install = ($sources + $installOptions + $packages) -join [char]0

    function Invoke-UbuntuAptFixture {
        $command = $args -join [char]0
        if ($command -ceq $update -and $calls.Count -lt $RefreshResults.Count) {
            $global:LASTEXITCODE = $RefreshResults[$calls.Count]
        } elseif ($command -ceq $install -and $calls.Count -eq $RefreshResults.Count) {
            $global:LASTEXITCODE = $InstallResult
        } else {
            throw "Unexpected APT command or attempt for $Name."
        }
        $calls.Add($command)
    }

    function Register-UbuntuAptBackoff {
        param([int]$Seconds)
        $sleeps.Add($Seconds)
    }

    Set-Alias -Name sudo -Value Invoke-UbuntuAptFixture
    Set-Alias -Name Start-Sleep -Value Register-UbuntuAptBackoff
    if ((Get-Command sudo).ResolvedCommand.Name -cne 'Invoke-UbuntuAptFixture') {
        throw 'APT fixture did not resolve to the in-memory command.'
    }

    $previousExitCode = $global:LASTEXITCODE
    $failure = $null
    try {
        & (Join-Path $PSScriptRoot 'install-ubuntu-ci-packages.ps1') -Packages $packages -IncludeRecommended:$IncludeRecommended
    } catch {
        $failure = $_.Exception.Message
    } finally {
        $global:LASTEXITCODE = $previousExitCode
    }
    $expectedCalls = @($RefreshResults | ForEach-Object { $update })
    if ($RefreshResults -contains 0) { $expectedCalls += $install }
    if (($calls -join [char]1) -cne ($expectedCalls -join [char]1) -or
        ($sleeps -join ',') -cne ($Backoffs -join ',') -or
        [string]$failure -cne [string]$ExpectedFailure) {
        throw "Ubuntu APT $Name failed. Observed $($calls.Count) calls, backoffs $($sleeps -join ',') and error '$failure'."
    }
}

Test-UbuntuAptCase -Name 'initial success' -RefreshResults @(0) -Backoffs @()
Test-UbuntuAptCase -Name 'mirror refresh recovery' -RefreshResults @(100, 0) -Backoffs @(5) -IncludeRecommended
Test-UbuntuAptCase -Name 'permanent refresh failure' -RefreshResults @(100, 100, 100) -Backoffs @(5, 10) `
    -ExpectedFailure 'Ubuntu APT index refresh failed after 3 attempts with exit 100.'
Test-UbuntuAptCase -Name 'package installation failure' -RefreshResults @(0) -Backoffs @() -InstallResult 101 `
    -ExpectedFailure 'Ubuntu package installation failed with exit 101.'
Write-Output 'Ubuntu APT refresh recovery and terminal failure scenarios passed.'
