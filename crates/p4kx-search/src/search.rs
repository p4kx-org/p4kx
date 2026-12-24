// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, DataForge, DataForgeEntry, DataForgeError, DataForgeLoadError, EvidenceMode,
};
use thiserror::Error;

use crate::{
    Found, Needle, ObservedSearch, SearchOptions, SearchReport, Source, Unavailable, entries,
    localization, search_records,
};

/// A search that could not run.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum SearchError {
    /// The Archive's DataForge cannot be read.
    #[error(transparent)]
    DataForge(#[from] DataForgeLoadError),
    /// The Archive's DataForge cannot be opened.
    #[error("the DataForge cannot be opened")]
    DataForgeOpen(#[source] DataForgeError),
}

/// Searches `archive` in the sources of `options`, in the order Records, localisation, Entries.
///
/// The DataForge is read for the search of Records and dropped with it. An Archive without a
/// DataForge adds [`Unavailable`] to the report instead of failing. Returns `Ok(None)` once `stop`
/// has returned `true`.
///
/// # Errors
///
/// Returns a [`SearchError`] when the DataForge exists but cannot be read, e.g. because it is
/// encrypted and the Archive has no key.
pub fn search(
    archive: &Archive,
    needle: &Needle,
    options: &SearchOptions,
    stop: &(dyn Fn() -> bool + Sync),
) -> Result<Option<SearchReport>, SearchError> {
    let entry = read_entry(archive, options)?;
    let forge = entry
        .as_ref()
        .map(DataForgeEntry::open)
        .transpose()
        .map_err(SearchError::DataForgeOpen)?;
    Ok(search_in(archive, forge.as_ref(), needle, options, stop))
}

/// Searches an Archive and keeps its actual returned hit origins.
///
/// # Errors
///
/// Returns the same DataForge read or open errors as [`search`].
pub fn search_observed<'archive>(
    archive: &'archive Archive,
    needle: &Needle,
    options: &SearchOptions,
    stop: &(dyn Fn() -> bool + Sync),
) -> Result<Option<ObservedSearch<'archive>>, SearchError> {
    let entry = read_entry(archive, options)?;
    search_observed_with_dataforge(archive, entry.as_ref(), needle, options, stop)
}

fn read_entry(
    archive: &Archive,
    options: &SearchOptions,
) -> Result<Option<DataForgeEntry>, SearchError> {
    Ok(if options.sources.contains(Source::Records) {
        match DataForgeEntry::read(archive) {
            Ok(entry) => Some(entry),
            Err(DataForgeLoadError::Missing) => None,
            Err(error) => return Err(error.into()),
        }
    } else {
        None
    })
}

/// Searches using the supplied physical DataForge read and the Archive’s other sources.
///
/// # Errors
///
/// Returns a DataForge open error when a selected supplied database cannot be opened.
pub fn search_observed_with_dataforge<'archive>(
    archive: &'archive Archive,
    entry: Option<&DataForgeEntry>,
    needle: &Needle,
    options: &SearchOptions,
    stop: &(dyn Fn() -> bool + Sync),
) -> Result<Option<ObservedSearch<'archive>>, SearchError> {
    let entry = entry.filter(|_| options.sources.contains(Source::Records));
    let forge = entry
        .map(DataForgeEntry::open)
        .transpose()
        .map_err(SearchError::DataForgeOpen)?;
    let Some(mut result) = search_sources(
        archive,
        forge.as_ref(),
        needle,
        options,
        stop,
        EvidenceMode::Checked,
    ) else {
        return Ok(None);
    };
    if !result.report.records.is_empty()
        && let (Some(owner), Some(forge)) = (entry, forge.as_ref())
    {
        result.record_origin = owner.origin_of(forge).cloned();
        result.record_structures = result
            .report
            .records
            .iter()
            .map(|hit| {
                forge
                    .record(hit.record_index)
                    .and_then(|record| record.struct_type().ok())
                    .map(|structure| structure.index())
            })
            .collect();
    }
    Ok(Some(result))
}

/// Searches `archive` like [`search`] with a DataForge the caller already holds.
///
/// A window searches the one it keeps in memory. Without `forge` the search of Records adds
/// [`Unavailable`] to the report. Returns `None` once `stop` has returned `true`.
#[must_use]
pub fn search_in<'f>(
    archive: &Archive,
    forge: Option<&'f DataForge<'f>>,
    needle: &Needle,
    options: &SearchOptions,
    stop: &(dyn Fn() -> bool + Sync),
) -> Option<SearchReport> {
    search_sources(
        archive,
        forge,
        needle,
        options,
        stop,
        EvidenceMode::ValuesOnly,
    )
    .map(|result| result.report)
}

fn search_sources<'archive, 'forge>(
    archive: &'archive Archive,
    forge: Option<&'forge DataForge<'forge>>,
    needle: &Needle,
    options: &SearchOptions,
    stop: &(dyn Fn() -> bool + Sync),
    mode: EvidenceMode,
) -> Option<ObservedSearch<'archive>> {
    let mut result = ObservedSearch::default();
    let report = &mut result.report;
    if options.sources.contains(Source::Records) {
        match forge {
            Some(forge) => {
                let found = search_records(forge, needle, options, stop)?;
                take(report, Source::Records, found, |report| &mut report.records);
            }
            None => report.unavailable.push(Unavailable {
                source: Source::Records,
                reason: DataForgeLoadError::Missing.to_string(),
            }),
        }
    }
    if options.sources.contains(Source::Localization) {
        let found = if mode == EvidenceMode::Checked {
            let localized = localization::observed(archive, needle, options, stop)?;
            result.localization_origins = localized.origins;
            result.localization_lines = localized
                .found
                .hits
                .iter()
                .map(|hit| hit.line_index)
                .collect();
            localized.found.map_hits(|located| located.hit)
        } else {
            localization::search_localization(archive, needle, options, stop)?
        };
        take(report, Source::Localization, found, |report| {
            &mut report.localization
        });
    }
    if options.sources.contains(Source::Entries) {
        let found = if mode == EvidenceMode::Checked {
            let found = entries::observed(archive, needle, options, stop)?;
            result.entry_origins = found.hits.iter().map(|hit| hit.source).collect();
            found.map_hits(|located| located.hit)
        } else {
            entries::search_entries(archive, needle, options, stop)?
        };
        take(report, Source::Entries, found, |report| &mut report.entries);
    }
    Some(result)
}

fn take<T>(
    report: &mut SearchReport,
    source: Source,
    found: Found<T>,
    hits: impl FnOnce(&mut SearchReport) -> &mut Vec<T>,
) {
    *hits(report) = found.hits;
    if found.has_more {
        report.has_more = report.has_more.with(source);
    }
    report.stats.merge(&found.stats);
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use p4kx_extraction::{Archive, DataForgeEntry, EvidenceMode};
    use p4kx_testkit::{
        ArchiveBuilder, DataForgeBuilder, GlobalIniBuilder, TestEntry, TestRecord, TestStruct,
        TestType, TestValue,
    };

    use super::{search, search_observed, search_sources};
    use crate::{Needle, SearchOptions};

    #[test]
    fn plain_hits_retain_values_and_skip_all_three_evidence_collections()
    -> Result<(), Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Data.p4k");
        let data = DataForgeBuilder::new()
            .structure(TestStruct::new("Thing").field("label", TestType::String))
            .record(
                TestRecord::new(1, "Thing", "Thing.A", "libs/a.xml")
                    .value("label", TestValue::text("match")),
            )
            .build();
        ArchiveBuilder::new()
            .entry(TestEntry::stored("Data/Game2.dcb", data))
            .entry(TestEntry::stored("Data/example.txt", b"match"))
            .entry(TestEntry::stored(
                "Data/Localization/english/global.ini",
                GlobalIniBuilder::new().text("title", "match").build(),
            ))
            .write_to(&path)?;
        let archive = Archive::open(&path)?;
        let entry = DataForgeEntry::read(&archive)?;
        let forge = entry.open()?;
        let needle = Needle::new("match")?;
        let options = SearchOptions::default();
        let checked =
            search_observed(&archive, &needle, &options, &|| false)?.ok_or("cancelled")?;
        let plain = search_sources(
            &archive,
            Some(&forge),
            &needle,
            &options,
            &|| false,
            EvidenceMode::ValuesOnly,
        )
        .ok_or("cancelled")?;
        assert_eq!(
            plain.report(),
            checked.report(),
            "ordered hits and accounting"
        );
        assert_eq!(
            search(&archive, &needle, &options, &|| false)?.as_ref(),
            Some(checked.report()),
            "plain public search"
        );
        assert_eq!(checked.record_structures.len(), 1, "record hit");
        assert_eq!(checked.localization_lines.len(), 1, "language hit");
        assert_eq!(checked.entry_origins.len(), 1, "entry hit");
        assert!(
            plain.record_structures.is_empty() && plain.record_origin.is_none(),
            "no record observations"
        );
        assert!(
            plain.localization_lines.is_empty() && plain.localization_origins.is_empty(),
            "no language observations"
        );
        assert!(
            plain.entry_origins.is_empty(),
            "no physical entry observations"
        );
        Ok(())
    }
}
