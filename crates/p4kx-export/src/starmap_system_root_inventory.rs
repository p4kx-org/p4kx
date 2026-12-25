// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{
    Archive, ArchiveWatch, Build, CancelToken, FieldOrigin, ProvenanceMode, SourceInventory,
    SourceUse, SourceValue, SourcedValue,
};

use super::ContainerRootStatus;
use crate::catalog_query_session::checkpoint;
use crate::catalog_read::original::{EntryCapture, PhysicalEntryRef, with_entry_capture_mode};
use crate::entry_source::EntrySource;
use crate::starmap_index::{Index, SystemRootCandidates};
use crate::{CatalogError, ExportAccountingError, HealthText, export_archive_health};

/// Canonical system-root candidates and directory coverage.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ContainerSystemRootInventory {
    /// Build metadata present in the watched Archive.
    pub build: Option<Build>,
    /// Observed winning-path groups in the same order as the Normal placement writer.
    pub roots: Vec<ContainerSystemRoot>,
    /// Encryption and completeness of the root-directory path observation.
    pub directory_origin: FieldOrigin,
    /// Empty source and use registers for the marker-only read.
    pub source_inventory: SourceInventory,
}

impl ContainerSystemRootInventory {
    /// Whether the original directory establishes the scope of the root survey.
    #[must_use]
    pub fn directory_complete(&self) -> bool {
        self.directory_origin.source_set_complete()
    }

    /// Whether the complete directory establishes one physical root for each system.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.directory_complete()
            && self.roots.iter().all(|root| {
                root.status.origin().source_set_complete() && root.selected_entry().is_some()
            })
    }
}

/// The winning directory path for one system with its observed physical candidates.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ContainerSystemRoot {
    /// Normalized system folder name.
    pub system: SourcedValue<HealthText>,
    /// Whether the observed candidates identify one root or an ambiguous path.
    pub status: SourcedValue<ContainerRootStatus>,
    /// All physical candidates at the winning path, in Archive directory order.
    pub candidates: Vec<SourcedValue<PhysicalEntryRef>>,
}

impl ContainerSystemRoot {
    /// Borrows the unique observed candidate, if the winning path has one physical Entry.
    #[must_use]
    pub const fn selected_entry(&self) -> Option<&PhysicalEntryRef> {
        let [candidate] = self.candidates.as_slice() else {
            return None;
        };
        candidate.value()
    }
}

/// Reads the original root directory choices of the Normal container placement writer.
/// A covered candidate identifies an Entry whose payload has yet to be inspected.
///
/// # Errors
/// Returns input evidence, Archive mutation or cancellation errors.
pub fn read_container_system_roots(
    archive: &Archive,
    cancel: Option<&CancelToken>,
) -> Result<ContainerSystemRootInventory, CatalogError> {
    checkpoint(cancel)?;
    let watch = ArchiveWatch::new(archive);
    let index = Index::new(archive);
    let choices = choose_roots(&index, cancel)?;
    let inventory = capture_roots(archive, &index, &choices, cancel)?;
    watch.check()?;
    checkpoint(cancel)?;
    Ok(inventory)
}

pub(super) struct RootChoice<'index> {
    pub(super) system: Arc<str>,
    pub(super) candidates: SystemRootCandidates<'index>,
}

pub(super) fn choose_roots<'index>(
    index: &'index Index<'_>,
    cancel: Option<&CancelToken>,
) -> Result<Vec<RootChoice<'index>>, CatalogError> {
    index
        .systems()
        .into_iter()
        .map(|(system, position)| {
            checkpoint(cancel)?;
            let candidates = index
                .system_root_candidates(position)
                .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
            Ok(RootChoice { system, candidates })
        })
        .collect()
}

pub(super) fn capture_roots(
    archive: &Archive,
    index: &Index<'_>,
    choices: &[RootChoice<'_>],
    cancel: Option<&CancelToken>,
) -> Result<ContainerSystemRootInventory, CatalogError> {
    with_entry_capture_mode(archive, ProvenanceMode::MarkersOnly, |capture| {
        read_root_inventory(capture, archive, index, choices, cancel)
    })
}

fn read_root_inventory(
    capture: &EntryCapture<'_>,
    archive: &Archive,
    index: &Index<'_>,
    choices: &[RootChoice<'_>],
    cancel: Option<&CancelToken>,
) -> Result<ContainerSystemRootInventory, CatalogError> {
    let sources = capture.source_uses();
    let directory = sources.observe_root_directory_paths(archive)?;
    let directory_complete =
        directory.is_some() && export_archive_health::inventory(archive).is_none();
    let directory_origin = sources.origin(directory.as_slice(), directory_complete);
    let roots = collect(
        capture,
        archive,
        index,
        choices,
        (directory.as_slice(), directory_complete),
        cancel,
    )?;
    let source_inventory = sources.finish_with(|| checkpoint(cancel))?;
    Ok(ContainerSystemRootInventory {
        build: archive.build().cloned(),
        roots,
        directory_origin,
        source_inventory,
    })
}

pub(super) fn collect(
    capture: &EntryCapture<'_>,
    archive: &Archive,
    index: &Index<'_>,
    choices: &[RootChoice<'_>],
    directory: (&[SourceUse], bool),
    cancel: Option<&CancelToken>,
) -> Result<Vec<ContainerSystemRoot>, CatalogError> {
    choices
        .iter()
        .map(|choice| {
            checkpoint(cancel)?;
            read_root(capture, archive, index, choice, directory, cancel)
        })
        .collect()
}

fn read_root(
    capture: &EntryCapture<'_>,
    archive: &Archive,
    index: &Index<'_>,
    choice: &RootChoice<'_>,
    (directory, mut complete): (&[SourceUse], bool),
    cancel: Option<&CancelToken>,
) -> Result<ContainerSystemRoot, CatalogError> {
    let (status, slots) = match &choice.candidates {
        SystemRootCandidates::Unique(slot) => {
            (ContainerRootStatus::Selected, std::slice::from_ref(*slot))
        }
        SystemRootCandidates::Ambiguous(slots) => (ContainerRootStatus::Ambiguous, *slots),
    };
    let sources = capture.source_uses();
    let mut candidates = Vec::with_capacity(slots.len());
    let mut uses = directory.to_vec();
    for &slot in slots {
        checkpoint(cancel)?;
        let entry = index
            .entries
            .get(slot)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let reference = EntrySource::outer(capture, archive, entry)?
            .receipt()
            .physical_reference(capture)?;
        let (inputs, known) = reference.contributions();
        uses.extend_from_slice(inputs);
        complete &= known;
        candidates.push(reference.into_cell(sources));
    }
    let shared = sources.shared_origin(&uses, complete);
    Ok(ContainerSystemRoot {
        system: sources.value_with_shared_origin(
            SourceValue::Present(HealthText::new(&choice.system)),
            &shared,
            &[],
            true,
        )?,
        status: sources.value_with_shared_origin(
            SourceValue::Present(status),
            &shared,
            &[],
            true,
        )?,
        candidates,
    })
}

#[cfg(test)]
mod tests {
    use p4kx_extraction::SourceLocation;
    use p4kx_testkit::{ArchiveBuilder, TestEntry};

    use super::{
        Archive, Index, ProvenanceMode, choose_roots, read_root_inventory, with_entry_capture_mode,
    };

    #[test]
    fn full_root_evidence_preserves_coordinates() -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("Data.p4k");
        ArchiveBuilder::new()
            .entry(TestEntry::stored(
                r"Data\ObjectContainers\PU\system\alpha\alphasystem.socpak",
                b"unopened root".as_slice(),
            ))
            .entry(TestEntry::stored(
                r"Data\ObjectContainers\PU\system\alpha\other.socpak",
                b"unopened lower-priority alternative".as_slice(),
            ))
            .write_to(&path)?;
        let archive = Archive::open(path)?;
        let index = Index::new(&archive);
        let choices = choose_roots(&index, None)?;
        let survey = with_entry_capture_mode(&archive, ProvenanceMode::Full, |capture| {
            read_root_inventory(capture, &archive, &index, &choices, None)
        })?;
        let directory_refs = survey.directory_origin.source_uses_refs();
        let directory_uses = survey.source_inventory.select_uses(directory_refs)?;
        let location = directory_uses
            .iter_uses()
            .next()
            .ok_or("directory observation")?
            .location();
        assert!(
            matches!(
                location,
                SourceLocation::ArchiveDirectoryPaths { start_entry_index, end_entry_index }
                    if start_entry_index.get() == 0 && end_entry_index.get() == 2
            ),
            "the observation covers the complete original directory range"
        );
        let [root] = survey.roots.as_slice() else {
            return Err("only one system group".into());
        };
        assert!(
            root.status.origin().source_set_complete(),
            "complete root selection"
        );
        assert!(
            directory_refs
                .iter()
                .all(|id| root.status.origin().source_uses_refs().contains(id)),
            "root selection references the directory range"
        );
        let [candidate] = root.candidates.as_slice() else {
            return Err("the preferred path identifies one physical candidate".into());
        };
        let candidate_uses = survey
            .source_inventory
            .select_uses(candidate.origin().source_uses_refs())?;
        assert_eq!(
            candidate_uses.iter_uses().len(),
            2,
            "physical path and directory ordinal"
        );
        Ok(())
    }
}
