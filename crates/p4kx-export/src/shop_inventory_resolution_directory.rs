// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeSet, HashMap};

use crate::shop_inventory_file::RecordedItems;
use p4kx_extraction::EvidenceMode;

use super::{
    Archive, CancelToken, CatalogError, Entry, EntryCapture, ExportLedger, Inventories,
    InventoryFileEvidence, InventoryFiles, ReadInventory, directory_origin, inventory_stem, source,
};

#[derive(Clone, Copy)]
enum DirectoryProjection<'scope> {
    Items,
    Targets(Option<&'scope BTreeSet<&'scope str>>),
}

impl Inventories {
    pub(crate) fn prepare_resolution(
        archive: &Archive,
        needed_bodies: &BTreeSet<&str>,
        targets: Option<&BTreeSet<&str>>,
        capture: &EntryCapture<'_>,
        ledger: &mut ExportLedger,
        cancel: Option<&CancelToken>,
    ) -> Result<(Self, usize), CatalogError> {
        Self::prepare_selective(
            archive,
            capture,
            ledger,
            cancel,
            DirectoryProjection::Targets(targets),
            |stem, entries| match entries {
                [entry] if needed_bodies.contains(stem) => Some(*entry),
                _ => None,
            },
        )
    }

    pub(crate) fn prepare_shop(
        archive: &Archive,
        stem: Option<&str>,
        capture: &EntryCapture<'_>,
        ledger: &mut ExportLedger,
        cancel: Option<&CancelToken>,
    ) -> Result<(Self, usize), CatalogError> {
        Self::prepare_shops(
            archive,
            |group| stem == Some(group),
            capture,
            ledger,
            cancel,
        )
    }

    pub(crate) fn prepare_shops(
        archive: &Archive,
        includes: impl Fn(&str) -> bool,
        capture: &EntryCapture<'_>,
        ledger: &mut ExportLedger,
        cancel: Option<&CancelToken>,
    ) -> Result<(Self, usize), CatalogError> {
        Self::prepare_selective(
            archive,
            capture,
            ledger,
            cancel,
            DirectoryProjection::Items,
            |group, entries| {
                if includes(group) {
                    entries.last().copied()
                } else {
                    None
                }
            },
        )
    }

    fn prepare_selective<'archive>(
        archive: &'archive Archive,
        capture: &EntryCapture<'_>,
        ledger: &mut ExportLedger,
        cancel: Option<&CancelToken>,
        projection: DirectoryProjection<'_>,
        select: impl Fn(&str, &[&'archive Entry]) -> Option<&'archive Entry>,
    ) -> Result<(Self, usize), CatalogError> {
        let targets = capture.source_uses().evidence_mode() == EvidenceMode::Checked
            || matches!(projection, DirectoryProjection::Targets(_));
        let occurrences = projection.survey(archive, cancel)?;
        let mut by_stem = HashMap::new();
        by_stem
            .try_reserve(occurrences.len())
            .map_err(CatalogError::JsonSourceAllocation)?;
        let mut payloads = 0;
        for (stem, entries) in occurrences {
            let selected = select(stem.as_str(), &entries);
            if !targets && selected.is_none() {
                continue;
            }
            let selected = selected.map(Entry::index);
            let mut files = InventoryFiles::default();
            for entry in entries {
                source::check_cancel(cancel)?;
                let evidence = if selected == Some(entry.index()) {
                    let (items, evidence) =
                        projection.read(archive, entry, capture, ledger, cancel)?;
                    files.selected = Some(items);
                    payloads += 1;
                    evidence
                } else if targets {
                    Some(InventoryFileEvidence::directory(archive, entry, capture)?)
                } else {
                    None
                };
                if let Some(evidence) = evidence {
                    source::push(&mut files.physical, evidence)?;
                }
            }
            by_stem.insert(stem, files);
        }
        let complete_directory = (targets || archive.root_directory_entry_count().is_some())
            && crate::export_archive_health::inventory(archive).is_none();
        Ok((
            Self {
                count: by_stem.len(),
                by_stem,
                complete_directory,
                directory_origin: directory_origin(archive, capture, complete_directory)?,
            },
            payloads,
        ))
    }
}

impl DirectoryProjection<'_> {
    fn read(
        self,
        archive: &Archive,
        entry: &Entry,
        capture: &EntryCapture<'_>,
        ledger: &mut ExportLedger,
        cancel: Option<&CancelToken>,
    ) -> Result<(RecordedItems, Option<InventoryFileEvidence>), CatalogError> {
        if capture.source_uses().evidence_mode() == EvidenceMode::Checked {
            let read = ReadInventory::read(archive, entry, capture, cancel)?;
            let (_, items, evidence) = read.retain(ledger);
            return Ok((items, Some(evidence)));
        }
        let items = RecordedItems::read_values(archive, entry, capture, ledger, cancel)?;
        let evidence = matches!(self, Self::Targets(_)).then(|| items.file_evidence(None));
        Ok((items, evidence))
    }

    fn survey<'archive>(
        self,
        archive: &'archive Archive,
        cancel: Option<&CancelToken>,
    ) -> Result<HashMap<String, Vec<&'archive Entry>>, CatalogError> {
        let mut occurrences: HashMap<String, Vec<&Entry>> = HashMap::new();
        for entry in archive.entries() {
            source::check_cancel(cancel)?;
            if let Some(stem) = inventory_stem(entry) {
                if let Self::Targets(Some(targets)) = self
                    && !targets.contains(stem.as_str())
                {
                    continue;
                }
                occurrences
                    .try_reserve(1)
                    .map_err(CatalogError::JsonSourceAllocation)?;
                source::push(occurrences.entry(stem).or_default(), entry)?;
            }
        }
        Ok(occurrences)
    }
}
