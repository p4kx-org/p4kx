$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-package-inputs.ps1')
. (Join-Path $PSScriptRoot 'windows-portable-proof.ps1')
$digests = Confirm-P4kxWindowsPackageInputs -Directory $env:P4KX_WINDOWS_INPUTS -Version $env:VERSION
Confirm-P4kxWindowsPortableProof -Directory "$env:P4KX_PACKAGE_TASK/receipt" -Digests $digests -Target $env:P4KX_TARGET -Version $env:VERSION
