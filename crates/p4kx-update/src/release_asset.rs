// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::iter;

use serde_json::Value;

use crate::{Architecture, OperatingSystem, PackageKind, Platform, PlatformError};

/// A compatible package link advertised by a Release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    /// The exact asset filename.
    pub name: String,
    /// The GitHub URL opened when the user follows the update hint.
    pub url: String,
    /// The selected native Rust target.
    pub target: String,
    /// The selected package format.
    pub package: PackageKind,
}

pub(crate) fn select_asset(
    version: &str,
    platform: Platform,
    package: PackageKind,
    assets: &Value,
) -> Result<Option<ReleaseAsset>, PlatformError> {
    let contract = crate::platform::manifest()?;
    let Some(native) = contract.package(platform, package) else {
        return Ok(None);
    };
    let Some(assets) = assets.as_array() else {
        return Ok(None);
    };
    let historical = match (platform.os, platform.arch) {
        (OperatingSystem::Windows, Architecture::Amd64) => Some("x86_64"),
        _ => None,
    };
    let alternatives = iter::once(native.row.target.as_str())
        .chain(historical)
        .map(|label| format!("P4KX-{version}-{label}{}", native.suffix));
    let names = iter::once(native.filename(version)).chain(alternatives);
    for name in names {
        let mut matching = assets
            .iter()
            .filter(|asset| asset.get("name").and_then(Value::as_str) == Some(&name));
        let Some(candidate) = matching.next() else {
            continue;
        };
        let url = format!("https://github.com/p4kx-org/p4kx/releases/download/v{version}/{name}");
        if matching.next().is_some()
            || candidate
                .get("browser_download_url")
                .and_then(Value::as_str)
                != Some(&url)
        {
            return Ok(None);
        }
        return Ok(Some(ReleaseAsset {
            name,
            url,
            target: native.row.target.clone(),
            package,
        }));
    }
    Ok(None)
}

#[cfg(test)]
#[path = "release_asset_tests.rs"]
mod tests;
