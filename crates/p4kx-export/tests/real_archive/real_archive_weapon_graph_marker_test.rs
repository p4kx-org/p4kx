// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::Archive;
use p4kx_testkit::{test_key, write_build_manifest};
use serde::de::DeserializeSeed as _;
use serde_json::Value;

use super::super::super::project_full_value;
use super::{ARRAYS, GraphArray, PLAYER, TestResult, read_graph};
use crate::commodity_v3_fixture::{self as source, DcbOrigin};

#[expect(
    dead_code,
    reason = "The graph witness uses one complete Player fixture and its animation documents."
)]
#[path = "../it/weapon_player_animation_fixture.rs"]
mod fixture;

#[test]
fn marker_graph_matches_full_player_and_each_ordered_array() -> TestResult {
    let (directory, _) = source::open_bytes_with_entries(
        fixture::database(),
        DcbOrigin::Encrypted,
        fixture::documents(),
    )?;
    write_build_manifest(
        directory.path(),
        "fixture",
        "1.2.3",
        "456",
        "animation-witness",
    )?;
    let archive = Archive::open_with_key(directory.path().join("fixture.p4k"), Some(test_key()))?;
    let result = read_graph(&archive, true)?;
    let cold = read_graph(&archive, false)?;
    assert_eq!(
        cold.marker_claim, result.marker_claim,
        "the cold graph covers the same original values and markers"
    );
    let graph = result.retained.ok_or("selected original graph rows")?;
    let options = p4kx_export::CatalogOptions {
        publication_mode: p4kx_export::CatalogPublicationMode::DiagnosticPartial,
        ..source::options()
    };
    let catalog: Value = serde_json::from_slice(
        p4kx_export::build_catalog(&archive, options.with_full_provenance())?.json(),
    )?;
    let mut player = catalog
        .pointer(PLAYER)
        .ok_or("physical Player selector")?
        .clone();
    project_full_value(&mut player)?;
    assert_eq!(player, graph.player, "independent Full Player projection");
    for (array, rows) in ARRAYS.into_iter().zip(graph.arrays) {
        verify_array(&catalog, array, rows)?;
    }
    Ok(())
}

fn verify_array(catalog: &Value, array: GraphArray, rows: super::OrderedRows) -> TestResult {
    let path = array.path();
    let original = catalog
        .pointer(path)
        .ok_or_else(|| format!("missing {path}"))?;
    let expected = rows.finish();
    let count = expected
        .deserialize(original)
        .map_err(|error| format!("{path}: {error}"))?;
    assert!(
        count.as_u64().is_some_and(|count| count > 0),
        "the fixture exercises {path}"
    );
    if matches!(array, GraphArray::Databases) {
        let mut reordered = original
            .as_array()
            .ok_or("physical database array")?
            .clone();
        assert!(
            reordered.len() >= 2,
            "two distinct reached animation databases"
        );
        reordered.swap(0, 1);
        assert!(
            expected.deserialize(&Value::Array(reordered)).is_err(),
            "reversing two original database slots must fail the retained row proof"
        );
    }
    Ok(())
}
