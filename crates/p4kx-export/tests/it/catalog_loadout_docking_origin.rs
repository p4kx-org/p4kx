// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::build_catalog;
use p4kx_extraction::{Archive, DataForge, DataForgeEntry, Step};
use serde_json::{Value, json};

use super::{TestResult, loadout, loadouts_fixture, loadouts_support, origin, port};
use crate::loadouts_fixture::{ALPHA, GUN, SNUB};

#[test]
fn docking_keeps_raw_values_and_uses_the_selected_original_classification() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        loadouts_fixture::write_archive(dir.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let options = loadouts_support::options(None);
    let full: Value =
        serde_json::from_slice(build_catalog(&archive, options.with_full_provenance())?.json())?;
    let marker: Value = serde_json::from_slice(build_catalog(&archive, &options)?.json())?;
    let full_ports = &loadout(&full, ALPHA)?["ports"];
    let marker_ports = &loadout(&marker["catalog"], ALPHA)?["ports"];
    for (name, docked, classifier) in [
        ("hangar", true, Some(SNUB)),
        ("hardpoint_gun", false, Some(GUN)),
        ("hardpoint_empty", false, None),
        ("hardpoint_ref", false, None),
        ("lost", false, None),
    ] {
        let full_port = port(full_ports, name)?;
        let marker_port = port(marker_ports, name)?;
        assert_eq!(full_port["dockedVehicle"], docked, "{name} Full value");
        assert_eq!(
            marker_port["dockedVehicle"], docked,
            "{name} MarkersOnly value"
        );
        let proof = &full_port["fieldOrigins"]["/dockedVehicle"];
        assert_eq!(
            marker_port["fieldOrigins"]["/dockedVehicle"],
            json!({"containsEncryptedSource": proof["containsEncryptedSource"]}),
            "{name} retains only the same marker in MarkersOnly"
        );
        if let Some(owner) = classifier {
            let location = attach_type_location(&forge, owner)?;
            assert!(
                origin::uses(&full, proof)?
                    .iter()
                    .any(|used| { used["role"] == "selector" && used["location"] == location }),
                "{name} uses the attached physical Record's AttachDef.Type"
            );
            assert_eq!(
                proof["containsEncryptedSource"], true,
                "{name} classifier is encrypted"
            );
        } else {
            assert_eq!(
                proof["sourceSetComplete"], false,
                "{name} false does not imply a classified item"
            );
        }
    }
    Ok(())
}

fn attach_type_location(
    forge: &DataForge<'_>,
    owner: u128,
) -> Result<Value, Box<dyn std::error::Error>> {
    let guid = loadouts_support::guid(owner);
    let record = forge
        .records()
        .find(|record| record.guid().to_string() == guid)
        .ok_or("physical classifier Record")?;
    let tree = record.tree()?;
    let mut ordinal = None;
    tree.root().visit_owned_values(|visit| {
        if matches!(
            visit.steps(),
            [
                Step::Field("Components"),
                Step::Element(_),
                Step::Field("AttachDef"),
                Step::Field("Type")
            ]
        ) {
            ordinal = Some(visit.ordinal().to_string());
        }
    });
    Ok(json!({
        "type": "subresource",
        "namespace": "dataforgeValue",
        "indices": [record.index().to_string(), ordinal.ok_or("original AttachDef.Type")?],
        "field": "$value",
    }))
}
