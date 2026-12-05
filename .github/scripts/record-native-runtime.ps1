[CmdletBinding(DefaultParameterSetName = 'Package')]
param(
    [Parameter(Mandatory)][string]$Target,
    [Parameter(Mandatory, ParameterSetName = 'Package')]
    [Parameter(Mandatory, ParameterSetName = 'TestArchive')]
    [string]$MetadataPath,
    [Parameter(Mandatory, ParameterSetName = 'PackageObject')]
    [pscustomobject]$PackageMetadata,
    [Parameter(Mandatory)][string]$OutputPath,
    [Parameter(ParameterSetName = 'Package')]
    [Parameter(Mandatory, ParameterSetName = 'PackageObject')]
    [System.Collections.IDictionary]$SmokeOutcomes,
    [Parameter(Mandatory, ParameterSetName = 'TestArchive')]
    [ValidateSet('success', IgnoreCase = $false)]
    [string]$NoAudioDeviceOutcome
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')
. (Join-Path $PSScriptRoot 'native-evidence.ps1')
$row = Get-P4kxPlatform -Target $Target
Assert-P4kxNativeHost -Platform $row
if ($PSCmdlet.ParameterSetName -ceq 'PackageObject') {
    $metadata = $PackageMetadata.PSObject.Copy()
} else {
    $metadata = Get-Content -LiteralPath $MetadataPath -Raw | ConvertFrom-Json -NoEnumerate
}
if (!(Test-P4kxEvidenceObject $metadata) -or ![object]::Equals($metadata.target, $Target)) {
    throw 'Native test archive target changed.'
}
if ($env:GITHUB_SERVER_URL -cne 'https://github.com' -or
    $env:GITHUB_REPOSITORY -cne 'p4kx-org/p4kx' -or $env:GITHUB_RUN_ID -cnotmatch '\A[1-9][0-9]*\z' -or
    $env:GITHUB_RUN_ATTEMPT -cnotmatch '\A[1-9][0-9]*\z' -or ![object]::Equals($metadata.revision, $env:GITHUB_SHA)) {
    throw 'Runtime evidence requires the matching repository CI run and source commit.'
}
$runtime = if ($null -ne $SmokeOutcomes) {
    $SmokeOutcomes
} else {
    $checks = [ordered]@{
        cli_list = $env:CLI_LIST_OUTCOME
        cli_extract = $env:CLI_EXTRACT_OUTCOME
        cli_convert = $env:CLI_CONVERT_OUTCOME
        mcp_tools = $env:MCP_TOOLS_OUTCOME
        mcp_read = $env:MCP_READ_OUTCOME
        gui_frames = $env:GUI_FRAMES_OUTCOME
    }
    if ($row.os -ceq 'macos') {
        $checks.metal_adapter = $env:METAL_ADAPTER_OUTCOME
    } else {
        $checks.software_adapter = $env:SOFTWARE_ADAPTER_OUTCOME
    }
    if ($PSCmdlet.ParameterSetName -ceq 'TestArchive') {
        $checks.no_audio_device = $NoAudioDeviceOutcome
    }
    $checks
}
if ($row.os -ceq 'macos') {
    $metadata | Add-Member -NotePropertyName runtime_host -NotePropertyValue (Get-P4kxMacosHostEvidence -Platform $row)
}
foreach ($name in (Get-P4kxRuntimeChecks -Platform $row)) {
    if (![object]::Equals($runtime[$name], 'success')) { throw "Required native smoke step '$name' was missing, skipped or unsuccessful." }
}
$metadata | Add-Member -NotePropertyName scope -NotePropertyValue 'native-synthetic'
$metadata | Add-Member -NotePropertyName runtime -NotePropertyValue $runtime
$metadata | Add-Member -NotePropertyName device_checks -NotePropertyValue ([ordered]@{
    physical_audio = 'not_checked'
    clipboard = 'not_checked'
    file_dialogs = 'not_checked'
    hardware_gpu = 'not_checked'
})
$metadata | Add-Member -NotePropertyName workflow_run -NotePropertyValue "$env:GITHUB_SERVER_URL/$env:GITHUB_REPOSITORY/actions/runs/$env:GITHUB_RUN_ID"
$metadata | Add-Member -NotePropertyName workflow_attempt -NotePropertyValue $env:GITHUB_RUN_ATTEMPT
$metadata | ConvertTo-Json -Depth 32 | Set-Content -LiteralPath $OutputPath -Encoding utf8NoBOM
Write-Output "Recorded successful native synthetic runtime checks for $Target; physical device checks remain explicit."
