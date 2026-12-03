// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::build_catalog_from;
use p4kx_export::catalog_queries::equipment::loot_generation::LootGenerationSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{SourceInventory, SourceUseRole};
use serde_json::Value;

use super::{COMPONENT, OWNER_ID, constraints, database_with_other_owner, graph_for, rows};
use crate::health_origin_fixture::{Fixture, Input, TestResult, options};
use crate::loot_v3_origin::{self as origin, ExpectedOrigin};
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;

#[test]
fn sdk_loot_generation_selects_physical_aliases_and_preserves_encrypted_fields() -> TestResult {
    let input = Input::Encrypted;
    let fixture = Fixture::open(&database_with_other_owner(OWNER_ID), input, Vec::new())?;
    let forge = fixture.entry.open()?;
    let guid = forge.record(0).ok_or("first physical owner")?.guid();
    let session = CatalogQuerySession::from_entry(
        &fixture.archive,
        &fixture.entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    parsed.with_loot_generation_components(
        CatalogRecordSelection::Guid(guid),
        None,
        |snapshot| {
            assert_marker_inventory(snapshot.source_inventory());
            let positions: Vec<_> = snapshot
                .rows()
                .iter()
                .map(|row| {
                    let owner = row.owner();
                    (
                        owner.record_index().value().copied(),
                        owner.component_ordinal().value().copied(),
                    )
                })
                .collect();
            assert_eq!(
                positions,
                [(Some(0), Some(1)), (Some(0), Some(3)), (Some(3), Some(1))],
                "the shared GUID retains both physical owners and all original component positions"
            );
        },
    )?;
    let producer = build_catalog_from(
        &fixture.archive,
        &fixture.entry,
        options().with_full_provenance(),
    )?;
    let catalog: Value = serde_json::from_slice(producer.json())?;
    parsed.with_loot_generation_components(
        CatalogRecordSelection::RecordIndex(0),
        None,
        |snapshot| {
            verify_sdk_score(
                &snapshot,
                input,
                &catalog,
                producer.summary().source_inventory(),
            )
        },
    )??;
    Ok(())
}

fn verify_sdk_score(
    snapshot: &LootGenerationSnapshot<'_>,
    input: Input,
    catalog: &Value,
    inventory: &SourceInventory,
) -> TestResult {
    assert_marker_inventory(snapshot.source_inventory());
    let [first, _] = snapshot.rows() else {
        return Err("only the selected owner's two original components".into());
    };
    assert_eq!(
        first.source_type().value(),
        Some(&COMPONENT),
        "authored component type"
    );
    assert_eq!(
        first.authored_fields().roots().len(),
        1,
        "one authored root field"
    );
    let [original, next, other] = rows(catalog)? else {
        return Err("the Full producer lacks the original component owners".into());
    };
    assert_ne!(
        original.pointer("/ownerRecordIndex/value"),
        other.pointer("/ownerRecordIndex/value"),
        "the shared GUID still belongs to another physical Record"
    );
    for (sdk, original) in snapshot.rows().iter().zip([original, next]) {
        let mut marker = original.clone();
        project_full_value(&mut marker)?;
        assert_eq!(
            serde_json::to_value(sdk)?,
            marker,
            "exact owner components retain the canonical values and markers"
        );
    }
    let graph = graph_for(original)?;
    let score = graph.field(constraints(&graph)?, "futureScore")?;
    origin::verify(
        score.get("value").ok_or("original raw score")?,
        inventory,
        &ExpectedOrigin {
            encrypted: input.marker(),
            complete: true,
            uses: &[origin::value_use(11, "$value", SourceUseRole::Payload)],
        },
    )
    .map_err(|error| format!("scoped original score evidence: {error:?}"))?;
    Ok(())
}
