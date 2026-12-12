. (Join-Path $PSScriptRoot 'msi-detached-control.ps1')

function Open-P4kxMsiFinishStamps {
    [CmdletBinding()]
    param([Parameter(Mandatory)][string]$Observer)

    $request = Join-Path $Observer 'request.json'
    if (-not [IO.File]::Exists($request)) { return }
    try {
        $original = Read-P4kxDetachedReceipt $request
        if ($original.schema -ne 1 -or $original.role -cne 'native-msi-observer-request' -or
            $original.mode -cne 'Lifecycle' -or $original.revision -cne $env:GITHUB_SHA -or
            $original.run -cne $env:GITHUB_RUN_ID -or $original.attempt -cne $env:GITHUB_RUN_ATTEMPT -or
            $original.target -cne $env:P4KX_TARGET) {
            throw 'Finish stamps require the original native MSI request.'
        }
        $directory = Join-Path $Observer 'finish-stamps'
        $null = [IO.Directory]::CreateDirectory($directory)
        return @{
            directory=$directory; launch_sha256=$null; collection_cutoff_utc=$null;
            binding=@{
                schema=1; role='native-msi-finish-stamp'; revision=$original.revision;
                run=$original.run; attempt=$original.attempt; target=$original.target;
                request_sha256=(Get-P4kxDetachedReceiptDigest $request)
            }
        }
    } catch {
        Write-Warning "Could not bind optional Finish stamps ($($_.Exception.GetType().Name))."
    }
}

function Write-P4kxMsiFinishStamp {
    [CmdletBinding()]
    param(
        [hashtable]$Context,
        [ValidateRange(1,9)][int]$Sequence,
        [ValidateSet('launch','binding','sample','wait','collect')][string]$Stage,
        [ValidateSet('enter','return','error')][string]$Status
    )
    if ($null -eq $Context) { return }
    try {
        $file = $Sequence.ToString('00', [Globalization.CultureInfo]::InvariantCulture) + '.json'
        $stamp = $Context.binding + @{
            sequence=$Sequence; stage=$Stage; status=$Status;
            at_utc=[DateTimeOffset]::UtcNow.ToString('o');
            launch_sha256=$Context.launch_sha256;
            collection_cutoff_utc=$Context.collection_cutoff_utc
        }
        Write-P4kxDetachedReceipt (Join-Path $Context.directory $file) $stamp
    } catch {
        Write-Warning "Could not retain optional Finish stamp $Sequence ($($_.Exception.GetType().Name))."
    }
}
