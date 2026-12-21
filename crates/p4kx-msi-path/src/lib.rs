// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Shared installer identity for the P4KX MSI and its native verification fixture.

use msi_path_guard::{InstallerId, InvalidInstallerId};

/// Selects the same ownership journal for every P4KX version and Windows architecture.
///
/// # Errors
/// Returns an error if the fixed product identifier violates the helper's ID contract.
pub fn installer_id() -> Result<InstallerId, InvalidInstallerId> {
    InstallerId::try_new("P4KX")
}

#[cfg(test)]
mod tests {
    use msi_path_guard::InvalidInstallerId;

    #[test]
    fn wix_captures_the_binding_from_the_existing_journal() -> Result<(), InvalidInstallerId> {
        let installer = super::installer_id()?;
        assert_eq!(
            installer.state_key(),
            r"Software\P4KX-Installer\PathOwnership"
        );
        let search = format!(r#"Key="{}" Name="Binding""#, installer.binding_key());
        let transport = include_str!("../../p4kx-gui/wix/path-transport.wxi");
        assert!(
            transport.contains(&search),
            "the MSI must read the same invocation the helper reserved"
        );
        Ok(())
    }
}
