// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The texts that name the catalog of a job in its progress and outcome windows.

use p4kx_export::CatalogPublicationMode;

use crate::{BasetoolText as B, CatalogProfile, CatalogText as T, Text};

/// The texts naming the catalog of one profile.
#[derive(Debug, Clone, Copy)]
pub(super) struct Wording {
    /// The title of the progress window.
    pub(super) running: Text,
    /// The line shown while the catalog is built without counts, or `None` for the Record
    /// progress bar.
    pub(super) building: Option<Text>,
    pub(super) cancelled_title: Text,
    pub(super) cancelled: Text,
    pub(super) failed_title: Text,
    /// Takes `path` and `reason`.
    pub(super) failed: Text,
    /// Takes `path`.
    pub(super) stopped: Text,
    /// Takes `path`.
    pub(super) is_archive: Text,
}

impl Wording {
    pub(super) const fn of(profile: CatalogProfile) -> Self {
        match profile {
            CatalogProfile::Basetool => Self {
                running: Text::Basetool(B::RunningTitle),
                building: Some(Text::Basetool(B::Building)),
                cancelled_title: Text::Basetool(B::CancelledTitle),
                cancelled: Text::Basetool(B::Cancelled),
                failed_title: Text::Basetool(B::FailedTitle),
                failed: Text::Basetool(B::Failed),
                stopped: Text::Basetool(B::Stopped),
                is_archive: Text::Basetool(B::IsArchive),
            },
            CatalogProfile::Standard(mode) => Self {
                running: Text::Catalog(
                    if matches!(mode, CatalogPublicationMode::DiagnosticPartial) {
                        T::DiagnosticRunningTitle
                    } else {
                        T::RunningTitle
                    },
                ),
                building: None,
                cancelled_title: Text::Catalog(T::CancelledTitle),
                cancelled: Text::Catalog(T::Cancelled),
                failed_title: Text::Catalog(T::FailedTitle),
                failed: Text::Catalog(T::Failed),
                stopped: Text::Catalog(T::Stopped),
                is_archive: Text::Catalog(T::IsArchive),
            },
        }
    }
}
