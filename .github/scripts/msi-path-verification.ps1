$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'msi-path-fixture.ps1')
. (Join-Path $PSScriptRoot 'msi-installation.ps1')
. (Join-Path $PSScriptRoot 'msi-raw-fixture.ps1')
. (Join-Path $PSScriptRoot 'msi-path-evidence.ps1')

function ConvertTo-P4kxRawPathFixture {
    param($State)
    if(-not $State.exists){return $null}
    $bytes=[Text.Encoding]::Unicode.GetBytes($State.raw_value+[char]0)
    return @{registry_type=$(if($State.registry_kind -ceq 'String'){1}else{2});bytes_hex=[Convert]::ToHexString($bytes).ToLowerInvariant()}
}

function Assert-P4kxRawMsiInstalled {
    param($Original,$Installed,$Metadata,[string]$Folder,[string]$Phase='committed')
    $owner=$Installed.core.owner
    if($Installed.core.status -cne 'valid' -or $Installed.core.phase -cne $Phase -or $null -eq $owner -or
        $owner.product -cne ([guid]$Metadata.product).ToString('N') -or $owner.package -cne ([guid]$Metadata.package).ToString('N')){throw 'Actual helper owner/WAL differs from the installed MSI identity.'}
    if($owner.claim -ceq 'borrowed'){Assert-P4kxRawMsiPathEqual $Original $Installed;return}
    if($owner.claim -cne 'inserted'){throw 'Unknown PATH claim.'}
    $entry=[Convert]::ToHexString([Text.Encoding]::Unicode.GetBytes($Folder.TrimEnd('\')+'\')).ToLowerInvariant()
    $expected=if($null -eq $Original.image.path){@{registry_type=1;bytes_hex=$entry+'0000'}}else{@{registry_type=$Original.image.path.registry_type;bytes_hex=$entry+'3b00'+$Original.image.path.bytes_hex}}
    if(-not (Test-P4kxRawMsiValueEqual $expected $Installed.image.path)){throw 'Installed PATH changed foreign bytes, registry kind or terminator spelling.'}
}

function Restore-P4kxMsiVerificationBaseline {
    param($Context,$Fixture,$Original)
    Assert-P4kxMsiMutationReady $Fixture
    $index=0
    foreach($product in @(Get-P4kxInstalledProducts $Context.upgrade)){
        Invoke-P4kxMsiexec @('/x',$product) (Join-Path $Context.logs "raw-cleanup-$index.log") -RawFixture $Fixture -Diagnostics $Context.path_diagnostics | Out-Null
        $index++
    }
    Assert-P4kxInstallationOwnershipAbsent $Context.upgrade $Context.folder $Context.shortcut
    Assert-P4kxLegacyOwnershipAbsent $Context
    $beforeReset=Get-P4kxRawMsiImage $Fixture
    $afterReset=Restore-P4kxRawMsiImage $Fixture $beforeReset $Original
    return @{before=$beforeReset;after=$afterReset;fixture_only=$true}
}

function Invoke-P4kxRawPathClient {
    param($Context, $Fixture, [string]$Name, [ValidateSet('install','uninstall')][string]$Operation)
    $diagnostics = $Context.path_diagnostics
    $arguments = if ($Operation -ceq 'install') { '/i', $Context.msi } else { '/x', $Context.metadata.product }
    $log = Join-Path $Context.logs "$Name-$Operation.log"
    $phase = if ($diagnostics) { Start-P4kxMsiPhase $diagnostics "path-client/$Operation" }
    try {
        $result = Invoke-P4kxMsiexec $arguments $log -RawFixture $Fixture -Diagnostics $diagnostics
    } catch {
        if ($phase) { Stop-P4kxMsiPhase $diagnostics $phase -Failure $_.Exception }
        throw
    }
    if ($phase) { Stop-P4kxMsiPhase $diagnostics $phase }
    return $result
}

function Invoke-P4kxMsiRawPathCases {
    param($Context,$Fixture,$Original,[Collections.Generic.List[Exception]]$Failures)
    Assert-P4kxMsiMutationReady $Fixture
    $results=@()
    foreach($case in Get-P4kxPathFixtureCases){
        $before=$null;$installed=$null;$after=$null;$reset=$null;$failure=$null
        $diagnostics=$Context.path_diagnostics
        $phase=if($diagnostics){Start-P4kxMsiPhase $diagnostics ('raw/'+$case.name.Replace('_','-'))}
        try{
            Assert-P4kxInstallationOwnershipAbsent $Context.upgrade $Context.folder $Context.shortcut
            $before=Set-P4kxRawMsiPath $Fixture (Get-P4kxRawMsiImage $Fixture) (ConvertTo-P4kxRawPathFixture $case.state)
            $install=Invoke-P4kxRawPathClient $Context $Fixture $case.name install
            Assert-P4kxInstalledProduct $Context.metadata $Context.folder $Context.shortcut
            $installed=$install.raw_after
            Assert-P4kxRawMsiInstalled $before $installed $Context.metadata $Context.folder
            if($installed.core.owner.claim -cne 'inserted'){throw 'Synthetic raw case unexpectedly borrowed an existing entry.'}
            $uninstall=Invoke-P4kxRawPathClient $Context $Fixture $case.name uninstall
            Assert-P4kxInstallationOwnershipAbsent $Context.upgrade $Context.folder $Context.shortcut
            $after=$uninstall.raw_after
            Assert-P4kxRawMsiPathEqual $before $after
        }catch{$failure=$_.Exception;$Failures.Add($failure)}
        try{$reset=Restore-P4kxMsiVerificationBaseline $Context $Fixture $Original}catch{
            $cleanup=$_.Exception
            if($null -ne $failure){$cleanup=[AggregateException]::new('Raw PATH verification and ownership cleanup/reset failed.',[Exception[]]@($failure,$cleanup))}
            if($phase){Stop-P4kxMsiPhase $diagnostics $phase -Failure $cleanup -RequiredCleanup}
            throw $cleanup
        }
        if($phase){Stop-P4kxMsiPhase $diagnostics $phase -Failure $failure}
        $results+=@{name=$case.name;outcome=$(if($null -eq $failure){'success'}else{'failed'});before=$before;installed=$installed;after=$after;fixture_reset=$reset;
            error=$(if($null -ne $failure){$failure.Message}else{$null})}
    }
    return ,$results
}

function Invoke-P4kxMsiPathHelper {
    param($Context,[string[]]$Arguments,[Parameter(Mandatory)]$Fixture)
    Assert-P4kxMsiMutationReady $Fixture
    if((Get-FileHash -LiteralPath $Context.helper -Algorithm SHA256).Hash.ToLowerInvariant() -cne $Context.helper_sha256){throw 'Executed helper changed after MSI Binary binding.'}
    $Context.helper_calls++
    try{$result=Invoke-P4kxPortalProcess $Context.helper $Arguments $Context.logs ('path-helper-'+$Context.helper_calls)}
    catch{$Fixture.interrupted=$true;throw}
    if ($Arguments.Count -eq 1 -and $Arguments[0] -ceq 'notify') {
        Assert-P4kxMsiNotificationStatus $result.exit_code
        if ($result.exit_code -ne 0) {
            Write-Host ('MSI PATH notification delivery warning 0x{0:X8} (non-blocking)' -f $result.exit_code)
        }
        return $result.exit_code
    }
    if($result.exit_code -ne 0){$errorValue=[InvalidOperationException]::new('Native PATH helper probe failed.');$errorValue.Data['result']=$result;throw $errorValue}
}

function Invoke-P4kxMsiForeignEditProbe {
    param($Context,$Fixture,$Original)
    Assert-P4kxMsiMutationReady $Fixture
    $binding=$null;$failure=$null;$result=$null
    try{
        Assert-P4kxInstallationOwnershipAbsent $Context.upgrade $Context.folder $Context.shortcut
        $value=@{registry_type=2;bytes_hex=[Convert]::ToHexString([Text.Encoding]::Unicode.GetBytes('C:\P4kxSynthetic\base'+[char]0)).ToLowerInvariant()}
        $before=Set-P4kxRawMsiPath $Fixture (Get-P4kxRawMsiImage $Fixture) $value
        Invoke-P4kxMsiPathHelper $Context @('reserve',$Context.metadata.product,$Context.metadata.package) $Fixture
        $reserved=Get-P4kxRawMsiImage $Fixture;$binding=$reserved.core.reserved_binding
        if($reserved.core.status -cne 'valid' -or $binding -cnotmatch '\Av1\|[0-9]+\|[0-9a-f]{32}\|[0-9a-f]{32}\|[0-9a-f]{64}\z'){throw 'Actual reservation binding is missing.'}
        if($reserved.core.reservation_phase -cne 'neutral'){throw 'Early reservation already contains a costing-dependent goal.'}
        Invoke-P4kxMsiPathHelper $Context @('seal','ensure',$Context.metadata.product,$Context.metadata.package,$binding,'',($Context.folder.TrimEnd('\')+'\.')) $Fixture
        $sealed=Get-P4kxRawMsiImage $Fixture
        if($sealed.core.reserved_binding -cne $binding -or $sealed.core.reservation_phase -cne 'sealed'){throw 'Seal changed binding or did not retain the intent.'}
        foreach($phase in @('prepare','apply')){Invoke-P4kxMsiPathHelper $Context @($phase,$Context.metadata.product,$Context.metadata.package,$binding) $Fixture}
        $applied=Get-P4kxRawMsiImage $Fixture
        Assert-P4kxRawMsiInstalled $before $applied $Context.metadata $Context.folder applied
        $prefix=[Convert]::ToHexString([Text.Encoding]::Unicode.GetBytes('C:\P4kxSynthetic\external;')).ToLowerInvariant()
        $foreign=Set-P4kxRawMsiPath $Fixture $applied @{registry_type=2;bytes_hex=$prefix+$applied.image.path.bytes_hex}
        Invoke-P4kxMsiPathHelper $Context @('rollback',$Context.metadata.product,$Context.metadata.package,$binding) $Fixture
        $after=Get-P4kxRawMsiImage $Fixture
        if($after.core.phase -cne 'rolledBack' -or $after.core.journal_binding -cne $binding -or $null -ne $after.core.owner -or
            -not (Test-P4kxRawMsiValueEqual $after.image.path @{registry_type=2;bytes_hex=$prefix+$before.image.path.bytes_hex})){throw 'Native rollback lost the foreign PATH edit or caller binding.'}
        $result=@{outcome='success';before=$before;applied=$applied;foreign=$foreign;after=$after}
    }catch{$failure=$_.Exception}
    try{
        if($null -ne $binding){Invoke-P4kxMsiPathHelper $Context @('rollback',$Context.metadata.product,$Context.metadata.package,$binding) $Fixture}
        $reset=Restore-P4kxMsiVerificationBaseline $Context $Fixture $Original
        if($null -ne $result){$result.fixture_reset=$reset}
    }catch{if($null -ne $failure){throw [AggregateException]::new('Native adapter probe and cleanup failed.',[Exception[]]@($failure,$_.Exception))};throw}
    if($null -ne $failure){throw $failure}
    # Broadcast only after the disposable runner's original PATH has been restored.
    $result.notification_exit_code = Invoke-P4kxMsiPathHelper $Context @('notify') $Fixture
    return $result
}

function Assert-P4kxMsiReservedCleanup {
    param($Before,$After,$Metadata)
    Assert-P4kxRawMsiPathEqual $Before $After
    $prefix='v1|'+$Before.core.sequence+'|'+([guid]$Metadata.product).ToString('N')+'|'+([guid]$Metadata.package).ToString('N')+'|'
    if($Before.core.status -cne 'valid' -or $After.core.status -cne 'valid' -or
        $Before.core.sequence -cne $After.core.sequence -or $Before.core.phase -cne $After.core.phase -or
        $Before.core.journal_binding -cne $After.core.journal_binding -or $null -ne $After.core.reserved_binding -or
        $null -ne $After.core.reservation_phase -or $After.core.cancelled_binding -isnot [string] -or
        -not $After.core.cancelled_binding.StartsWith($prefix,[StringComparison]::Ordinal) -or
        $After.core.cancelled_binding.Substring($prefix.Length) -cnotmatch '\A[0-9a-f]{64}\z'){
        throw 'Noop or disabled-rollback cleanup did not retain the exact terminal state and cancellation fence.'
    }
    if($null -eq $Before.core.owner -or $null -eq $After.core.owner){
        if($null -ne $Before.core.owner -or $null -ne $After.core.owner){throw 'Reservation cleanup changed owner presence.'}
    }else{
        foreach($field in @('product','package','claim')){
            if($Before.core.owner.$field -cne $After.core.owner.$field){throw 'Reservation cleanup changed the terminal owner.'}
        }
    }
}
