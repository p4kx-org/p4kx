param(
    [Parameter(Mandatory)][string]$Directory,
    [Parameter(Mandatory)][string]$CollectionCutoffUtc,
    [int]$MonitorPid,
    [long]$MonitorStartedUtcTicks,
    [string]$LaunchDigest
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-observer-finish-wait-host.ps1')
$binding = @{
    Directory=$Directory; CollectionCutoffUtc=$CollectionCutoffUtc; MonitorPid=$MonitorPid
    MonitorStartedUtcTicks=$MonitorStartedUtcTicks
}
if ($PSBoundParameters.ContainsKey('LaunchDigest')) { $binding.LaunchDigest = $LaunchDigest }
Invoke-P4kxMsiHostedFinishWait @binding
