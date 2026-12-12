$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
. .github/scripts/platform-contract.ps1
$base = Join-Path $env:P4KX_WINDOWS_INPUTS "windows-build-$env:P4KX_TARGET"
$zipName = Get-P4kxAssetName -Target $env:P4KX_TARGET -Version $env:VERSION -Package portable-zip
.github/scripts/check-portable.ps1 -Target $env:P4KX_TARGET -Version $env:VERSION -Archive "$base/package/$zipName" -FixtureDirectory "$base/fixture" -OutputDirectory (Join-Path $env:P4KX_PACKAGE_TASK 'portable-check')
