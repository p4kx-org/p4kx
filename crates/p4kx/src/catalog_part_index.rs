// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use anyhow::Result;
use p4kx_export::catalog_queries::equipment::{EquipmentVisitSummary, ItemDefinitionSelection};
use p4kx_export::catalog_queries::part_index::PartIndexEntry;
use p4kx_export::catalog_queries::{
    CatalogQuerySession, CatalogRecordSelection, DatasetAvailability, QueryBuild,
};
use p4kx_extraction::CancelToken;
use serde::Serialize;

use super::query_output::{self, Rows, StagedJson};
use crate::{catalog_input, exit};

const VERSION: u8 = 1;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Row<'read> {
    record_index: u32,
    #[serde(flatten)]
    entry: &'read PartIndexEntry<'read>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Summary<'session> {
    version: u8,
    build: Option<QueryBuild<'session>>,
    requested_languages: Vec<&'static str>,
    complete: bool,
    items: EquipmentVisitSummary,
}

pub(super) fn stage(
    session: &CatalogQuerySession<'_>,
    selection: CatalogRecordSelection,
    cancel: &CancelToken,
    output: &mut StagedJson,
) -> Result<u8> {
    let parsed = session
        .parsed(Some(cancel))
        .map_err(catalog_input::into_anyhow)?;
    let selection = match &selection {
        CatalogRecordSelection::RecordIndex(index) => {
            ItemDefinitionSelection::RecordIndices(std::slice::from_ref(index))
        }
        _ => ItemDefinitionSelection::Records(selection),
    };
    let mut rows = Rows::start(output)?;
    let items = parsed
        .visit_part_index(selection, Some(cancel), |record_index, entry| {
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
    rows.finish(&Summary {
        version: VERSION,
        build: session.build().map(QueryBuild::from),
        requested_languages: session
            .languages()
            .iter()
            .map(|language| language.code())
            .collect(),
        complete,
        items,
    })?;
    Ok(if complete {
        exit::SUCCESS
    } else {
        exit::PARTIAL_FAILURE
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
    use p4kx_extraction::{Archive, ArchiveWatch, CancelToken};
    use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntry, TestStruct};

    use super::StagedJson;
    use crate::exit;

    #[test]
    fn cancelled_or_changed_input_aborts_before_publication() -> anyhow::Result<()> {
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
            super::stage(&session, selection, &cancel, &mut output)?;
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
            super::stage(&session, selection, &cancel, &mut output).is_err(),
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
            super::stage(&session, selection, &CancelToken::new(), &mut output).is_err(),
            "changed Archive"
        );
        Ok(())
    }
}
