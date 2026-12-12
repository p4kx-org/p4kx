$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
.github/scripts/test-package-process.ps1 -Directory (Join-Path $env:P4KX_PACKAGE_TASK 'contracts/package-process')
.github/scripts/test-package-mcp-smoke.ps1 -Directory (Join-Path $env:P4KX_PACKAGE_TASK 'contracts/package-mcp-smoke')
