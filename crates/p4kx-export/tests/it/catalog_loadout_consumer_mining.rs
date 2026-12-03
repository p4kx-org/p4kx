// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::{LoadoutOwnerKind, LoadoutOwnerSelection};
use p4kx_export::catalog_queries::{
    CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::Guid;
use p4kx_testkit::{DataForgeBuilder, TestEntity, TestPort, entity_schema};
use serde_json::Value;

use super::marker;
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::sdk_fixture_languages::NO_LANGUAGES;

const LASER_INDEX: u32 = 1;
const MODULE_GUID: u128 = 3;

#[test]
fn all_loadout_owners_keep_standalone_mining_laser_stock() -> TestResult {
    let (_folder, archive) = common::open(&mining_database(), DcbOrigin::Encrypted)?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    assert_eq!(
        mining_loadout(&parsed, LoadoutOwnerSelection::Ships)?,
        (1, None),
        "the Ship-only visit resolves the Ship and omits the standalone laser"
    );
    let all = mining_loadout(
        &parsed,
        LoadoutOwnerSelection::Records(CatalogRecordSelection::All),
    )?;
    let selected = parsed.read_loadouts(CatalogRecordSelection::RecordIndex(LASER_INDEX), None)?;
    let [expected] = selected.rows.as_slice() else {
        return Err("one independently selected mining laser loadout".into());
    };
    assert_eq!(
        all,
        (2, Some(serde_json::to_value(expected)?)),
        "All preserves the unmounted laser's resolved stock loadout"
    );
    Ok(())
}

fn mining_loadout(
    parsed: &ParsedCatalogQueries<'_>,
    selection: LoadoutOwnerSelection<'_>,
) -> TestResult<(usize, Option<Value>)> {
    let module_guid: Guid = common::guid(MODULE_GUID).parse()?;
    let mut laser = None;
    let summary = parsed.visit_loadout_owners(selection, None, |owner| -> TestResult {
        let row = owner.row.as_ref().ok_or("resolved fixture owner")?;
        if owner.entity_kind == LoadoutOwnerKind::Ship {
            assert!(row.ports().is_empty(), "the Ship does not mount the laser");
        }
        if owner.record_index == LASER_INDEX {
            let [slot] = row.ports() else {
                return Err("the mining laser has one module slot".into());
            };
            let [kind] = slot.types() else {
                return Err("the module slot accepts one port type".into());
            };
            assert_eq!(
                owner.entity_kind,
                LoadoutOwnerKind::Item,
                "the laser is an Item owner"
            );
            assert_eq!(
                kind.item_type(),
                "MiningModifier",
                "the laser's module port type"
            );
            assert_eq!(
                slot.item_guid(),
                Some(module_guid),
                "the factory module is resolved"
            );
            assert_eq!(
                slot.source(),
                "port_default",
                "stock came from the port definition"
            );
            marker(slot.source_item_guid())?;
            laser = Some(serde_json::to_value(row)?);
        }
        Ok(())
    })?;
    assert!(
        summary.dependencies_complete,
        "the owner visit covers its loadout inputs"
    );
    Ok((summary.owner_count, laser))
}

fn mining_database() -> DataForgeBuilder {
    entity_schema(DataForgeBuilder::new().version(8))
        .record(
            TestEntity::new(
                1,
                "ACME_SlotControl",
                "libs/foundry/records/entities/spaceships/slot_control.xml",
            )
            .record(),
        )
        .record(
            TestEntity::new(
                2,
                "ACME_StandaloneLaser",
                "libs/foundry/records/entities/scitem/ships/standalone_laser.xml",
            )
            .attach_type("WeaponMining")
            .port(
                TestPort::new("module")
                    .item_type::<&str>("MiningModifier", [])
                    .default_item(MODULE_GUID),
            )
            .record(),
        )
        .record(
            TestEntity::new(
                MODULE_GUID,
                "ACME_StockModule",
                "libs/foundry/records/entities/scitem/ships/stock_module.xml",
            )
            .attach_type("MiningModifier")
            .record(),
        )
}
