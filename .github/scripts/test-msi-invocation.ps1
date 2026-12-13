param([Parameter(Mandatory)][string]$Directory)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-installation.ps1')
$root = [IO.Path]::GetFullPath($Directory)
if (Test-Path -LiteralPath $root) { throw 'MSI invocation test directory must be new.' }
New-Item -ItemType Directory -Path $root | Out-Null
& (Join-Path $PSScriptRoot 'test-msi-path.ps1') -Directory (Join-Path $root 'path-contract')
$payload = Join-Path $root 'payload with spaces/Ü雪/package.msi'
New-Item -ItemType Directory -Path (Split-Path -Parent $payload) -Force | Out-Null
[IO.File]::WriteAllText($payload, 'synthetic MSI path fixture, never installed')
$processDirectory = Join-Path $root 'different process directory'
New-Item -ItemType Directory -Path $processDirectory | Out-Null
$location = Get-Location
$nativeDirectory = [IO.Directory]::GetCurrentDirectory()
try {
    Set-Location -LiteralPath $root
    [IO.Directory]::SetCurrentDirectory($processDirectory)
    $resolved = Resolve-P4kxMsiInput 'payload with spaces/Ü雪/package.msi'
    if ($resolved -cne (Get-Item -LiteralPath $payload).FullName -or ($IsWindows -and $resolved.Contains('/'))) {
        throw 'MSI input did not resolve to the native absolute file from the PowerShell location.'
    }
    $log = Join-Path $root 'logs with spaces/installer.log'
    $start = New-P4kxMsiexecStartInfo -Arguments @('/i', $resolved) -Log $log
    $expected = @('/i', $resolved, '/qn', '/norestart', '/l*v!', $log)
    if ($start.FileName -cne 'msiexec.exe' -or $start.UseShellExecute -or -not $start.CreateNoWindow -or
        $start.WindowStyle -ne [Diagnostics.ProcessWindowStyle]::Hidden -or $start.ArgumentList.Count -ne $expected.Count) {
        throw 'MSI invocation lost its isolated quiet process contract.'
    }
    for ($index = 0; $index -lt $expected.Count; $index++) {
        if ($start.ArgumentList[$index] -cne $expected[$index]) { throw 'MSI invocation changed an argument boundary.' }
    }
    $ordinary = New-P4kxMsiexecStartInfo -Arguments @('/i', $resolved) -Log $log -PackageUI
    $expectedOrdinary = @('/i', $resolved, '/norestart', '/l*v!', $log)
    if ($ordinary.ArgumentList.Count -ne $expectedOrdinary.Count) { throw 'The ordinary installation must use the package UI level.' }
    for ($index = 0; $index -lt $expectedOrdinary.Count; $index++) {
        if ($ordinary.ArgumentList[$index] -cne $expectedOrdinary[$index]) { throw 'Ordinary MSI arguments differ from the expected package launch.' }
    }
    $bindingLog = Join-Path $root 'binding.log'
    $completed = @('P4kxPathReserve','P4kxResetBindingSearch','AppSearch','P4kxCaptureBinding','P4kxClearBindingSearch','P4kxPathSealEnsure') |
        ForEach-Object { "Action ended 14:29:00: $_. Return value 1." }
    $property = 'Property(S): P4kxPathCapturedBinding = private-test-value'
    [IO.File]::WriteAllLines($bindingLog, [string[]]($completed + $property))
    Assert-P4kxInitialMsiBinding $bindingLog
    foreach ($bad in @(
        @{lines=$completed[0,1,2,4,5]},
        @{lines=$completed[0,1,3,2,4,5]},
        @{lines=$completed[0..4] + 'Action ended 14:29:00: P4kxPathRequireBinding. Return value 3.'},
        @{lines=$completed + $completed}
    )) {
        [IO.File]::WriteAllLines($bindingLog, [string[]]($bad.lines + $property))
        $rejected = $false
        try { Assert-P4kxInitialMsiBinding $bindingLog }
        catch {
            if ($_.Exception.Message -cnotlike 'Initial MSI PATH sequence*' -or $_.Exception.Message.Contains('private-test-value')) { throw }
            $rejected = $true
        }
        if (-not $rejected) { throw 'MSI first install accepted an incomplete, reordered, failed or repeated binding.' }
    }
    $tokens = $null; $errors = $null
    $source = [Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot 'check-msi.ps1'), [ref]$tokens, [ref]$errors)
    if ($errors.Count -ne 0) { throw 'The actual MSI lifecycle source does not parse.' }
    $ordinaryCalls = @($source.FindAll({param($node)
        $node -is [Management.Automation.Language.CommandAst] -and $node.GetCommandName() -ceq 'Invoke-LifecycleMsi' -and
        @($node.CommandElements | Where-Object { $_ -is [Management.Automation.Language.CommandParameterAst] -and $_.ParameterName -ceq 'PackageUI' }).Count -eq 1
    }, $true))
    if ($ordinaryCalls.Count -ne 1 -or $ordinaryCalls[0].CommandElements[2].Value -cne 'install') {
        throw 'Only the initial lifecycle installation should use the package UI.'
    }
    $calls = @($source.FindAll({param($node)
        $node -is [Management.Automation.Language.CommandAst] -and $node.GetCommandName() -ceq 'Invoke-LifecycleMsi' -and
        @($node.CommandElements | Where-Object { $_ -is [Management.Automation.Language.StringConstantExpressionAst] -and $_.Value -ceq 'rollback-disabled' }).Count -eq 1
    }, $true))
    if ($calls.Count -ne 1) { throw 'Expected one actual rollback-disabled lifecycle command.' }
    $script:rollbackInvocation = $null
    & {
        param($Command, [string]$InstallerPath)
        $Msi = $InstallerPath
        $current = @{product='{11111111-2222-4333-8444-555555555555}'}
        function Invoke-LifecycleMsi {
            param([string[]]$Arguments, [string]$Name, [int]$Code=0)
            $script:rollbackInvocation = @{arguments=$Arguments; name=$Name; code=$Code}
        }
        & ([ScriptBlock]::Create($Command.Extent.Text))
    } $calls[0] $resolved
    $repair = @('/i', $resolved, 'REINSTALL=ALL', 'REINSTALLMODE=a', 'DISABLEROLLBACK=1')
    if ($script:rollbackInvocation.name -cne 'rollback-disabled' -or $script:rollbackInvocation.code -ne 1603 -or
        $script:rollbackInvocation.arguments.Count -ne $repair.Count) { throw 'Rollback-disabled repair uses a property-ignoring command or a different failure contract.' }
    $repairStart = New-P4kxMsiexecStartInfo -Arguments $script:rollbackInvocation.arguments -Log $log
    for ($index = 0; $index -lt $repair.Count; $index++) {
        if ($script:rollbackInvocation.arguments[$index] -cne $repair[$index] -or $repairStart.ArgumentList[$index] -cne $repair[$index]) {
            throw 'Rollback-disabled repair lost its exact public-property activation or argv boundary.'
        }
    }
    $productCode = '{11111111-2222-4333-8444-555555555555}'
    $uninstall = New-P4kxMsiexecStartInfo -Arguments @('/x', $productCode) -Log $log
    if ($uninstall.ArgumentList[1] -cne $productCode) { throw 'MSI uninstall changed the product identity.' }
    foreach ($invalid in @('missing.msi', 'payload with spaces/Ü雪')) {
        $rejected = $false
        try { Resolve-P4kxMsiInput $invalid | Out-Null } catch { $rejected = $true }
        if (-not $rejected) { throw 'Missing or directory installer input was accepted.' }
    }
    if (Test-Path -LiteralPath $log) { throw 'The invocation contract launched an installer.' }
}
finally {
    [IO.Directory]::SetCurrentDirectory($nativeDirectory)
    Set-Location -LiteralPath $location.Path
}

function New-Object {
    param([string]$ComObject)
    if ($ComObject -cne 'WindowsInstaller.Installer') { throw 'Unexpected COM object in enumeration regression.' }
    return [pscustomobject]@{Kind='synthetic installer'}
}

function Get-P4kxComProperty {
    param($Object, [string]$Property, [object[]]$Arguments)
    switch ($Property) {
        'RelatedProducts' { return [pscustomobject]@{Kind='synthetic related products'} }
        'Count' { return $script:registeredProducts.Count }
        'Item' { return $script:registeredProducts[[int]$Arguments[0]] }
        default { throw 'Unexpected COM property in enumeration regression.' }
    }
}

$identities = @('{11111111-2222-4333-8444-555555555555}', '{66666666-7777-4888-8999-000000000000}')
foreach ($count in 0..2) {
    $script:registeredProducts = @($identities | Select-Object -First $count)
    $actual = @(Get-P4kxInstalledProducts '{aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee}')
    if ($actual.Count -ne $count) { throw 'MSI related products were wrapped or dropped.' }
    $iterations = 0
    foreach ($product in Get-P4kxInstalledProducts '{aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee}') {
        if ($product -cne $identities[$iterations]) { throw 'MSI product enumeration changed identity or order.' }
        $iterations++
    }
    if ($iterations -ne $count) { throw 'MSI cleanup would run for a nonexistent product or miss a product.' }
}
$predecessor = [pscustomobject]@{registry=@(
    @('1', 'Software\KRT\P4K-Extractor', 'Application'),
    @('1', 'Software\KRT\P4K-Extractor', 'StartMenuShortcut'),
    @('2', 'Software\KRT\P4K-Extractor', 'UnrelatedMachine'),
    @('1', 'Software\Other', 'UnrelatedUser')
)}
$keys = @(Get-P4kxPredecessorRegistryKeys $predecessor)
if ($keys.Count -ne 1 -or $keys[0] -cne 'Software\KRT\P4K-Extractor') { throw 'Predecessor ownership key selection differs.' }
$rejected = $false
try { Get-P4kxPredecessorRegistryKeys ([pscustomobject]@{registry=@(@('1', 'Software\P4K-Extractor', 'WrongNamespace'))}) | Out-Null } catch { $rejected = $true }
if (-not $rejected) { throw 'An unsupported predecessor registry namespace was accepted.' }
'PASS: native MSI paths, spaces/Unicode, distinct PowerShell/process directories, ordinary and quiet argv, missing-input refusal and zero/one/many product enumeration; no installer executed.'
