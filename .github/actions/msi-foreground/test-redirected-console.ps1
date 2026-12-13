# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param([Parameter(Mandatory)][string]$Node, [Parameter(Mandatory)][string]$Action)
$ErrorActionPreference = 'Stop'

# Redirected .NET streams can fill with much less output than a Node child pipe.
$start = [Diagnostics.ProcessStartInfo]::new()
$start.FileName = $Node
$start.ArgumentList.Add($Action)
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
$start.RedirectStandardOutput = $true
$start.RedirectStandardError = $true
$child = [Diagnostics.Process]::Start($start)
try {
    $returned = $child.WaitForExit(15000)
    $stdout = $child.StandardOutput.BaseStream.CopyToAsync([IO.Stream]::Null)
    $stderr = $child.StandardError.BaseStream.CopyToAsync([IO.Stream]::Null)
    if (!$child.WaitForExit(5000) -or !$stdout.Wait(5000) -or !$stderr.Wait(5000)) {
        throw 'The action or a console writer survived the drain.'
    }
    if (!$returned) { throw 'The action waited for the .NET parent to read its output.' }
    $child.ExitCode
} finally {
    if (!$child.HasExited) { $child.Kill($true) }
    $child.Dispose()
}
