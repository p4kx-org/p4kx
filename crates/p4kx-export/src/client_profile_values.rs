// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Build, CancelToken, EvidenceStatus};

use super::ArchiveValuesOnly;
use crate::catalog_query_session;
use crate::catalog_read::original;
use crate::client_profile_settings;
use crate::{CatalogError, ClientProfileSettings, ProfileKind};

/// Selected client profile contents and physical candidates without source assessments.
#[derive(Debug)]
#[non_exhaustive]
pub struct ClientProfileValues {
    /// Build of the open Archive, if available.
    pub build: Option<Build>,
    /// General and virtual-reality documents in canonical order.
    pub settings: ClientProfileSettings,
    /// Source evidence was skipped.
    pub evidence: EvidenceStatus,
}

impl ArchiveValuesOnly<'_> {
    /// Reads both authored client profiles without registering optional evidence.
    ///
    /// # Errors
    /// Returns an error for an Archive change, invalid physical input or cancellation.
    pub fn read_client_profile_settings(
        &self,
        cancel: Option<&CancelToken>,
    ) -> Result<ClientProfileValues, CatalogError> {
        self.profiles(|_| true, cancel)
    }

    /// Reads one profile and preserves both documents' directory candidates.
    ///
    /// # Errors
    /// Returns an error for an Archive change, invalid physical input or cancellation.
    pub fn read_client_profile_settings_for(
        &self,
        kind: ProfileKind,
        cancel: Option<&CancelToken>,
    ) -> Result<ClientProfileValues, CatalogError> {
        self.profiles(|candidate| candidate == kind, cancel)
    }

    fn profiles(
        &self,
        selected: impl Fn(ProfileKind) -> bool,
        cancel: Option<&CancelToken>,
    ) -> Result<ClientProfileValues, CatalogError> {
        catalog_query_session::watched(self.archive, cancel, || {
            original::with_entry_values(self.archive, |capture| {
                let settings = client_profile_settings::read_selected(
                    self.archive,
                    capture,
                    selected,
                    cancel,
                    None,
                )?;
                Ok(ClientProfileValues {
                    build: self.archive.build().cloned(),
                    settings,
                    evidence: EvidenceStatus::Unassessed,
                })
            })
        })
    }
}
