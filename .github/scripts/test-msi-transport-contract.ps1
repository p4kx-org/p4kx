param([Parameter(Mandatory)][string]$Repository)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-transport-contract.ps1')
. (Join-Path $PSScriptRoot 'msi-transport-fixture.ps1')
$include = Join-Path $Repository 'crates/p4kx-gui/wix/path-transport.wxi'
$main = Join-Path $Repository 'crates/p4kx-gui/wix/main.wxs'
$baseline = Get-P4kxMsiTransportFixture $include $main
Assert-P4kxMsiTransport $baseline
$json = $baseline | ConvertTo-Json -Depth 12
$probe = $json | ConvertFrom-Json
$probe.execute += ,@('InstallExecute','','6500')
$probe.execute += ,@('P4kxRollbackProbe','1','6550')
$probe.custom_actions += ,@('P4kxRollbackProbe','19','','P4KX rollback verification failure')
Assert-P4kxMsiTransport $probe

$mutations = @(
    {param($m) $m.properties.PSObject.Properties.Remove('LIMITUI')},
    {param($m) $m.properties.LIMITUI='0'},
    {param($m) $m.properties.PSObject.Properties.Remove('ARPNOMODIFY')},
    {param($m) $m.properties.ARPNOMODIFY='0'},
    {param($m) $m.package='{99999999-2222-4333-8444-555555555555}'},
    {param($m) $m.properties.P4kxPathPackageCode='UNSTAMPED'},
    {param($m) $value=$m.properties.P4kxPathPackageCode; $m.properties.PSObject.Properties.Remove('P4kxPathPackageCode'); $m.properties | Add-Member -NotePropertyName P4KXPATHPACKAGECODE -NotePropertyValue $value},
    {param($m) $m.properties.P4KX_PATH_BINDING='preseeded'},
    {param($m) $m.properties.P4kxPathCapturedBinding='preseeded'},
    {param($m) $m.properties.MsiHiddenProperties='P4KX_PATH_BINDING'},
    {param($m) $m.app_search+=,@('P4KX_PATH_BINDING','Other')},
    {param($m) $m.reg_locator[0][4]='2'},
    {param($m) $m.reg_locator[0][1]='2'},
    {param($m) $m.reg_locator[0][2]='Software\Unrelated'},
    {param($m) $m.reg_locator[0][3]='StateV1'},
    {param($m) $m.ui+=,@('AppSearch','','50')},
    {param($m) $m.ui+=,@('FindRelatedProducts','','25')},
    {param($m) $m.ui+=,@('P4kxPathReserve','','200')},
    {param($m) $m.binary_names=@()},
    {param($m) $m.binary_names+= 'P4kxPathHelper'},
    {param($m) $m.files+='p4kx-msi-path.exe'},
    {param($m) $m.files=@($m.files | Where-Object { $_ -cne 'p4kx-msi-helper.cdx.json' })},
    {param($m) $m.files=@($m.files | Where-Object { $_ -cne 'p4kx-msi-helper.json' })},
    {param($m) $m.environment=@(,@('=-P4KX_DUMMY','1','Application'))},
    {param($m) $m.upgrade_properties+='UNRESET_PREDECESSOR'},
    {param($m) $m.custom_actions+=,@('RewriteCaptured','51','P4kxPathCapturedBinding','foreign')},
    {param($m) $m.custom_actions+=,@('ReplacePackage','51','P4kxPathPackageCode','foreign')},
    {param($m) $m.custom_actions+=,@('ForeignDll','1','OtherBinary','Entry')},
    {param($m) $m.custom_actions+=,@('AutoRecover','8194','P4kxPathHelper','recover-reserved')},
    {param($m) ($m.execute | Where-Object { $_[0] -ceq 'RemoveExistingProducts' })[2]='1540'},
    {param($m) ($m.execute | Where-Object { $_[0] -ceq 'InstallInitialize' })[2]='1425'},
    {param($m) ($m.execute | Where-Object { $_[0] -ceq 'FindRelatedProducts' })[2]='1300'},
    {param($m) ($m.execute | Where-Object { $_[0] -ceq 'AppSearch' })[2]='1415'},
    {param($m) ($m.execute | Where-Object { $_[0] -ceq 'FindRelatedProducts' })[1]='0'},
    {param($m) $m.execute+=,@('AppSearch','','1440')},
    {param($m) $m.execute+=,@('InstallExecute','','6400')},
    {param($m) $m.execute+=,@('InstallExecute','','6440')},
    {param($m) $m.execute+=,@('InstallExecuteAgain','','6440')},
    {param($m) ($m.execute | Where-Object { $_[0] -ceq 'RemoveExistingProducts' })[2]='1529'},
    {param($m) ($m.execute | Where-Object { $_[0] -ceq 'InstallFinalize' })[2]='6440'},
    {param($m) ($m.custom_actions | Where-Object { $_[0] -ceq 'P4kxPathNotifyCommit' })[3]='apply "[P4kxPathCapturedBinding]"'},
    {param($m) ($m.execute | Where-Object { $_[0] -ceq 'CostInitialize' })[2]='419'},
    {param($m) ($m.execute | Where-Object { $_[0] -ceq 'CostFinalize' })[2]='1450'},
    {param($m) ($m.execute | Where-Object { $_[0] -ceq 'P4kxPathReserve' })[1]='NOT UPGRADINGPRODUCTCODE AND $Application = 3'},
    {param($m) ($m.execute | Where-Object { $_[0] -ceq 'P4kxPathSealEnsure' })[2]='700'},
    {param($m) ($m.custom_actions | Where-Object { $_[0] -ceq 'P4kxPathReserve' })[3]+=' "[APPLICATIONFOLDER]"'},
    {param($m) $m.execute=@($m.execute | Where-Object { $_[0] -cne 'P4kxPathCancelNoop' })},
    {param($m) $m.execute=@($m.execute | Where-Object { $_[0] -cne 'CostFinalize' })}

)
$count = 0
foreach ($mutation in $mutations) {
    $changed = $json | ConvertFrom-Json
    & $mutation $changed
    $rejected = $false
    try { Assert-P4kxMsiTransport $changed } catch { $rejected = $true }
    if (-not $rejected) { throw "Transport table mutation $count was accepted." }
    $count++
}
foreach ($action in Get-P4kxMsiTransportActions) {
    foreach ($field in @('definition','condition','sequence')) {
        $changed = $json | ConvertFrom-Json
        if ($field -ceq 'definition') {
            $row = @($changed.custom_actions | Where-Object { $_[0] -ceq $action.name })[0]
            $row[3] = $row[3] + ' altered'
        } else {
            $row = @($changed.execute | Where-Object { $_[0] -ceq $action.name })[0]
            if ($field -ceq 'condition') { $row[1] = '1' } else { $row[2] = '100' }
        }
        $rejected = $false
        try { Assert-P4kxMsiTransport $changed } catch { $rejected = $true }
        if (-not $rejected) { throw "Transport $field mutation was accepted: $($action.name)" }
        $count++
    }
}
foreach ($action in Get-P4kxMsiTransportActions) {
    if ($action.source -cne 'P4kxPathHelper') { continue }
    $name = $action.name
    foreach ($bits in @(64,128,2048,8192)) {
        $changed = $json | ConvertFrom-Json
        $row = @($changed.custom_actions | Where-Object { $_[0] -ceq $name })[0]
        $row[1] = [string]([int]$row[1] -bxor $bits)
        $rejected = $false
        try { Assert-P4kxMsiTransport $changed } catch { $rejected = $true }
        if (-not $rejected) { throw "Transport flag mutation $bits was accepted for $name." }
        $count++
    }
}
"PASS: $count source/table mutations; no WiX, COM, MSI, Registry or helper execution."
& (Join-Path $PSScriptRoot 'test-msi-folder-lifecycle.ps1')
