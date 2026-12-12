# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

<#
.SYNOPSIS
Prepares or runs one diagnostic GUI launch from an admitted native Windows bundle.
#>
param(
    [Parameter(Mandatory)][ValidateSet('default','dx12','visual', IgnoreCase=$false)][string]$Mode,
    [Parameter(Mandatory)][ValidateRange(1,5)][int]$Index,
    [Parameter(Mandatory)][ValidateSet('prepare','run', IgnoreCase=$false)][string]$Phase
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-gui-repeat-driver.ps1')
Invoke-P4kxGuiRepeat $Mode $Index $Phase
