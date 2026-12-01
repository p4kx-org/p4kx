param([Parameter(Mandatory)][string]$Directory)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-runner-image.ps1')

if (!$IsWindows) { throw 'MSI host evidence requires Windows.' }
$installer = $null
try {
    $nativeClient = Join-Path ([Environment]::SystemDirectory) 'msiexec.exe'
    $version = [Diagnostics.FileVersionInfo]::GetVersionInfo($nativeClient)
    $installer = [Version]::new($version.FileMajorPart, $version.FileMinorPart, $version.FileBuildPart, $version.FilePrivatePart).ToString()
} catch [IO.IOException], [UnauthorizedAccessException] {
    Write-Warning "Windows Installer version unavailable ($($_.Exception.GetType().Name))."
}

@{
    schema = 1; role = 'native-msi-runner-host'; revision = $env:GITHUB_SHA
    run = $env:GITHUB_RUN_ID; attempt = $env:GITHUB_RUN_ATTEMPT; target = $env:P4KX_TARGET
    observed_utc = [DateTimeOffset]::UtcNow.ToString('o'); image = Get-P4kxMsiRunnerImage
    os_version = [Environment]::OSVersion.Version.ToString(); pwsh_version = $PSVersionTable.PSVersion.ToString()
    process_arch = [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString()
    msiexec_version = $installer; diagnostic_only = $true
} | ConvertTo-Json -Depth 3 | Set-Content -LiteralPath (Join-Path $Directory 'runner-host.json') -Encoding utf8NoBOM
