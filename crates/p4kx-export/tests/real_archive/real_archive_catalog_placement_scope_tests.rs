// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::de::DeserializeSeed;
use serde_json::Value;

use super::super::TestResult;
use super::{ComparedRows, RowSelection};

#[test]
fn topology_scope_keeps_nested_ports_and_rejects_wrong_order_or_missing_identity() -> TestResult {
    use serde_json::json;
    for (selection, field) in [
        (RowSelection::NetworkRoot(7), "position"),
        (RowSelection::BindingRoot(7), "context"),
    ] {
        let row = |root: u32, ports: &[u32]| json!({(field):{"loadoutRecordIndex":root,"portOrdinals":ports}});
        let expected = [row(7, &[]), row(7, &[3, 4])];
        let [direct, nested] = &expected;
        let seed = ComparedRows::table("/synthetic", &expected, selection);
        let compare = |rows: Value| {
            seed.deserialize(&mut serde_json::Deserializer::from_str(&rows.to_string()))
        };
        assert_eq!(
            compare(json!([direct, row(6, &[3, 4]), nested]))?,
            json!(2),
            "the root includes direct and nested placements"
        );
        for invalid in [
            json!([direct]),
            json!([nested, direct]),
            json!([direct, row(7, &[3, 5])]),
            json!([direct, nested, nested]),
            json!([direct,nested,{(field):{"loadoutRecordIndex":4_294_967_296_u64}}]),
        ] {
            assert!(
                compare(invalid).is_err(),
                "invalid topology identity, count or order must fail"
            );
        }
    }
    Ok(())
}

#[test]
fn occurrence_scope_preserves_external_steps_and_full_markers() -> TestResult {
    use serde_json::json;
    let row = |root: u32, children: &[u32], steps: &[usize], encrypted: bool| {
        json!({
            "instanceId":{"state":"present","value":{
                "rootEntryIndex":root,"childNodeIndices":children,"externalChildStepIndices":steps
            },"sourceUsesRefs":["fixture"],"containsEncryptedSource":encrypted,"sourceSetComplete":true}
        })
    };
    let selected = row(3, &[4, 5], &[1], true);
    let sibling = row(3, &[4, 5], &[], true);
    let mut marker = selected.clone();
    super::super::project_full_value(&mut marker)?;
    let expected = [marker];
    let seed = ComparedRows::table("/synthetic", &expected, RowSelection::ExactOccurrence)
        .with_provenance_mode(p4kx_extraction::ProvenanceMode::MarkersOnly);
    let compare =
        |rows: Value| seed.deserialize(&mut serde_json::Deserializer::from_str(&rows.to_string()));
    assert_eq!(
        compare(json!([
            row(2, &[4, 5], &[1], true),
            sibling,
            selected,
            row(3, &[4, 6], &[1], true)
        ]))?,
        json!(1),
        "only the complete physical route matches"
    );
    for invalid in [
        json!([sibling]),
        json!([selected, selected]),
        json!([row(3, &[4, 5], &[1], false)]),
        json!([selected,{"instanceId":{"state":"present","value":{"rootEntryIndex":3,"childNodeIndices":[4,5]}}}]),
        json!([selected,{"instanceId":{"state":"absent","value":null}}]),
    ] {
        assert!(
            compare(invalid).is_err(),
            "invalid occurrence identity, count or markers must fail"
        );
    }
    Ok(())
}

#[test]
fn grid_scope_joins_on_outer_entry_and_compares_inner_descriptor() -> TestResult {
    use serde_json::json;
    let grid = |outer: u32, inner: u32| {
        json!({
            "container":{"state":"present","value":{"entryIndex":outer}},
            "descriptor":{"state":"present","value":{"entryIndex":inner}}
        })
    };
    let expected = [grid(5, 1)];
    let seed = ComparedRows::table("/synthetic", &expected, RowSelection::GridContainer(5));
    let compare =
        |rows: Value| seed.deserialize(&mut serde_json::Deserializer::from_str(&rows.to_string()));
    assert_eq!(
        compare(json!([grid(6, 1), grid(5, 1)]))?,
        json!(1),
        "the outer container disambiguates identical descriptor ordinals"
    );
    for invalid in [
        json!([grid(6, 1)]),
        json!([grid(5, 2)]),
        json!([grid(5, 1), grid(5, 2)]),
        json!([grid(5,1),{"container":{"state":"absent"}}]),
    ] {
        assert!(
            compare(invalid).is_err(),
            "invalid grid container or descriptor must fail"
        );
    }
    Ok(())
}
