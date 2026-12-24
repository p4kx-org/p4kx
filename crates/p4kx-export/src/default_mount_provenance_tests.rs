// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use p4kx_assembly::{Entities, LoadoutResolver};

use p4kx_extraction::{Archive, EvidenceMode, ProvenanceMode, SourceUses, SourceValueState};
use p4kx_testkit::{
    DataForgeBuilder, TestEntity, TestEntry, TestLoadout, TestLoadoutEntry, TestPort, entity_schema,
};
use serde_json::{Value, json};

use super::{TestResult, archive_with, item, ship};
use crate::build::original_input::ship_pool_test_input;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::contract_loadout::EntityKind;
use crate::export_ledger::ExportLedger;
use crate::loadout::ledger::{Capture, MountFlagCapture};
use crate::loadout_port::PortReader;
use crate::{CatalogOptions, CatalogPublicationMode, build_catalog};

const VEHICLE: &str = "Scripts/Entities/Vehicles/Implementations/Xml/RawFlags.xml";
const DCB_FLAGS: &str = "  $EdItAbLe   swaponly  ";
const XML_FLAGS: &str = "$UnEdItAbLe   swapOnly";

fn overridden_mounts() -> [TestEntity; 4] {
    let source = item(11, "SelectedTarget");
    let other = item(12, "UnselectedTarget");
    let rack = item(13, "Rack")
        .port(TestPort::new("slot").flags(DCB_FLAGS))
        .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
            "slot", 12,
        )]));
    let vehicle = ship(20, "Owner")
        .vehicle(VEHICLE, "")
        .port(TestPort::new("rack"))
        .loadout(TestLoadout::Manual(vec![
            TestLoadoutEntry::reference("rack", 13).loadout(TestLoadout::Manual(vec![
                TestLoadoutEntry::reference("slot", 11),
            ])),
            TestLoadoutEntry::reference("without_definition", 11),
            TestLoadoutEntry::reference("xml_slot", 11),
        ]));
    [source, other, rack, vehicle]
}

fn override_archive(folder: &Path) -> TestResult<Archive> {
    let xml = format!(
        r#"<Vehicle><Parts><Part name="xml_slot" class="ItemPort"><ItemPort flags="{XML_FLAGS}"/></Part></Parts></Vehicle>"#
    );
    archive_with(
        folder,
        overridden_mounts(),
        [TestEntry::stored(format!("Data/{VEHICLE}"), xml.as_bytes())],
    )
}

#[test]
fn mount_values_keep_nested_overrides_and_original_xml_flags() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = override_archive(folder.path())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let result = parsed.values_only().visit_items_with_default_mounts(
        CatalogRecordSelection::RecordIndex(0),
        None,
        |_, item| -> TestResult {
            let value = item
                .default_mount_editability()
                .value()
                .ok_or("surveyed mounts")?;
            let Some([nested, absent, xml]) = value.mounts.as_deref() else {
                return Err("expected the override and both direct placements".into());
            };
            assert_eq!(nested.position.port_ordinals(), &[0, 0], "nested rack port");
            assert_eq!(
                nested.raw_flags.value().map(String::as_str),
                Some(DCB_FLAGS),
                "DCB text"
            );
            assert_eq!(
                absent.raw_flags.state(),
                SourceValueState::Absent,
                "undeclared port"
            );
            assert_eq!(
                xml.raw_flags.value().map(String::as_str),
                Some(XML_FLAGS),
                "XML-only port"
            );
            assert_eq!(value.counts.editable, 1, "editable rack override");
            assert_eq!(value.counts.uneditable, 1, "uneditable XML port");
            assert_eq!(value.counts.swap_only, 2, "independent normalized flags");
            for placement in [nested, absent, xml] {
                assert_eq!(
                    placement.raw_flags.origin().evidence_mode(),
                    EvidenceMode::ValuesOnly,
                    "unassessed original flags"
                );
            }
            Ok(())
        },
    )?;
    assert_eq!(result.items.row_count, 1, "only the overridden target");
    Ok(())
}

#[test]
fn original_override_and_absent_flags_match_in_both_provenance_modes() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = override_archive(folder.path())?;
    for mode in [ProvenanceMode::MarkersOnly, ProvenanceMode::Full] {
        let options = CatalogOptions {
            publication_mode: CatalogPublicationMode::DiagnosticPartial,
            ..CatalogOptions::new(UNIX_EPOCH)
        };
        let row: Value = serde_json::from_slice(
            build_catalog(&archive, options.with_provenance_mode(mode))?.json(),
        )?;
        let catalog = match mode {
            ProvenanceMode::MarkersOnly => at(&row, "/catalog")?,
            _ => &row,
        };
        let selected = check_counts(catalog)?;
        check_occurrences(catalog, selected, mode)?;
    }
    Ok(())
}

fn at<'value>(value: &'value Value, path: &str) -> TestResult<&'value Value> {
    value
        .pointer(path)
        .ok_or_else(|| format!("missing fixture field {path}").into())
}

fn check_counts(catalog: &Value) -> TestResult<&Value> {
    let items = at(catalog, "/items")?
        .as_array()
        .ok_or("physical Item rows")?;
    let counts = |record: u32| -> TestResult<&Value> {
        Ok(items
            .iter()
            .find(|item| item.pointer("/recordIndex/value") == Some(&json!(record)))
            .and_then(|item| item.get("defaultMountEditability"))
            .ok_or("mount evidence")?)
    };
    let selected = counts(0)?;
    assert_eq!(
        at(selected, "/value/editable")?,
        1,
        "the override attaches one editable target"
    );
    assert_eq!(
        at(selected, "/value/absentFlags")?,
        1,
        "the additional port has no effective definition"
    );
    assert_eq!(
        at(selected, "/value/swapOnly")?,
        2,
        "the original DCB and XML ports both carry the swap condition"
    );
    assert_eq!(
        at(selected, "/containsEncryptedSource")?,
        true,
        "the archive encrypts the original DCB"
    );
    assert_eq!(
        at(counts(1)?, "/value/vehicleRecordCount")?,
        0,
        "the overridden default did not mount"
    );
    Ok(selected)
}

fn check_occurrences(catalog: &Value, selected: &Value, mode: ProvenanceMode) -> TestResult {
    let ship = at(catalog, "/loadouts")?
        .as_array()
        .ok_or("Loadout rows")?
        .iter()
        .find(|loadout| loadout.pointer("/sourceRecordIndex/value") == Some(&json!(3)))
        .ok_or("ship Loadout")?;
    let occurrence = at(selected, "/value/mounts/0")?;
    let mounted = at(ship, "/ports/0/ports/0")?;
    assert_eq!(
        at(mounted, "/source")?,
        "override",
        "the ship's declaration selected the attached Item"
    );
    assert_eq!(
        at(occurrence, "/position/portOrdinals")?,
        &json!([0, 0]),
        "the mount is nested through the rack"
    );
    assert_eq!(
        at(occurrence, "/flags")?,
        at(mounted, "/flags")?,
        "the occurrence preserves the original port flags"
    );
    assert_eq!(
        at(selected, "/value/mounts/1/flags/state")?,
        "absent",
        "the missing declaration stays observable"
    );
    let mounts = at(selected, "/value/mounts")?;
    assert_eq!(
        at(mounts, "/0/rawFlags/value")?,
        DCB_FLAGS,
        "DCB text preserves whitespace, dollar prefix and ASCII case"
    );
    assert_eq!(
        at(mounts, "/1/rawFlags/state")?,
        "absent",
        "a missing flag value stays absent"
    );
    assert_eq!(
        at(mounts, "/2/rawFlags/value")?,
        XML_FLAGS,
        "the effective vehicle implementation supplies the original attribute"
    );
    assert_eq!(
        at(selected, "/value/uneditable")?,
        1,
        "the normalized vehicle flags still classify the mount"
    );
    if mode == ProvenanceMode::Full {
        check_contributors(selected, mounted, ship, occurrence, mounts)?;
    }
    Ok(())
}

fn check_contributors(
    selected: &Value,
    mounted: &Value,
    ship: &Value,
    occurrence: &Value,
    mounts: &Value,
) -> TestResult {
    let outer = at(selected, "/sourceUsesRefs")?
        .as_array()
        .ok_or("aggregate contributors")?;
    for field in [
        at(mounted, "/flags")?,
        at(mounted, "/itemGuid")?,
        at(ship, "/entityGuid")?,
        at(occurrence, "/rawFlags")?,
        at(mounts, "/2/rawFlags")?,
    ] {
        let refs = at(field, "/sourceUsesRefs")?
            .as_array()
            .ok_or("mount input contributors")?;
        let (first, rest) = refs
            .split_first()
            .ok_or("authored mount input has no physical evidence")?;
        assert!(
            outer.contains(first) && rest.iter().all(|source| outer.contains(source)),
            "the union covers every selected original"
        );
    }
    Ok(())
}

const RAW_FLEET_PORTS: usize = 32;

fn reusable_rack() -> Vec<u8> {
    let mut rack = item(11, "Rack");
    let mut entries = Vec::new();
    for index in 0..RAW_FLEET_PORTS {
        let name = format!("slot_{index}");
        rack = rack.port(TestPort::new(&name).flags(DCB_FLAGS));
        entries.push(TestLoadoutEntry::reference(name, 12));
    }
    let vehicle = ship(20, "Owner")
        .port(TestPort::new("rack"))
        .port(TestPort::new("vacant"))
        .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
            "rack", 11,
        )]));
    entity_schema(DataForgeBuilder::new())
        .record(rack.loadout(TestLoadout::Manual(entries)).record())
        .record(item(12, "Target").record())
        .record(vehicle.record())
        .build()
}

#[test]
fn shared_item_definitions_bind_raw_flags_only_under_a_vehicle_root() -> TestResult {
    ship_pool_test_input::with_input(&reusable_rack(), Vec::new(), |_, files, forge, input| {
        let capture = Arc::new(
            Capture::for_input(input, &ExportLedger::default(), None, crate::Kind::Loadouts)
                .with_mount_flags(MountFlagCapture::OriginalAndNormalized),
        );
        let mut resolver = LoadoutResolver::with_observed_entities(
            Arc::new(Entities::new(forge)),
            capture.clone(),
        )
        .with_files(files);
        let mut reader = PortReader::new();
        for (index, kind) in [
            (0, EntityKind::Item),
            (2, EntityKind::Ship),
            (0, EntityKind::Item),
        ] {
            let record = forge.record(index).ok_or("physical fixture root")?;
            capture.begin_loadout_vehicles()?;
            let node = resolver.resolve(&record)?;
            capture.root(&record, kind, Ok(&node));
            let ports = reader.root_ports(&node, &capture, kind)?;
            if kind == EntityKind::Item {
                assert_eq!(
                    ports.len(),
                    RAW_FLEET_PORTS,
                    "all independent Item placements are read"
                );
                assert!(
                    ports.iter().all(|port| port.raw_flags.is_none()),
                    "standalone roots never bind original flags"
                );
            } else {
                check_reused_ship_ports(&ports)?;
            }
        }
        Ok(())
    })
}

fn check_reused_ship_ports(ports: &[crate::contract_loadout::LoadoutPort]) -> TestResult {
    let rack = ports
        .iter()
        .find(|port| !port.ports().is_empty())
        .ok_or("mounted rack")?;
    assert_eq!(
        rack.ports().len(),
        RAW_FLEET_PORTS,
        "the vehicle reuses the whole rack"
    );
    assert!(
        rack.ports().iter().all(|port| port
            .raw_flags
            .as_deref()
            .and_then(p4kx_extraction::SourcedValue::value)
            .is_some_and(|text| text == DCB_FLAGS)),
        "all selected ports preserve the cached original text"
    );
    let empty = ports
        .iter()
        .find(|port| port.item_guid().is_none())
        .ok_or("empty port")?;
    assert!(
        empty.raw_flags.is_none(),
        "an empty ship port requires no occurrence proof"
    );
    Ok(())
}

#[test]
fn foreign_evidence_cannot_be_substituted_for_unknown_flag_sources() {
    let known = SourceUses::with_compact_use_refs();
    let foreign = SourceUses::with_compact_use_refs();
    let guid = super::CatalogGuid(super::Guid::from_stored([3; 16]));
    let mut mounted = super::ItemMounts::new(guid, super::super::Detail::Full);
    mounted.add_origin(&foreign.origin(&[], false));
    let mut index = super::DefaultMountIndex::default();
    index.items.insert(2, mounted);
    assert!(
        matches!(
            index.take_full(2, guid, &known, &known.origin(&[], true)),
            Err(crate::CatalogError::SourceEvidence(_))
        ),
        "an unrelated source capture cannot certify the field"
    );
}
