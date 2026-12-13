// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_assembly::Entities;
use p4kx_extraction::{FieldOrigin, SourceInventory, SourceLocation, SourceUseRole};
use p4kx_testkit::{DataForgeBuilder, TestEntity, TestEntry, entity_schema};

use super::ShipPool;
use crate::build::original_input::ship_pool_test_input;
use crate::build::original_input::test_support::TestResult;
use crate::catalog_v3::authored_fields::ship_source_read;
use crate::export_diagnostic::ExportSourceRole;
use crate::paint_port::VehiclePorts;
use crate::record_observation::RecordObservation;
use crate::{CatalogError, Kind};

const BASE_PATH: &str = "Scripts/Entities/Vehicles/Implementations/Xml/paint_source.xml";
const PATCH_PATH: &str =
    "Scripts/Entities/Vehicles/Implementations/Xml/Modifications/paint_source.xml";

const BASE: &[u8] = br#"<Vehicle><Parts>
    <Part name="duplicate" class="ItemPort"><ItemPort minSize="1" requiredTags="stock">
        <Types><Type type="Paints"/></Types>
    </ItemPort></Part>
    <Part name="gun" class="ItemPort"><ItemPort><Types><Type type="WeaponGun"/></Types></ItemPort></Part>
    <Part name="duplicate" class="ItemPort"><ItemPort id="secondary" minSize="2" requiredTags="old">
        <Types><Type type="Cargo"/><Type id="typed" type="WeaponGun"/><Type type="Suffix"/></Types>
    </ItemPort></Part>
</Parts><Modifications>
    <Modification name="Patch" patchFile="Modifications/paint_source.xml"/>
    <Modification name="Missing" patchFile="Modifications/absent.xml"/>
</Modifications></Vehicle>"#;

const PATCH: &[u8] = br#"<Modifications>
    <Attributes id="secondary" requiredTags="stock"><Types>
        <Type type="Cargo"/><Type id="typed" type="Paints"/><Type type="Suffix"/>
    </Types></Attributes>
</Modifications>"#;

#[test]
fn ship_capture_retains_effective_xml_ports_without_full_port_attributes() -> TestResult {
    let entries = vec![
        TestEntry::stored(format!("Data/{BASE_PATH}"), BASE),
        TestEntry::stored(format!("Data/{PATCH_PATH}"), PATCH).encrypted(),
    ];
    ship_pool_test_input::with_input(&database(), entries, |_, files, forge, input| {
        let pool =
            ShipPool::new(Arc::new(Entities::new(forge)), files).with_vehicle_paint_ports(true);
        let mut captured = Vec::new();
        for record in forge.records() {
            let tree = record.tree()?;
            let admission = RecordObservation::capture(input, &record)?;
            let operands = ship_source_read::aggregate_for_test(&tree, input, &admission)?;
            let ledger = crate::export_field_walk::inspect(
                &tree,
                &record,
                Some(Kind::Ships),
                ExportSourceRole::Selected,
                None,
            )?;
            let read = pool.read_catalog(&operands, &record, &tree, &ledger, input, None)?;
            let read = read.read.map_err(|failure| failure.reason().to_owned())?;
            captured.push(read.paint_ports);
        }
        let [patched, without_patch] = captured.as_slice() else {
            return Err("two physically selected vehicle callers".into());
        };
        let inventory = input
            .origins()
            .uses
            .finish_with(|| Ok::<_, CatalogError>(()))?;
        check_ports(&inventory, patched, without_patch)
    })
}

fn check_ports(
    inventory: &SourceInventory,
    patched: &VehiclePorts,
    without_patch: &VehiclePorts,
) -> TestResult {
    let [first, second] = patched.receipts.as_slice() else {
        return Err("two eligible ports in the applied vehicle".into());
    };
    assert_eq!(
        (first.ordinal, second.ordinal),
        (0, 2),
        "raw positions skip the gun"
    );
    let [first_value, second_value] = patched.ports.as_slice() else {
        return Err("two legacy Paint port values".into());
    };
    assert_eq!(
        first_value, second_value,
        "patched XML supplies an equal effective port"
    );
    assert!(
        first.origin.source_set_complete(),
        "first selected XML port is readable"
    );
    assert!(
        second.origin.source_set_complete(),
        "patched port preserves original sites"
    );
    assert_eq!(
        second.origin.contains_encrypted_source(),
        Some(true),
        "the successful patch is encrypted"
    );
    let [retained] = without_patch.receipts.as_slice() else {
        return Err("only the unmodified Paint port when the patch is absent".into());
    };
    assert_eq!(
        retained.ordinal, 0,
        "missing patch does not change the base ordinal"
    );
    assert!(
        retained.origin.source_set_complete(),
        "explicit optional patch absence was verified"
    );
    check_coordinates(inventory, &first.origin, &second.origin, &retained.origin);
    Ok(())
}

fn check_coordinates(
    inventory: &SourceInventory,
    first: &FieldOrigin,
    second: &FieldOrigin,
    without_patch: &FieldOrigin,
) {
    let conversion = |origin: &FieldOrigin, field: &str| {
        inventory.iter_uses().find(|used| {
            origin.source_uses_refs().contains(used.id())
                && used.role() == SourceUseRole::Conversion
                && matches!(used.location(), SourceLocation::Subresource { namespace, field: name, .. }
                    if namespace == "textXmlAttribute" && name == field)
        }).map(|used| used.id().clone())
    };
    let effective = conversion(second, "requiredTags");
    assert!(
        effective.is_some(),
        "selected patch retains its effective required tag assignment"
    );
    assert_ne!(
        conversion(first, "requiredTags"),
        effective,
        "equal values come from separate XML attributes"
    );
    for origin in [first, second, without_patch] {
        assert!(
            conversion(origin, "minSize").is_none(),
            "slot size is outside the Paint proof"
        );
    }
    assert!(
        inventory.iter_uses().any(|used| matches!(
            used.location(),
            SourceLocation::ArchiveDirectoryPaths { .. }
        ) && without_patch.source_uses_refs().contains(used.id())),
        "an actual directory survey proves the explicit patch absence"
    );
}

fn database() -> Vec<u8> {
    [
        ("PatchedPaintShip", "Patch", 0x7521),
        ("BasePaintShip", "Missing", 0x7522),
    ]
    .into_iter()
    .fold(
        entity_schema(DataForgeBuilder::new()),
        |builder, (name, modification, guid)| {
            builder.record(
                TestEntity::new(
                    guid,
                    name,
                    format!("libs/foundry/records/entities/spaceships/{name}.xml"),
                )
                .vehicle(BASE_PATH, modification)
                .record(),
            )
        },
    )
    .build()
}
