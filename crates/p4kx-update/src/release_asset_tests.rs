// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Value, json};

use super::select_asset;
use crate::{
    Architecture, OperatingSystem, PackageKind, Platform, TargetDefinition, asset_filename,
    supported_targets,
};

const VERSION: &str = "0.5.2";
const WINDOWS_X64: Platform = Platform {
    os: OperatingSystem::Windows,
    arch: Architecture::Amd64,
};
const MSI: &str = "P4KX-0.5.2-windows-x86_64.msi";
const TARGET_MSI: &str = "P4KX-0.5.2-x86_64-pc-windows-msvc.msi";
const LEGACY_MSI: &str = "P4KX-0.5.2-x86_64.msi";

fn asset(name: &str) -> Value {
    json!({
        "name": name,
        "browser_download_url": format!("https://github.com/p4kx-org/p4kx/releases/download/v{VERSION}/{name}")
    })
}

fn assets_for<'a>(
    targets: impl IntoIterator<Item = &'a TargetDefinition>,
) -> Result<Value, Box<dyn std::error::Error>> {
    let mut assets = Vec::new();
    for target in targets {
        for package in &target.packages {
            let name = asset_filename(VERSION, target.platform(), *package)?
                .ok_or("unsupported package")?;
            assets.push(asset(&name));
        }
    }
    Ok(Value::Array(assets))
}

#[test]
fn every_native_platform_and_package_selects_only_its_compatible_asset()
-> Result<(), Box<dyn std::error::Error>> {
    let targets = supported_targets()?;
    let assets = assets_for(&targets)?;
    for target in targets {
        for package in &target.packages {
            let selected = select_asset(VERSION, target.platform(), *package, &assets)?
                .ok_or("asset missing")?;
            assert_eq!(selected.target, target.target);
            assert_eq!(selected.package, *package);
            assert_eq!(
                Some(selected.name),
                asset_filename(VERSION, target.platform(), *package)?
            );
        }
    }
    Ok(())
}

#[test]
fn assets_for_another_architecture_do_not_match() -> Result<(), Box<dyn std::error::Error>> {
    let targets = supported_targets()?;
    for target in &targets {
        let assets = assets_for(
            targets
                .iter()
                .filter(|other| other.platform() != target.platform()),
        )?;
        for package in &target.packages {
            assert_eq!(
                select_asset(VERSION, target.platform(), *package, &assets)?,
                None
            );
        }
    }
    Ok(())
}

#[test]
fn rust_target_filenames_still_resolve_on_every_platform() -> Result<(), Box<dyn std::error::Error>>
{
    let contract = crate::platform::manifest()?;
    for target in &contract.targets {
        for package in &target.packages {
            let suffix = contract.packages.get(package).ok_or("missing suffix")?;
            let name = format!("P4KX-{VERSION}-{}{suffix}", target.target);
            let assets = json!([asset(&name)]);
            let selected = select_asset(VERSION, target.platform(), *package, &assets)?
                .ok_or("missing target-specific asset")?;
            assert_eq!(selected.name, name);
            assert_eq!(selected.target, target.target);
            assert_eq!(selected.package, *package);
        }
    }
    Ok(())
}

#[test]
fn only_windows_amd64_accepts_its_historical_asset_names() -> Result<(), Box<dyn std::error::Error>>
{
    let legacy = json!([asset(LEGACY_MSI), asset("P4KX-0.5.2-x86_64-portable.zip")]);
    for target in supported_targets()? {
        for package in &target.packages {
            let selected = select_asset(VERSION, target.platform(), *package, &legacy)?;
            assert_eq!(
                selected.is_some(),
                target.os == OperatingSystem::Windows && target.arch == Architecture::Amd64
            );
        }
    }
    Ok(())
}

#[test]
fn malformed_duplicate_or_untrusted_assets_fall_back_to_the_release_page()
-> Result<(), Box<dyn std::error::Error>> {
    let platform = Platform {
        os: OperatingSystem::Windows,
        arch: Architecture::Arm64,
    };
    let name = "P4KX-0.5.2-aarch64-pc-windows-msvc.msi";
    for assets in [
        Value::Null,
        json!({}),
        json!([]),
        json!([{"name": name}]),
        json!([{"name":name, "browser_download_url":"javascript:bad"}]),
        json!([{"name":name, "browser_download_url":"https://example.invalid/package.msi"}]),
        json!([asset(name), asset(name)]),
    ] {
        assert_eq!(
            select_asset(VERSION, platform, PackageKind::Msi, &assets)?,
            None
        );
    }
    Ok(())
}

#[test]
fn canonical_assets_take_precedence_and_wrong_package_os_is_rejected()
-> Result<(), Box<dyn std::error::Error>> {
    let assets = json!([asset(LEGACY_MSI), asset(TARGET_MSI), asset(MSI)]);
    assert_eq!(
        select_asset(VERSION, WINDOWS_X64, PackageKind::Msi, &assets)?
            .ok_or("missing asset")?
            .name,
        MSI
    );
    assert_eq!(
        select_asset(VERSION, WINDOWS_X64, PackageKind::Deb, &assets)?,
        None
    );
    let alternatives = json!([asset(LEGACY_MSI), asset(TARGET_MSI)]);
    assert_eq!(
        select_asset(VERSION, WINDOWS_X64, PackageKind::Msi, &alternatives)?
            .ok_or("missing fallback")?
            .name,
        TARGET_MSI
    );
    Ok(())
}

#[test]
fn conflicting_assets_cannot_select_a_lower_priority_link() -> Result<(), Box<dyn std::error::Error>>
{
    let mut wrong_url = asset(TARGET_MSI);
    wrong_url["name"] = json!(MSI);
    for assets in [
        json!([asset(TARGET_MSI), asset(MSI), asset(MSI)]),
        json!([asset(TARGET_MSI), {"name": MSI}]),
        json!([asset(LEGACY_MSI), asset(TARGET_MSI), asset(TARGET_MSI)]),
        json!([asset(LEGACY_MSI), {"name": TARGET_MSI}]),
        json!([asset(TARGET_MSI), wrong_url]),
    ] {
        assert_eq!(
            select_asset(VERSION, WINDOWS_X64, PackageKind::Msi, &assets)?,
            None,
            "ambiguous or mismatched asset must use the Release page"
        );
    }
    Ok(())
}
