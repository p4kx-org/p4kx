// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, Guid, SourcedValue};

use super::{PaintAppearance, PaintCompatibilityRow, PaintCompatibilityVisitSummary, visit};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};

/// Selects Paint rows by a physical owner or by one of their authored links.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum PaintLinkSelection {
    /// Selects Paint items by GUID, physical index or all admitted records.
    Paints(CatalogRecordSelection),
    /// Keeps the rows compatible with a vehicle GUID.
    Vehicle(Guid),
    /// Keeps the rows with this attachment manufacturer GUID.
    Logo(Guid),
    /// Keeps the rows referencing this palette in at least one geometry slot.
    Palette(Guid),
}

impl PaintLinkSelection {
    /// Tests an already projected row without reading the Archive or rebuilding the fleet.
    #[must_use]
    pub fn matches(self, row: &PaintCompatibilityRow<'_>) -> bool {
        match self {
            Self::Paints(selection) => match selection {
                CatalogRecordSelection::All => true,
                CatalogRecordSelection::Guid(guid) => row.paint().item_guid() == guid,
                CatalogRecordSelection::RecordIndex(index) => row.record_index() == index,
            },
            Self::Vehicle(guid) => row.paint().ship_guids().any(|id| id == guid),
            Self::Logo(_) | Self::Palette(_) => self.selects_appearance(row.paint().appearance()),
        }
    }

    pub(super) const fn owners(self) -> CatalogRecordSelection {
        match self {
            Self::Paints(selection) => selection,
            Self::Vehicle(_) | Self::Logo(_) | Self::Palette(_) => CatalogRecordSelection::All,
        }
    }

    pub(super) fn selects_appearance(self, appearance: Option<&PaintAppearance>) -> bool {
        match self {
            Self::Paints(_) | Self::Vehicle(_) => true,
            Self::Logo(guid) => appearance
                .and_then(|look| look.logo_guid.as_ref())
                .and_then(SourcedValue::value)
                .is_some_and(|id| id.get() == guid),
            Self::Palette(guid) => appearance.is_some_and(|look| {
                look.palette_slots
                    .iter()
                    .any(|slot| slot.palette_guid.value().is_some_and(|id| id.get() == guid))
            }),
        }
    }
}

/// Visits the matching Paint rows with all compatible vehicles and authored palette slots.
///
/// # Errors
/// Returns Archive, source-accounting, cancellation or visitor errors.
pub fn visit_paint_links<E: From<CatalogError>>(
    archive: &Archive,
    selection: PaintLinkSelection,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(PaintCompatibilityRow<'_>) -> Result<(), E>,
) -> Result<PaintCompatibilityVisitSummary, E> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .visit_paint_links(selection, cancel, visit)
}

impl CatalogQuerySession<'_> {
    /// Visits selected Paint links through the reusable Archive session.
    ///
    /// # Errors
    /// Returns the errors of [`visit_paint_links`].
    pub fn visit_paint_links<E: From<CatalogError>>(
        &self,
        selection: PaintLinkSelection,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(PaintCompatibilityRow<'_>) -> Result<(), E>,
    ) -> Result<PaintCompatibilityVisitSummary, E> {
        self.parsed(cancel)?
            .visit_paint_links(selection, cancel, visit)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Visits Paint links in the parsed DataForge, preserving each matching owner's full row.
    ///
    /// # Errors
    /// Returns the errors of [`visit_paint_links`].
    pub fn visit_paint_links<E: From<CatalogError>>(
        &self,
        selection: PaintLinkSelection,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(PaintCompatibilityRow<'_>) -> Result<(), E>,
    ) -> Result<PaintCompatibilityVisitSummary, E> {
        self.project_fallible(cancel, |archive, entry, forge| {
            let origins = entry.records(archive)?;
            let input = OriginalCatalogInput::new(forge, &origins);
            visit::visit_scope(archive, &input, selection, cancel, visit)
        })
    }
}
