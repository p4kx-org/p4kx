// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use anyhow::Result;
use p4kx_export::catalog_queries::equipment::{EquipmentVisitSummary, ItemDefinitionSelection};
use p4kx_export::catalog_queries::part_index::PartIndexEntry;
use p4kx_export::catalog_queries::{
    CatalogQuerySession, CatalogRecordSelection, DatasetAvailability, QueryBuild, ValueSelection,
};
use p4kx_extraction::{CancelToken, EvidenceMode, EvidenceStatus};
use serde::Serialize;

use super::query_output::{self, Rows, StagedJson};
use crate::{catalog_input, exit};

const CHECKED_VERSION: u8 = 1;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Row<'read, Name> {
    record_index: u32,
    #[serde(flatten)]
    entry: &'read PartIndexEntry<'read, Name>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Summary<'session, Report> {
    version: u8,
    build: Option<QueryBuild<'session>>,
    requested_languages: Vec<&'static str>,
    #[serde(flatten)]
    report: Report,
}

#[derive(Serialize)]
struct Checked {
    complete: bool,
    items: EquipmentVisitSummary,
}

#[derive(Serialize)]
struct Values {
    items: ItemCounts,
    evidence: EvidenceStatus,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ItemCounts {
    availability: DatasetAvailability,
    owner_count: usize,
    selection: ValueSelection,
    missing_record_indices: Vec<u32>,
}

fn summary<'session, Report>(
    session: &'session CatalogQuerySession<'_>,
    version: u8,
    report: Report,
) -> Summary<'session, Report> {
    Summary {
        version,
        build: session.build().map(QueryBuild::from),
        requested_languages: session
            .languages()
            .iter()
            .map(|language| language.code())
            .collect(),
        report,
    }
}

const fn selected(selection: &CatalogRecordSelection) -> ItemDefinitionSelection<'_> {
    match selection {
        CatalogRecordSelection::RecordIndex(index) => {
            ItemDefinitionSelection::RecordIndices(std::slice::from_ref(index))
        }
        _ => ItemDefinitionSelection::Records(*selection),
    }
}

pub(super) fn stage(
    session: &CatalogQuerySession<'_>,
    selection: CatalogRecordSelection,
    cancel: &CancelToken,
    output: &mut StagedJson,
    mode: EvidenceMode,
) -> Result<u8> {
    if mode == EvidenceMode::ValuesOnly {
        return stage_values(session, selection, cancel, output);
    }
    let parsed = session
        .parsed(Some(cancel))
        .map_err(catalog_input::into_anyhow)?;
    let mut rows = Rows::start(output)?;
    let items = parsed
        .visit_part_index(selected(&selection), Some(cancel), |record_index, entry| {
            rows.push(&Row {
                record_index,
                entry,
            })
        })
        .map_err(query_output::visitor_error)?;
    let coverage = items.coverage();
    let complete = !matches!(items.availability(), DatasetAvailability::Unavailable)
        && items.missing_record_indices().is_empty()
        && coverage.unreadable_headers.is_empty()
        && coverage.unreadable_bodies.is_empty()
        && coverage.incomplete_fields.is_empty();
    rows.finish(&summary(
        session,
        CHECKED_VERSION,
        Checked { complete, items },
    ))?;
    Ok(if complete {
        exit::SUCCESS
    } else {
        exit::PARTIAL_FAILURE
    })
}

fn stage_values(
    session: &CatalogQuerySession<'_>,
    selection: CatalogRecordSelection,
    cancel: &CancelToken,
    output: &mut StagedJson,
) -> Result<u8> {
    let parsed = session
        .parsed(Some(cancel))
        .map_err(catalog_input::into_anyhow)?;
    let mut rows = Rows::start(output)?;
    let items = parsed
        .values_only()
        .visit_part_index(selected(&selection), Some(cancel), |record_index, entry| {
            rows.push(&Row {
                record_index,
                entry,
            })
        })
        .map_err(query_output::visitor_error)?;
    let failed = matches!(items.availability, DatasetAvailability::Unavailable)
        || !items.missing_record_indices.is_empty()
        || !items.selection.unreadable_headers.is_empty()
        || !items.selection.unreadable_bodies.is_empty();
    rows.finish(&summary(
        session,
        query_output::VALUES_VERSION,
        Values {
            items: ItemCounts {
                availability: items.availability,
                owner_count: items.owner_count,
                selection: items.selection,
                missing_record_indices: items.missing_record_indices,
            },
            evidence: items.evidence,
        },
    ))?;
    Ok(if failed {
        exit::PARTIAL_FAILURE
    } else {
        exit::SUCCESS
    })
}

#[cfg(test)]
mod tests {
    use std::fs::OpenOptions;
    use std::io::Write as _;
    use std::process::ExitCode;

    use p4kx_export::catalog_queries::{
        CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    };
    use p4kx_extraction::{Archive, ArchiveWatch, CancelToken, EvidenceMode};
    use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntry, TestStruct};

    use super::StagedJson;
    use crate::exit;

    #[test]
    fn cancelled_or_changed_input_aborts_before_publication() -> anyhow::Result<()> {
        for mode in [EvidenceMode::Checked, EvidenceMode::ValuesOnly] {
            check_stage(|session, selection, cancel, output| {
                super::stage(session, selection, cancel, output, mode)
            })?;
        }
        Ok(())
    }

    fn check_stage(
        render: impl Fn(
            &CatalogQuerySession<'_>,
            CatalogRecordSelection,
            &CancelToken,
            &mut StagedJson,
        ) -> anyhow::Result<u8>,
    ) -> anyhow::Result<()> {
        let scratch = tempfile::tempdir()?;
        let path = scratch.path().join("Data.p4k");
        let database = DataForgeBuilder::new()
            .version(8)
            .structure(TestStruct::new("Fixture"))
            .build();
        ArchiveBuilder::new()
            .entry(TestEntry::stored("Data/Game2.dcb", database))
            .write_to(&path)?;
        let archive = Archive::open(&path)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
        let selection = CatalogRecordSelection::All;
        let cancel = CancelToken::new();
        let watch = ArchiveWatch::new(&archive);
        let stage = || -> anyhow::Result<StagedJson> {
            let mut output = StagedJson::new(true)?;
            render(&session, selection, &cancel, &mut output)?;
            Ok(output)
        };
        let cancelled = stage()?;
        let changed = stage()?;
        cancel.cancel();
        let mut stdout = Vec::new();
        let error = cancelled
            .publish_checked(&watch, &cancel, &mut stdout)
            .err()
            .ok_or_else(|| anyhow::anyhow!("invalid stage was published"))?;
        assert_eq!(
            exit::for_error(&error),
            ExitCode::from(exit::PARTIAL_FAILURE),
            "cancelled exit"
        );
        assert!(stdout.is_empty(), "no bytes on cancellation");
        let mut output = StagedJson::new(true)?;
        assert!(
            render(&session, selection, &cancel, &mut output).is_err(),
            "cancelled session"
        );
        OpenOptions::new()
            .append(true)
            .open(&path)?
            .write_all(&[0])?;
        let error = changed
            .publish_checked(&watch, &CancelToken::new(), &mut stdout)
            .err()
            .ok_or_else(|| anyhow::anyhow!("invalid stage was published"))?;
        assert_eq!(
            exit::for_error(&error),
            ExitCode::from(exit::ARCHIVE_CHANGED),
            "mutation exit"
        );
        assert!(stdout.is_empty(), "no bytes after Archive mutation");
        assert!(
            render(&session, selection, &CancelToken::new(), &mut output).is_err(),
            "changed Archive"
        );
        Ok(())
    }
}
