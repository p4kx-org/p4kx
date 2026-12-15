// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_assembly::Entities;
use p4kx_extraction::{SourceInventory, SourceLocation, SourceUseRole, Value};
use p4kx_testkit::{
    DataForgeBuilder, TestCapacity, TestEntity, TestEntry, TestLoadout, TestLoadoutEntry, TestPort,
    closed_container_record, entity_schema,
};

use super::{CatalogRead, ShipPool};
use crate::build::original_input::OriginalCatalogInput;
use crate::build::original_input::ship_pool_test_input;
use crate::build::original_input::test_support::TestResult;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValuePart};
use crate::export_diagnostic::ExportSourceRole;
use crate::loadout::ledger::{ShipAggregateValues, VehicleProjection};
use crate::record_observation::RecordObservation;
use crate::ship_base::ShipCargoSource;
use crate::{CatalogError, Kind};

const INVENTORY: u128 = 1;
const GRID: u128 = 2;
const CARRIER: u128 = 3;
const INERT: u128 = 4;
const MASKED: u32 = 4;
const CONTROL: u32 = 5;
const XML_HOST: u32 = 6;
const ANCESTOR: &str = "synthetic/cargo-ancestor.xml";
const DEFAULT_CARRIER: u128 = 8;
const SHIFTED_HOST: u32 = 8;
const EMPTY_HOST: u32 = 9;
const EXTRA: &str = "synthetic/cargo-sibling.xml";
const SUPPRESS: &str = "synthetic/cargo-suppress.xml";

fn check_cached_reader(pool: &ShipPool<'_>, expected: VehicleProjection) -> TestResult {
    use p4kx_assembly::LoadoutReadObserver;

    let (totals, replacements) = crate::export_evidence_lock::lock(&pool.observed)?
        .last()
        .map(|reader| {
            (
                reader.capture.observes_vehicle_totals(),
                reader.capture.observes_xml_port_replacements(),
            )
        })
        .ok_or("missing cached reader")?;
    assert_eq!(
        totals,
        expected == VehicleProjection::Full,
        "measurement scope"
    );
    assert!(replacements, "cargo must retain XML evidence");
    Ok(())
}

#[test]
fn cargo_projection_keeps_grid_evidence_across_full_and_compact_reads() -> TestResult {
    let xml = r#"<Loadout><Items><Item portName="bay" itemName="Carrier"/></Items></Loadout>"#;
    let host = TestEntry::stored(format!("Data/{ANCESTOR}"), xml.as_bytes()).encrypted();
    ship_pool_test_input::with_input(&database(), vec![host], |_, files, forge, input| {
        let pool = ShipPool::new(Arc::new(Entities::new(forge)), files);
        let record = forge.record(XML_HOST).ok_or("nested cargo host")?;
        let tree = record.tree()?;
        let operands = crate::catalog_v3::authored_fields::ship_source_read::aggregate_for_test(
            &tree,
            input,
            &RecordObservation::capture(input, &record)?,
        )?;
        for _ in 0..2 {
            let mut sources = crate::export_field_walk::inspect(
                &tree,
                &record,
                Some(Kind::Ships),
                ExportSourceRole::Selected,
                None,
            )?;
            let cargo = pool
                .read_index_cargo(&operands, &record, &tree, &mut sources, input, None)?
                .map_err(|_| "cargo-only resolution failed")?;
            check_cached_reader(&pool, VehicleProjection::Cargo)?;
            let full = read(&pool, input, XML_HOST)?.cargo;
            assert_eq!(
                cargo.scu().value(),
                full.scu().value(),
                "nested grid capacity"
            );
            assert_eq!(cargo.scu_complete(), full.scu_complete(), "grid coverage");
            assert_eq!(
                cargo.grids_with_issue().value(),
                full.grids_with_issue().value(),
                "invalid grids"
            );
            for origin in [cargo.scu().origin(), cargo.grids_with_issue().origin()] {
                assert_eq!(
                    origin.contains_encrypted_source(),
                    Some(true),
                    "inherited XML selector"
                );
            }
            check_cached_reader(&pool, VehicleProjection::Full)?;
        }
        Ok(())
    })
}

#[test]
fn inherited_xml_sibling_shifts_only_later_grid_positions() -> TestResult {
    let extra = r#"<Loadout><Items><Item portName="shift" itemName="Inert"/></Items></Loadout>"#;
    let host = || TestEntry::stored(format!("Data/{EXTRA}"), extra.as_bytes());
    for (files, ordinal, known, later) in [
        (vec![host().encrypted()], 2, Some(false), Some(true)),
        (vec![host()], 2, Some(false), None),
        (Vec::new(), 1, None, None),
    ] {
        ship_pool_test_input::with_input(&database(), files, |_, files, forge, input| {
            let pool = ShipPool::new(Arc::new(Entities::new(forge)), files);
            let cargo = read(&pool, input, SHIFTED_HOST)?.cargo;
            let [first, shifted] = cargo.mounts() else {
                return Err("one direct grid and one shifted default".into());
            };
            for (mount, ordinal, marker) in [(first, 0, known), (shifted, ordinal, later)] {
                let position = mount.position().value().ok_or("nested position")?;
                assert_eq!(position.port_ordinals(), &[0, ordinal]);
                let encryption = mount.position().origin().contains_encrypted_source();
                assert_eq!(encryption, marker);
                assert_eq!(
                    mount.capacity_scu().origin().contains_encrypted_source(),
                    Some(false)
                );
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn empty_xml_winner_retains_the_include_chain_but_no_unrelated_entry() -> TestResult {
    let xml = |path, text: &str, encrypted| {
        let entry = TestEntry::stored(format!("Data/{path}"), text.as_bytes());
        if encrypted { entry.encrypted() } else { entry }
    };
    let root = r#"<Loadout><Loadouts><File loadout="empty.xml"/><File loadout="unused.xml"/></Loadouts></Loadout>"#;
    let winner = r#"<Loadout><Items><Item portName="bay"/></Items></Loadout>"#;
    let unused = r#"<Loadout><Items><Item portName="other"/></Items></Loadout>"#;
    for (caller, selected) in [(true, false), (false, true), (false, false)] {
        let entries = vec![
            xml(SUPPRESS, root, caller),
            xml("empty.xml", winner, selected),
            xml("unused.xml", unused, true),
        ];
        ship_pool_test_input::with_input(&database(), entries, |_, files, forge, input| {
            let pool = ShipPool::new(Arc::new(Entities::new(forge)), files);
            let cargo = read(&pool, input, EMPTY_HOST)?.cargo;
            assert_eq!(cargo.scu().value(), Some(&0.0));
            assert_eq!(cargo.grids_with_issue().value(), Some(&0));
            assert!(
                cargo.mounts().is_empty(),
                "the empty XML entry suppressed the grid"
            );
            for origin in [cargo.scu().origin(), cargo.grids_with_issue().origin()] {
                assert_eq!(
                    origin.contains_encrypted_source(),
                    (caller || selected).then_some(true)
                );
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn encrypted_ancestor_contributes_to_the_nested_position_but_not_its_inventory() -> TestResult {
    let xml = r#"<Loadout><Items><Item portName="bay" itemName="Carrier"/></Items></Loadout>"#;
    let host = TestEntry::stored(format!("Data/{ANCESTOR}"), xml.as_bytes()).encrypted();
    ship_pool_test_input::with_input(&database(), vec![host], |_, files, forge, input| {
        let pool = ShipPool::new(Arc::new(Entities::new(forge)), files);
        let cargo = read(&pool, input, XML_HOST)?.cargo;
        let [mount] = cargo.mounts() else {
            return Err("one nested grid".into());
        };
        let position = mount.position().value().ok_or("nested position")?;
        assert_eq!(position.port_ordinals(), &[0, 0]);
        for origin in [
            mount.position().origin(),
            cargo.scu().origin(),
            cargo.grids_with_issue().origin(),
        ] {
            assert_eq!(origin.contains_encrypted_source(), Some(true));
        }
        for origin in [
            mount.attachment().target_record_index().origin(),
            mount.capacity_scu().origin(),
        ] {
            assert_eq!(origin.contains_encrypted_source(), Some(false));
        }
        Ok(())
    })
}

#[test]
fn only_actual_record_port_comparisons_contribute_to_the_current_cargo_aggregate() -> TestResult {
    ship_pool_test_input::with_input(&database(), Vec::new(), |_, files, forge, input| {
        let pool = ShipPool::new(Arc::new(Entities::new(forge)), files);
        let masked = read(&pool, input, MASKED)?;
        let control = read(&pool, input, CONTROL)?;
        assert_eq!(
            masked.cargo.scu().value(),
            Some(&0.0),
            "both original grid choices were masked"
        );
        assert!(
            masked.cargo.mounts().is_empty(),
            "a discarded grid contributes no mount"
        );
        assert_eq!(
            control.cargo.scu().value(),
            Some(&2.5),
            "the next physical Ship resolves both independent grid choices"
        );
        assert_eq!(
            control.cargo.mounts().len(),
            2,
            "cached specs do not retain prior resolution effects"
        );
        for origin in [
            control.cargo.scu().origin(),
            control.cargo.grids_with_issue().origin(),
        ] {
            assert_eq!(origin.contains_encrypted_source(), Some(false));
            assert!(
                origin.source_set_complete(),
                "record choices have complete evidence"
            );
        }
        let inventory = input
            .origins()
            .uses
            .freeze_with(|| Ok::<_, CatalogError>(()))?;
        verify_comparisons(input, &inventory, &masked.cargo, &control.cargo)?;
        for origin in [
            masked.cargo.scu().origin(),
            masked.cargo.grids_with_issue().origin(),
        ] {
            assert!(
                origin.source_set_complete(),
                "the empty Record override has both target fields"
            );
            assert_eq!(origin.contains_encrypted_source(), Some(false));
        }
        Ok(())
    })
}

#[test]
fn catalog_cargo_projection_omits_the_owned_base_loadout() -> TestResult {
    ship_pool_test_input::with_input(&database(), Vec::new(), |_, files, forge, input| {
        let pool = ShipPool::new(Arc::new(Entities::new(forge)), files);
        let record = forge.record(CONTROL).ok_or("an actual Ship Record")?;
        let standalone = pool
            .read(&record, &record.tree()?)
            .map_err(|failure| failure.reason)?;
        let catalog = read_catalog_index(&pool, input, CONTROL)?
            .read
            .map_err(|failure| failure.reason().to_owned())?;
        assert!(
            !standalone.base.loadout.is_empty(),
            "the standalone ShipBase retains resolved placements"
        );
        assert!(
            catalog.base.loadout.is_empty(),
            "the catalog read skips materializing standalone placement rows"
        );
        assert_eq!(
            catalog.base.cargo, standalone.base.cargo,
            "the standalone placement rows are independent of the cargo projection"
        );
        Ok(())
    })
}

fn read<'input>(
    pool: &ShipPool<'input>,
    input: &'input OriginalCatalogInput<'input, 'input>,
    index: u32,
) -> TestResult<ShipAggregateValues> {
    Ok(read_catalog_index(pool, input, index)?
        .aggregates
        .ok_or("a resolved Ship aggregate")?)
}

pub(super) fn read_catalog_index<'input>(
    pool: &ShipPool<'input>,
    input: &'input OriginalCatalogInput<'input, 'input>,
    index: u32,
) -> TestResult<CatalogRead<'input>> {
    let record = input
        .forge()
        .record(index)
        .ok_or("one actual synthetic Ship Record")?;
    let tree = record.tree()?;
    let source = crate::export_field_walk::inspect(
        &tree,
        &record,
        Some(Kind::Ships),
        ExportSourceRole::Selected,
        None,
    )?;
    let operands = crate::catalog_v3::authored_fields::ship_source_read::aggregate_for_test(
        &tree,
        input,
        &RecordObservation::capture(input, &record)?,
    )?;
    Ok(pool.read_catalog(&operands, &record, &tree, &source, input, None)?)
}

fn verify_comparisons(
    input: &OriginalCatalogInput<'_, '_>,
    inventory: &SourceInventory,
    masked: &ShipCargoSource,
    control: &ShipCargoSource,
) -> TestResult {
    for (record, literal) in [
        (MASKED, "Suppressed"),
        (MASKED, "SUPPRESSED"),
        (2, "pad"),
        (MASKED, "PAD"),
    ] {
        let location = original_name(input, record, literal)?;
        let selected = inventory
            .iter_uses()
            .find(|used| used.role() == SourceUseRole::Selector && used.location() == &location)
            .ok_or("the exact physical name comparison selector")?;
        assert!(
            masked
                .scu()
                .origin()
                .source_uses_refs()
                .contains(selected.id())
                && masked
                    .grids_with_issue()
                    .origin()
                    .source_uses_refs()
                    .contains(selected.id()),
            "both sourced cargo aggregates retain {literal} at its exact selector occurrence"
        );
        assert!(
            !control
                .scu()
                .origin()
                .source_uses_refs()
                .contains(selected.id()),
            "the next caller does not reuse the earlier cargo comparison"
        );
    }
    let untouched = original_name(input, MASKED, "bay")?;
    assert!(
        !inventory.iter_uses().any(|used| {
            used.location() == &untouched
                && masked.scu().origin().source_uses_refs().contains(used.id())
        }),
        "an unmatched original port does not enter the comparison source set"
    );
    Ok(())
}

fn original_name(
    input: &OriginalCatalogInput<'_, '_>,
    index: u32,
    literal: &str,
) -> Result<SourceLocation, Box<dyn std::error::Error>> {
    let record = input
        .forge()
        .record(index)
        .ok_or("actual original operand Record")?;
    let tree = record.tree()?;
    let scope = input.record_scope(&record, &tree)?;
    let fields = OriginalFlowFields::read(&scope, None)?;
    let mut matching = fields.facts().iter().filter(|fact| {
        matches!(fact.field().name(), "Name" | "itemPortName")
            && matches!(fact.value(), Value::String(value) if *value == literal)
    });
    let value = matching.next().ok_or("one original comparison operand")?;
    if matching.next().is_some() {
        return Err("the fixture provides a unique raw comparison name in the Record".into());
    }
    Ok(value.location(OriginalValuePart::Value))
}

fn entity(guid: u128, class: &str) -> TestEntity {
    TestEntity::new(
        guid,
        class,
        format!("libs/foundry/records/entities/spaceships/{class}.xml"),
    )
}

fn database() -> Vec<u8> {
    let carrier = || TestLoadoutEntry::reference("bay", CARRIER);
    let host =
        |guid, class| entity(guid, class).port(TestPort::new("Suppressed").default_item(GRID));
    let records = entity_schema(DataForgeBuilder::new().version(8))
        .record(closed_container_record(
            INVENTORY,
            "cargo",
            TestCapacity::Centi(125),
        ))
        .record(
            entity(GRID, "Grid")
                .attach_type("CargoGrid")
                .container(INVENTORY)
                .record(),
        )
        .record(
            entity(CARRIER, "Carrier")
                .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
                    "pad", GRID,
                )]))
                .record(),
        )
        .record(entity(INERT, "Inert").attach_type("WeaponGun").record())
        .record(
            host(5, "Masked")
                .loadout(TestLoadout::Manual(vec![
                    TestLoadoutEntry::empty("SUPPRESSED"),
                    carrier().loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
                        "PAD", INERT,
                    )])),
                ]))
                .record(),
        )
        .record(
            host(6, "Control")
                .loadout(TestLoadout::Manual(vec![carrier()]))
                .record(),
        )
        .record(
            entity(7, "NestedHost")
                .loadout(TestLoadout::Xml(ANCESTOR.to_owned()))
                .record(),
        );
    xml_hosts(records).build()
}

fn xml_hosts(records: DataForgeBuilder) -> DataForgeBuilder {
    records
        .record(
            entity(DEFAULT_CARRIER, "DefaultCarrier")
                .port(TestPort::new("freight").default_item(GRID))
                .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
                    "prior", GRID,
                )]))
                .record(),
        )
        .record(
            entity(9, "ShiftedHost")
                .loadout(TestLoadout::Manual(vec![
                    TestLoadoutEntry::reference("bay", DEFAULT_CARRIER)
                        .loadout(TestLoadout::Xml(EXTRA.to_owned())),
                ]))
                .record(),
        )
        .record(
            entity(10, "EmptyHost")
                .port(TestPort::new("bay").default_item(GRID))
                .loadout(TestLoadout::Xml(SUPPRESS.to_owned()))
                .record(),
        )
}
