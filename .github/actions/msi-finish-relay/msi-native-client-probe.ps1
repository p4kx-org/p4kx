param(
    [ValidateRange(1,2147483647)][int]$ClientPid,
    [ValidateRange(1,[long]::MaxValue)][long]$StartedUtcMs,
    [ValidateSet('msiexec.exe','p4kx.exe','p4kx-mcp.exe')][string]$ImageName='msiexec.exe'
)
$ErrorActionPreference = 'Stop'

function Get-P4kxMsiNativeClientSample {
    param([int]$Id, [long]$StartedUtcMs, [string]$ImageName = 'msiexec.exe')

    if (!$IsWindows) { return @{ state = 'unavailable'; cpu_ms = $null } }
    if ($null -eq ('P4kxMsiClientProbe' -as [type])) {
        Add-Type -TypeDefinition @"
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;

public static class P4kxMsiClientProbe
{
    private const uint QueryLimitedInformation = 0x1000;
    private const uint Synchronize = 0x100000;
    private const int InvalidParameter = 87;
    private const uint WaitSignaled = 0;
    private const uint WaitTimeout = 258;

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern SafeProcessHandle OpenProcess(uint access, bool inherit, int id);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool GetProcessTimes(
        SafeProcessHandle process, out long creation, out long exit, out long kernel, out long user);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
    private static extern bool QueryFullProcessImageNameW(
        SafeProcessHandle process, uint flags, StringBuilder image, ref int length);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern uint WaitForSingleObject(SafeProcessHandle process, uint milliseconds);

    public static string Observe(int id, long startedUtcMs, string imageName, out long cpuMs)
    {
        cpuMs = 0;
        using (var process = OpenProcess(QueryLimitedInformation | Synchronize, false, id))
        {
            if (process.IsInvalid)
                return Marshal.GetLastWin32Error() == InvalidParameter ? "missing" : "unavailable";

            var state = WaitForSingleObject(process, 0);
            if ((state != WaitSignaled && state != WaitTimeout) ||
                !GetProcessTimes(process, out long creation, out _, out long kernel, out long user))
                return "unavailable";

            var creationTime = new DateTimeOffset(DateTime.FromFileTimeUtc(creation));
            if (creationTime.ToUnixTimeMilliseconds() != startedUtcMs)
                return "identity-mismatch";

            var image = new StringBuilder(1024);
            var length = image.Capacity;
            if (QueryFullProcessImageNameW(process, 0, image, ref length))
            {
                if (!string.Equals(Path.GetFileName(image.ToString()), imageName, StringComparison.OrdinalIgnoreCase))
                    return "identity-mismatch";
            }
            else if (state != WaitSignaled)
            {
                return "unavailable";
            }

            cpuMs = (kernel + user) / TimeSpan.TicksPerMillisecond;
            return state == WaitSignaled ? "exited" : "running";
        }
    }
}
"@
    }
    $cpu = 0L
    $state = [P4kxMsiClientProbe]::Observe($Id, $StartedUtcMs, $ImageName, [ref]$cpu)
    return @{ state = $state; cpu_ms = $(if ($state -cin @('running', 'exited')) { $cpu }) }
}

if ($MyInvocation.InvocationName -ne '.') {
    Get-P4kxMsiNativeClientSample -Id $ClientPid -StartedUtcMs $StartedUtcMs -ImageName $ImageName | ConvertTo-Json -Compress
}
