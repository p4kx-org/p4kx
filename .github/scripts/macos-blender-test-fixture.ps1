# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

. (Join-Path $PSScriptRoot 'macos-blender-addon-evidence.ps1')

function New-P4kxTestBlenderReceipt {
    param($Runtime, [string]$Role, [string]$ArtifactId, [string]$AddonHash)

    $pin = Get-P4kxMacosBlenderPin
    @{
        scope = 'native-blender-synthetic'
        role = $Role
        revision = $Runtime.revision
        workflow_run = $Runtime.workflow_run
        workflow_attempt = $Runtime.workflow_attempt
        extension_artifact_id = $ArtifactId
        extension_sha256 = $AddonHash
        cpu = 'arm64'
        os_version = $Runtime.runtime_host.os_version
        os_build = $Runtime.runtime_host.os_build
        blender_version = $pin.version
        blender_distribution_sha256 = $pin.sha256
        blender_sha256 = 'b' * 64
        extension_install = 'success'
        installed_import = 'success'
    }
}
