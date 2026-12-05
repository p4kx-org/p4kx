param([ValidateSet('Path','Product')][string]$Scenario)
$ErrorActionPreference = 'Stop'
. .github/scripts/platform-contract.ps1
. .github/scripts/msi-diagnostic-runner.ps1
$row = Get-P4kxPlatform -Target $env:P4KX_TARGET
$other = @((Get-P4kxPlatformContract).targets | Where-Object { $_.os -eq 'windows' -and $_.arch -ne $row.arch })[0]
$base = Join-Path $env:P4KX_WINDOWS_INPUTS "windows-build-$($row.target)"
$otherBase = Join-Path $env:P4KX_WINDOWS_INPUTS "windows-build-$($other.target)"
$msiName = Get-P4kxAssetName -Target $row.target -Version $env:VERSION -Package msi
$otherName = Get-P4kxAssetName -Target $other.target -Version $env:VERSION -Package msi
$registryFixture = Join-Path $base 'comparison/p4kx-msi-registry-fixture.exe'
$output = Join-Path $env:P4KX_PACKAGE_TASK 'installer-check'
$parameters = @{
  Target = $row.target
  Msi = "$base/package/$msiName"
  NextMsi = "$base/validation/next.msi"
  NextVersion = $env:NEXT_MSI_VERSION
  UpgradeCode = ([xml](Get-Content crates/p4kx-gui/wix/main.wxs)).Wix.Package.UpgradeCode
  OtherArchitectureMsi = "$otherBase/package/$otherName"
  FixtureDirectory = "$base/fixture"
  OutputDirectory = $output
  RegistryFixture = $registryFixture
  RegistryFixtureSha256 = (Get-FileHash -LiteralPath $registryFixture -Algorithm SHA256).Hash.ToLowerInvariant()
  HelperExecutable = "$base/msi-helper/payload/p4kx-msi-path.exe"
}
if ($row.arch -ceq 'amd64') {
  $parameters.PreviousMsi = Join-Path $base 'comparison/P4K-Extractor-0.2.0-x86_64.msi'
}
if ($Scenario) { $parameters.Scenario = $Scenario }
$parameters | ConvertTo-Json -Depth 3 | Set-Content -LiteralPath (Join-Path $env:P4KX_PACKAGE_TASK 'msi-invocation.json') -Encoding utf8NoBOM
$feedback = Join-Path $output 'feedback'
.github/scripts/prepare-msi-feedback.ps1 -Directory $feedback
Write-P4kxMsiDiagnosticSources $parameters .github/scripts $feedback
Write-P4kxMsiDiagnosticInputs $parameters $feedback
