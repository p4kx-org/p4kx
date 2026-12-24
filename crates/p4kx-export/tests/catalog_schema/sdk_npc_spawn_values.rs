// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::npc_spawns::{
    NpcSpawnDefinitionFamily, NpcSpawnDefinitionRows as Rows, NpcSpawnDefinitionSnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{CancelToken, EvidenceStatus};

use super::super::record_values;
use super::{DATASETS, TestResult, auto_spawn_fixture, npc_fixture};
use crate::sdk_marker_values;

#[test]
fn npc_spawn_values_preserve_family_selection_and_unresolved_references() -> TestResult {
    let (_folder, archive) = super::open(&auto_spawn_fixture::extend(npc_fixture::database()))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    for (family, _) in DATASETS {
        for selection in [
            CatalogRecordSelection::All,
            CatalogRecordSelection::RecordIndex(u32::MAX),
        ] {
            parsed.with_npc_spawn_definitions(family, selection, None, |checked| {
                compare(&parsed, family, selection, &checked)
            })??;
        }
    }
    let cancel = CancelToken::new();
    cancel.cancel();
    let mut delivered = false;
    let result = parsed.values_only().with_npc_spawn_definitions(
        NpcSpawnDefinitionFamily::Spawns,
        CatalogRecordSelection::All,
        Some(&cancel),
        |_| delivered = true,
    );
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "pre-cancelled query must stop"
    );
    assert!(!delivered, "pre-cancelled query delivered a snapshot");
    Ok(())
}

pub(super) fn compare(
    parsed: &ParsedCatalogQueries<'_>,
    family: NpcSpawnDefinitionFamily,
    selection: CatalogRecordSelection,
    checked: &NpcSpawnDefinitionSnapshot<'_>,
) -> TestResult {
    parsed.values_only().with_npc_spawn_definitions(
        family,
        selection,
        None,
        |values| -> TestResult {
            assert!(
                matches!(values.evidence, EvidenceStatus::Unassessed),
                "source checks were skipped"
            );
            assert_eq!(values.build, checked.build, "Archive build");
            record_values::check_selection(&checked.coverage, &values.selection);
            record_values::check_availability(checked.availability, values.availability)?;
            match (&checked.rows, &values.rows) {
                (Rows::Archetypes(expected), Rows::Archetypes(actual)) => {
                    sdk_marker_values::check(expected, actual)
                }
                (Rows::ClassPools(expected), Rows::ClassPools(actual)) => {
                    sdk_marker_values::check(expected, actual)
                }
                (Rows::Spawns(expected), Rows::Spawns(actual)) => {
                    sdk_marker_values::check(expected, actual)
                }
                (Rows::Sets(expected), Rows::Sets(actual)) => {
                    sdk_marker_values::check(expected, actual)
                }
                (Rows::Encounters(expected), Rows::Encounters(actual)) => {
                    sdk_marker_values::check(expected, actual)
                }
                _ => Err("NPC spawn family selection changed".into()),
            }
        },
    )?
}
