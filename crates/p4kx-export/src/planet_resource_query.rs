// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to original loose planet resource definitions.

use std::cell::OnceCell;

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry, ProvenanceMode, SourcedValue};

use super::lazy_loose_records::LazyLooseRecords;
use super::loose_definitions::{
    self, DefinitionRead, LooseDefinitionSnapshot, LooseDefinitionValues,
};
use super::{
    ArchiveValuesOnly, CatalogLanguageSelection, CatalogQuerySession, ParsedCatalogQueries,
    ValuesOnly,
};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
pub use crate::catalog_read::loose_archive_path::{LooseArchivePath, LooseArchivePathState};
use crate::catalog_read::loose_definition::Selection;
pub use crate::catalog_read::loose_definition::{
    DefinitionIssue, LooseDefinitionSelection as PlanetResourceSelection,
};
pub use crate::catalog_read::loose_record_link::LooseRecordCandidate;
use crate::catalog_read::loose_record_link::LooseRecordLink;
use crate::catalog_read::original::EntryCapture;
pub use crate::catalog_read::original::{PhysicalEntryIdentity, PhysicalEntryRef};
use crate::catalog_v3::catalog_definitions::planet_resource::{self, PlanetResourceTable};
pub use crate::catalog_v3::catalog_definitions::planet_resource::{
    PlanetPaletteReference, PlanetResource,
};
pub use crate::export_entry_counts::ExportEntryCounts;
use crate::export_ledger::ExportLedger;
pub use crate::guid_text::CatalogGuid;
use crate::{CatalogError, CatalogOptions};

const RESOURCES: DefinitionRead<PlanetResource> =
    DefinitionRead::Entries(planet_resource::KIND, project_archive);

/// Selected planet resources with their canonical rows, encryption markers and coverage.
pub type PlanetResourceSnapshot = LooseDefinitionSnapshot<PlanetResource>;

/// Reads original planet resources and their selected tint palette references.
///
/// Paths ignore ASCII case and accept either separator. Exact Entry and path selection
/// do not open unrelated resource bodies. GUID lookup reads the eligible resource
/// documents and resolves tint references only for matching rows.
///
/// # Errors
/// Returns a DataForge, Archive-change, source-accounting or cancellation error.
pub fn read_planet_resources(
    archive: &Archive,
    selection: PlanetResourceSelection<'_>,
    cancel: Option<&CancelToken>,
) -> Result<PlanetResourceSnapshot, CatalogError> {
    RESOURCES.read(archive, selection, cancel)
}

#[cfg(test)]
pub(crate) fn read_planet_resources_for_evidence(
    archive: &Archive,
    selection: PlanetResourceSelection<'_>,
) -> Result<PlanetResourceSnapshot, CatalogError> {
    loose_definitions::read_with_provenance_mode(
        archive,
        selection,
        None,
        planet_resource::KIND,
        ProvenanceMode::Full,
        |capture, ledger, options| project_archive(archive, capture, ledger, options, selection),
    )
}

fn project_archive(
    archive: &Archive,
    capture: &EntryCapture<'_>,
    ledger: &mut ExportLedger,
    options: &CatalogOptions<'_>,
    selection: Selection<'_>,
) -> Result<PlanetResourceTable, CatalogError> {
    let entry = OnceCell::new();
    let cancel = options.cancel;
    let records = LazyLooseRecords::new(archive, capture.source_uses(), cancel, &entry);
    planet_resource::read_selected(
        archive,
        capture,
        ledger,
        options,
        selection,
        |path, authored| {
            records.with_input(|original| resolve_tint(path, authored, original, cancel))
        },
    )
}

/// Reads the same selected rows with an already decoded DataForge Entry.
///
/// # Errors
/// Returns query errors or a source-origin mismatch for a foreign Entry.
pub fn read_planet_resources_from(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: PlanetResourceSelection<'_>,
    cancel: Option<&CancelToken>,
) -> Result<PlanetResourceSnapshot, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .read_planet_resources(selection, cancel)
}

impl CatalogQuerySession<'_> {
    /// Reads selected original planet resources through this Archive session.
    ///
    /// # Errors
    /// Returns a DataForge, Archive-change, source-accounting or cancellation error.
    pub fn read_planet_resources(
        &self,
        selection: PlanetResourceSelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<PlanetResourceSnapshot, CatalogError> {
        self.parsed(cancel)?
            .read_planet_resources(selection, cancel)
    }
}

fn resolve_tint(
    path: &SourcedValue<String>,
    authored: &str,
    original: &OriginalCatalogInput<'_, '_>,
    cancel: Option<&CancelToken>,
) -> Result<LooseRecordLink, CatalogError> {
    planet_resource::resolve_tint_record(path, authored, original.forge(), original, None, cancel)
}

impl ArchiveValuesOnly<'_> {
    /// Reads planet resource values, opening DataForge only for selected tint palette Record paths.
    ///
    /// # Errors
    /// Returns DataForge, Archive-change, source-accounting or cancellation errors.
    pub fn read_planet_resources(
        &self,
        selection: PlanetResourceSelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<LooseDefinitionValues<PlanetResource>, CatalogError> {
        RESOURCES.values(self.archive, selection, cancel)
    }
}

impl ValuesOnly<'_, '_> {
    /// Reads selected planet resources without assessing field origins or selection completeness.
    ///
    /// # Errors
    /// Returns Archive-change, source-accounting or cancellation errors.
    pub fn read_planet_resources(
        &self,
        selection: PlanetResourceSelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<LooseDefinitionValues<PlanetResource>, CatalogError> {
        loose_definitions::read_values(
            self.parsed,
            cancel,
            |archive, original, capture, ledger, options| {
                project_parsed(archive, original, capture, ledger, options, selection)
            },
        )
    }
}

impl ParsedCatalogQueries<'_> {
    /// Reads selected original planet resources using this parsed DataForge when needed.
    ///
    /// # Errors
    /// Returns an Archive-change, source-accounting or cancellation error.
    pub fn read_planet_resources(
        &self,
        selection: PlanetResourceSelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<PlanetResourceSnapshot, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            let origins = CatalogOrigins::for_archive_records_with_provenance_mode(
                archive,
                entry.entry(),
                ProvenanceMode::MarkersOnly,
            )?;
            let original = OriginalCatalogInput::new(forge, &origins);
            let capture = EntryCapture::for_input(&original);
            let (table, ledger) =
                loose_definitions::project(archive, cancel, |ledger, options| {
                    project_parsed(archive, &original, &capture, ledger, options, selection)
                })?;
            loose_definitions::finish(
                archive,
                &capture,
                selection,
                cancel,
                planet_resource::KIND,
                table,
                ledger,
            )
        })
    }
}

fn project_parsed(
    archive: &Archive,
    original: &OriginalCatalogInput<'_, '_>,
    capture: &EntryCapture<'_>,
    ledger: &mut ExportLedger,
    options: &CatalogOptions<'_>,
    selection: Selection<'_>,
) -> Result<PlanetResourceTable, CatalogError> {
    planet_resource::read_selected(
        archive,
        capture,
        ledger,
        options,
        selection,
        |path, authored| resolve_tint(path, authored, original, options.cancel),
    )
}
