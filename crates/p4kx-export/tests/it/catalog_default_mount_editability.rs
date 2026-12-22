// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_export::{CatalogPublicationMode, Filter, build_catalog};
use p4kx_extraction::{Archive, ProvenanceMode, SourceValueState};
use serde_json::{Value, json};

use crate::health_origin_assertions as check;
use crate::health_origin_fixture::TestResult;
use crate::loadouts_fixture::{ALPHA, EMPTY_LOADOUT, GUN, TURRET, write_archive};
use crate::loadouts_support::{guid, loadout, options, port};
use crate::sdk_fixture_catalogs::assert_marker_inventory;

fn item(catalog: &Value, id: u128) -> TestResult<&Value> {
    let guid = guid(id);
    check::rows(catalog, "/items")?
        .iter()
        .find(|row| row.pointer("/guid/value").and_then(Value::as_str) == Some(guid.as_str()))
        .ok_or_else(|| format!("missing catalog item {guid}").into())
}

#[test]
fn same_vehicle_port_flags_reach_canonical_items_in_both_provenance_modes() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive =
        Archive::open_with_key(write_archive(dir.path())?, Some(p4kx_testkit::test_key()))?;
    for mode in [ProvenanceMode::MarkersOnly, ProvenanceMode::Full] {
        let built = build_catalog(&archive, options(None).with_provenance_mode(mode))?;
        let document: Value = serde_json::from_slice(built.json())?;
        let catalog = document.get("catalog").unwrap_or(&document);
        let alpha = loadout(catalog, ALPHA)?;
        let root = check::at(alpha, "/sourceRecordIndex/value")?;
        for (id, name, ordinal, spelling, namespace, field) in [
            (
                TURRET,
                "hardpoint_turret",
                0,
                "uneditable",
                "dataforgeValue",
                "$value",
            ),
            (
                GUN,
                "hardpoint_gun",
                1,
                "$uneditable invisible",
                "textXmlAttribute",
                "flags",
            ),
        ] {
            let item = item(catalog, id)?;
            let cell = check::at(item, "/defaultMountEditability")?;
            assert_eq!(check::at(cell, "/state")?, "present");
            assert_eq!(check::at(cell, "/containsEncryptedSource")?, true);
            let owner = check::rows(cell, "/value/byVehicle")?
                .iter()
                .find(|owner| owner.get("vehicleRecordIndex") == Some(root))
                .ok_or("expected physical vehicle")?;
            assert_eq!(check::at(owner, "/vehicleGuid")?, &json!(guid(ALPHA)));
            assert_eq!(check::at(owner, "/uneditable")?, 1);
            let occurrence = check::rows(cell, "/value/mounts")?
                .iter()
                .find(|mount| {
                    mount.pointer("/position/loadoutRecordIndex") == Some(root)
                        && mount.pointer("/position/portOrdinals") == Some(&json!([ordinal]))
                })
                .ok_or("expected physical port position")?;
            let flags = check::at(occurrence, "/flags")?;
            check_fixed_port(alpha, name, flags)?;
            assert_eq!(check::at(flags, "/containsEncryptedSource")?, true);
            let raw = check::at(occurrence, "/rawFlags")?;
            assert_eq!(check::at(raw, "/value")?, spelling);
            assert_eq!(check::at(raw, "/containsEncryptedSource")?, true);
            check_flag_origins(mode, catalog, cell, flags, raw, (namespace, field))?;
        }
        check_unmounted_item(catalog)?;
    }
    Ok(())
}

fn check_fixed_port(alpha: &Value, name: &str, flags: &Value) -> TestResult {
    let slot = port(check::at(alpha, "/ports")?, name)?;
    assert_eq!(
        flags,
        check::at(slot, "/flags")?,
        "effective flags on {name}"
    );
    let mut expected = flags.clone();
    *expected.get_mut("value").ok_or("flag list payload")? = json!({
        "editability": "uneditable", "swapOnly": false, "unknownWords": []
    });
    assert_eq!(check::at(slot, "/mountFlags")?, &expected, "{name}");
    Ok(())
}

fn check_unmounted_item(catalog: &Value) -> TestResult {
    let empty = check::at(item(catalog, EMPTY_LOADOUT)?, "/defaultMountEditability")?;
    assert_eq!(
        check::at(empty, "/state")?,
        "present",
        "a surveyed item has a definite result"
    );
    assert_eq!(
        check::at(empty, "/value/vehicleRecordCount")?,
        0,
        "an unmounted item has zero contributing vehicles"
    );
    assert_eq!(
        check::at(empty, "/value/mounts")?,
        &json!([]),
        "a surveyed unmounted item has an empty occurrence list"
    );
    Ok(())
}

fn check_flag_origins(
    mode: ProvenanceMode,
    catalog: &Value,
    cell: &Value,
    flags: &Value,
    raw: &Value,
    location: (&str, &str),
) -> TestResult {
    let (namespace, field) = location;
    if mode == ProvenanceMode::Full {
        let contributing = check::uses(catalog, cell)?;
        for (carrier, role) in [(flags, "conversion"), (raw, "payload")] {
            let sources = check::uses(catalog, carrier)?;
            assert!(
                sources.iter().any(|used| {
                    used.get("role").and_then(Value::as_str) == Some(role)
                        && used.pointer("/location/namespace").and_then(Value::as_str)
                            == Some(namespace)
                        && used.pointer("/location/field").and_then(Value::as_str) == Some(field)
                }),
                "expected {role} at {namespace}/{field} in the port flag sources: {sources:?}"
            );
            assert!(
                sources.iter().all(|used| contributing.contains(used)),
                "the aggregate must include every {role} flag input at {namespace}/{field}"
            );
        }
    } else {
        for (name, carrier) in [
            ("defaultMountEditability", cell),
            ("flags", flags),
            ("rawFlags", raw),
        ] {
            assert_eq!(
                carrier.get("sourceUsesRefs"),
                None,
                "{name} uses marker-only evidence"
            );
        }
    }
    Ok(())
}

#[test]
fn an_item_selection_without_a_vehicle_scope_keeps_editability_unknown() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive =
        Archive::open_with_key(write_archive(dir.path())?, Some(p4kx_testkit::test_key()))?;
    let filter = Filter::new("*/scitem/*");
    for mode in [
        CatalogPublicationMode::Normal,
        CatalogPublicationMode::DiagnosticPartial,
    ] {
        let mut selected = options(Some(&filter));
        selected.publication_mode = mode;
        let built = build_catalog(&archive, &selected)?;
        let document: Value = serde_json::from_slice(built.json())?;
        let catalog = document.get("catalog").unwrap_or(&document);
        let turret = item(catalog, TURRET)?;
        let mounted = check::at(turret, "/defaultMountEditability")?;
        assert_eq!(check::at(mounted, "/state")?, "unreadable");
        assert_eq!(check::at(mounted, "/value")?, &Value::Null);
    }
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let selection = CatalogRecordSelection::Guid(guid(TURRET).parse()?);
    session.with_items(selection, None, |snapshot| -> TestResult {
        let [row] = snapshot.rows() else {
            return Err("one selected turret".into());
        };
        let mounts = row.default_mount_editability();
        assert_marker_inventory(snapshot.source_inventory());
        assert_eq!(mounts.state(), SourceValueState::Unreadable);
        assert!(
            mounts.value().is_none(),
            "the item-only reader leaves unsurveyed mounts unknown"
        );
        Ok(())
    })??;
    Ok(())
}
