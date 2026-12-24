// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogPublicationMode;
use p4kx_export::catalog_queries::{
    CatalogQuerySession, CatalogRecordSelection, ResourceGroupParentSnapshot,
};
use serde_json::Value;

use super::{fixture, parity, walk};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as proof;
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;
use crate::sdk_fixture_languages::NO_LANGUAGES;
use crate::sdk_marker_values as markers;

#[test]
fn group_values_keep_unreadable_headers_and_later_parent_choices() -> TestResult {
    let (_folder, archive) =
        common::open_bytes(fixture::unreadable_first_path()?, DcbOrigin::Plain)?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    parsed
        .values_only()
        .with_resource_groups(all, None, |values| {
            assert_eq!(
                values.selection.unreadable_headers,
                [0],
                "direct group failure"
            );
        })?;
    parsed
        .values_only()
        .with_resource_group_parents(all, None, |values| -> TestResult {
            assert_eq!(
                values.selection.unreadable_headers,
                [0],
                "physical child failure"
            );
            parsed.with_resource_group_parents(all, None, |checked| {
                markers::check(checked.rows(), &values.rows)
            })?
        })??;
    Ok(())
}

#[test]
fn parent_prefix_knowledge_distinguishes_earlier_and_later_field_failures() -> TestResult {
    for (origin, marker) in [
        (DcbOrigin::Plain, Some(false)),
        (DcbOrigin::Encrypted, Some(true)),
        (DcbOrigin::Unknown, None),
    ] {
        for before in [false, true] {
            let (_folder, archive) = common::open(&fixture::fault(before), origin)?;
            let catalog = parity::catalog(&archive, CatalogPublicationMode::DiagnosticPartial)?;
            let original = fixture::row(&catalog, "projections/resourceGroupParents", 2)?;
            let mut projected = original.clone();
            project_full_value(&mut projected)?;
            verify_failed_group(&catalog, original, before)?;
            CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?.with_resource_group_parents(
                CatalogRecordSelection::Guid(common::guid(fixture::CHILD).parse()?),
                None,
                |snapshot| field_failure(&snapshot, &projected, before, marker),
            )??;
            proof::closure(&catalog)?;
        }
    }
    Ok(())
}

fn field_failure(
    snapshot: &ResourceGroupParentSnapshot,
    projected: &Value,
    before: bool,
    marker: Option<bool>,
) -> TestResult {
    assert_marker_inventory(snapshot.source_inventory());
    let [row] = snapshot.rows() else {
        return Err("one selected physical child".into());
    };
    walk::parent(row, snapshot.source_inventory(), projected)?;
    assert_eq!(
        row.parent().origin().source_set_complete(),
        !before,
        "only an earlier failed group can hide a different winner"
    );
    let expected_marker = if before && marker == Some(false) {
        None
    } else {
        marker
    };
    assert_eq!(
        row.parent().origin().contains_encrypted_source(),
        expected_marker,
        "known encrypted contributors survive incomplete prefix knowledge"
    );
    let broken = u32::from(!before);
    assert_eq!(
        snapshot.dependency_coverage().incomplete_fields,
        [broken],
        "the exact original failed field remains visible"
    );
    assert!(
        snapshot.coverage().unreadable_bodies.is_empty(),
        "the selected child body is readable"
    );
    Ok(())
}

fn verify_failed_group(catalog: &Value, row: &Value, before: bool) -> TestResult {
    let broken = u32::from(!before);
    assert!(
        proof::rows(catalog, "/provenance/uses")?
            .iter()
            .any(|used| {
                used["role"] == "attempted"
                    && used.pointer("/location/type").and_then(Value::as_str) == Some("dataForge")
                    && used.pointer("/location/field").and_then(Value::as_str) == Some("groups")
                    && physical(used) == Some(broken)
            }),
        "the failed original field read remains an actual observation"
    );
    if !before {
        assert!(
            !proof::uses(catalog, proof::at(row, "/parent")?)?
                .into_iter()
                .any(|used| physical(used) == Some(broken)),
            "a later failed group contributes nothing to the established first parent"
        );
    }
    Ok(())
}

#[test]
fn reachable_unreadable_early_path_keeps_parent_choice_and_exact_failed_metadata_scope()
-> TestResult {
    let (_folder, archive) =
        common::open_bytes(fixture::unreadable_first_path()?, DcbOrigin::Plain)?;
    let catalog = parity::catalog(&archive, CatalogPublicationMode::DiagnosticPartial)?;
    let mut projected = fixture::row(&catalog, "projections/resourceGroupParents", 2)?.clone();
    project_full_value(&mut projected)?;
    verify_failed_path(&catalog)?;
    CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?.with_resource_group_parents(
        CatalogRecordSelection::Guid(common::guid(fixture::CHILD).parse()?),
        None,
        |snapshot| -> TestResult {
            assert_marker_inventory(snapshot.source_inventory());
            let [row] = snapshot.rows() else {
                return Err("one selected readable child".into());
            };
            walk::parent(row, snapshot.source_inventory(), &projected)?;
            assert_eq!(
                row.parent()
                    .value()
                    .and_then(Option::as_ref)
                    .ok_or("later readable parent")?
                    .target_record_index()
                    .value(),
                Some(&1),
                "the readable later winner stays explicit"
            );
            assert!(
                !row.parent().origin().source_set_complete(),
                "unreadable earlier metadata prevents complete prefix knowledge"
            );
            assert_eq!(
                row.parent().origin().contains_encrypted_source(),
                None,
                "an incomplete plain prefix stays unknown"
            );
            assert_eq!(
                snapshot.dependency_coverage().unreadable_headers,
                [0],
                "the exact failed physical header is retained"
            );
            Ok(())
        },
    )??;
    proof::closure(&catalog)
}

fn verify_failed_path(catalog: &Value) -> TestResult {
    assert!(
        proof::rows(catalog, "/provenance/uses")?
            .iter()
            .any(|used| {
                used["role"] == "attempted"
                    && used.pointer("/location/namespace").and_then(Value::as_str)
                        == Some("dataforgeRecordHeader")
                    && used.pointer("/location/field").and_then(Value::as_str) == Some("fileName")
                    && physical(used) == Some(0)
            }),
        "the actual failed lazy path getter is observed"
    );
    Ok(())
}

fn physical(used: &Value) -> Option<u32> {
    if used.pointer("/location/type").and_then(Value::as_str) == Some("dataForge") {
        u32::try_from(used.pointer("/location/recordIndex")?.as_u64()?).ok()
    } else if used.pointer("/location/namespace").and_then(Value::as_str)
        == Some("dataforgeRecordHeader")
    {
        used.pointer("/location/indices/0")?.as_str()?.parse().ok()
    } else {
        None
    }
}
