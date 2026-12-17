// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::Path;

use serde_json::{Map, Value, json};

use super::super::resource_type_tests;
use super::super::selected_texts::SelectedTexts;
use super::{PATH, RecordTargets, ReducedError};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};

#[path = "resource_containers_fixture.rs"]
mod fixture;

use self::fixture::Layout;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

#[test]
fn a_shared_guid_does_not_assign_the_tank_capacity_to_its_alias() -> TestResult {
    with_targets(Layout::Full, |parsed, scratch, resources, groups| {
        let tanks = super::collect(parsed, scratch, None, resources, groups)?;
        let table = serde_json::to_value(tanks)?;
        let owner = &table["rows"][0];
        let (staged, _) = super::super::ship_equipment::collect(
            parsed,
            scratch,
            None,
            std::collections::BTreeMap::new(),
            &mut SelectedTexts::default(),
        )?;
        let rows = serde_json::to_value(staged.loadouts)?;
        let ports = rows[0]["ports"].as_array().ok_or("holder ports")?;
        for (name, index) in [("tank", 2), ("other", 3)] {
            let port = ports
                .iter()
                .find(|port| port["name"]["value"] == name)
                .ok_or("class-selected attachment")?;
            assert_eq!(port["itemGuid"], owner["ownerGuid"]);
            assert_eq!(port["itemRecordIndex"], present(index));
            assert_eq!(
                port["itemRecordIndex"] == owner["ownerRecordIndex"],
                name == "tank"
            );
        }
        Ok(())
    })
}

#[test]
fn tank_containers_keep_physical_order_units_and_sourced_links() -> TestResult {
    let table = projected(Layout::Full)?;
    let rows = table
        .get("rows")
        .and_then(Value::as_array)
        .ok_or("container rows")?;
    let [centi, micro, standard, unknown, base, null] = rows.as_slice() else {
        return Err("only the six containers on the physical tank".into());
    };

    for (ordinal, row) in (2..).zip(rows) {
        assert_eq!(row.get("ownerRecordIndex"), Some(&present(2)));
        assert_eq!(row.get("componentOrdinal"), Some(&present(ordinal)));
        assert_eq!(
            row.get("ownerGuid"),
            Some(&present("00000000-0000-0000-0000-000000004324"))
        );
    }
    assert_eq!(
        centi.get("capacity"),
        Some(&present(json!({
            "kind": "centiCargoUnit", "sourceType": present("SCentiCargoUnit"),
            "centiSCU": present(125)
        })))
    );
    assert_eq!(
        micro.get("capacity"),
        Some(&present(json!({
            "kind": "microCargoUnit", "sourceType": present("SMicroCargoUnit"),
            "microSCU": present(0)
        })))
    );
    assert_eq!(
        standard.get("capacity"),
        Some(&present(json!({
            "kind": "standardCargoUnit", "sourceType": present("SStandardCargoUnit"),
            "standardCargoUnits": present(json!({"type": "f32", "finite": 2.25}))
        })))
    );
    for (row, kind, source) in [
        (unknown, "unknownUnit", "FixtureCargoUnit"),
        (base, "base", "SBaseCargoUnit"),
    ] {
        assert_eq!(
            row.get("capacity"),
            Some(&present(json!({
                "kind": kind, "sourceType": present(source)
            })))
        );
    }
    assert_eq!(null.pointer("/capacity/state"), Some(&json!("null")));
    assert_eq!(null.get("inclusiveResources"), Some(&present(json!([]))));
    assert_links(centi);
    Ok(())
}

fn assert_links(row: &Value) {
    for (field, target) in [("inclusiveResources", 0), ("inclusiveGroups", 1)] {
        let path = format!("/{field}/value/0/value/targetRecordIndex");
        assert_eq!(row.pointer(&path), Some(&present(target)), "{field}");
    }
    assert_eq!(
        row.pointer("/inclusiveResources/value/1/state"),
        Some(&json!("null"))
    );
    assert_eq!(
        row.pointer("/inclusiveResources/value/2/value/status"),
        Some(&json!("dangling"))
    );
}

fn present(value: impl Into<Value>) -> Value {
    Value::Object(Map::from_iter([
        ("state".to_owned(), "present".into()),
        ("containsEncryptedSource".to_owned(), true.into()),
        ("value".to_owned(), value.into()),
    ]))
}

#[test]
fn absent_capacity_stays_absent() -> TestResult {
    let table = projected(Layout::Absent)?;
    assert_eq!(
        table.pointer("/rows/0/capacity/state"),
        Some(&json!("absent"))
    );
    assert_eq!(table.pointer("/rows/0/capacity/value"), Some(&Value::Null));
    Ok(())
}

#[test]
fn unreadable_capacity_rejects_the_projection() -> TestResult {
    with_targets(Layout::Invalid, |parsed, scratch, resources, groups| {
        let result = super::collect(parsed, scratch, None, resources, groups);
        assert!(
            matches!(result, Err(ReducedError::IncompleteScope(PATH))),
            "a mistyped capacity cannot be exported as absent"
        );
        Ok(())
    })
}

#[test]
fn present_resources_and_groups_require_selected_definitions() -> TestResult {
    with_targets(Layout::Full, |parsed, scratch, resources, groups| {
        let empty = RecordTargets::default();
        for (resource_targets, group_targets, missing) in
            [(&empty, groups, 0), (resources, &empty, 1)]
        {
            let result = super::collect(parsed, scratch, None, resource_targets, group_targets);
            assert!(
                matches!(result, Err(ReducedError::UnresolvedRecordLink { path: PATH, index }) if index == missing),
                "missing physical definition {missing}"
            );
        }
        Ok(())
    })
}

fn projected(layout: Layout) -> TestResult<Value> {
    with_targets(layout, |parsed, scratch, resources, groups| {
        let table = super::collect(parsed, scratch, None, resources, groups)?;
        Ok(serde_json::to_value(table)?)
    })
}

fn with_targets<T>(
    layout: Layout,
    inspect: impl FnOnce(
        &ParsedCatalogQueries<'_>,
        &Path,
        &RecordTargets,
        &RecordTargets,
    ) -> TestResult<T>,
) -> TestResult<T> {
    let (scratch, archive) = resource_type_tests::open_fixture(&fixture::database(layout))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let resources =
        parsed.with_resource_types(CatalogRecordSelection::All, None, |snapshot| {
            let mut targets = RecordTargets::default();
            for row in snapshot.rows() {
                targets.insert(PATH, row.source())?;
            }
            Ok::<_, ReducedError>(targets)
        })??;
    let groups = parsed.with_resource_groups(CatalogRecordSelection::All, None, |snapshot| {
        let mut targets = RecordTargets::default();
        for row in snapshot.definitions() {
            targets.insert(PATH, row.header())?;
        }
        Ok::<_, ReducedError>(targets)
    })??;
    inspect(&parsed, scratch.path(), &resources, &groups)
}
