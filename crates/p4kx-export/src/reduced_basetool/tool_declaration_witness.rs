// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Installed declaration checks for tool actions and their inherited fields.

use std::collections::BTreeSet;
use std::io::{self, Write};

use p4kx_assembly::{ENTITY_TYPE, Entities};
use p4kx_extraction::{Archive, ArchiveWatch, DataForge, DataForgeEntry, Guid, StructValue, Value};
use p4kx_testkit::{real_archive_path, watchdog};
use serde_json::Value as Json;

use super::TestResult;
use crate::catalog_queries::ParsedCatalogQueries;
use crate::catalog_queries::equipment::LoadoutOwnerSelection;

#[path = "../../tests/real_archive/tool_attachment_expectations.rs"]
mod expectations;

const TOOL_ACTIONS: [&str; 3] = [
    "SWeaponActionMiningParams",
    "SWeaponActionGatheringBeamParams",
    "SWeaponActionFireHealingBeamParams",
];

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_tool_declarations_and_inherited_fields() -> TestResult {
    watchdog::start();
    let archive = Archive::open(real_archive_path().map_err(|_| "configured Archive")?)
        .map_err(|_| "open installed Archive")?;
    let watch = ArchiveWatch::new(&archive);
    let build = archive.build().ok_or("Archive build")?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    writeln!(io::stdout().lock(), "Build {}", build.change_number())?;
    let mut seen = BTreeSet::new();
    for structure in forge.structs() {
        let name = structure.name()?;
        if !TOOL_ACTIONS.contains(&name) {
            continue;
        }
        assert!(seen.insert(name), "ambiguous declaration for {name}");
        assert!(structure.instance_count() > 0, "no instances of {name}");
        let mut current = Some(structure);
        let mut fields = BTreeSet::new();
        for _ in 0..forge.structs().len() {
            let Some(declaration) = current else { break };
            for property in declaration.properties() {
                fields.insert(property.name()?);
            }
            current = declaration.parent();
        }
        assert!(current.is_none(), "cyclic ancestry for {name}");
        writeln!(
            io::stdout().lock(),
            "{name} instances={} fields={fields:?}",
            structure.instance_count()
        )?;
        let expected: &[&str] = match name {
            "SWeaponActionMiningParams" => &["scanningAlwaysActive"],
            "SWeaponActionGatheringBeamParams" => &["collectionRate", "energyDraw"],
            "SWeaponActionFireHealingBeamParams" => {
                &["healingMode", "hitType", "mSCUPerSec", "batteryDrainPerSec"]
            }
            _ => return Err("unclassified tool action".into()),
        };
        for &field in expected {
            assert!(fields.contains(field), "missing {name}.{field}");
        }
        if name == "SWeaponActionFireHealingBeamParams" {
            for field in fields {
                let key = field.to_ascii_lowercase();
                let health = key.contains("heal") || key.contains("restor");
                let rate = key.contains("persec") || key.ends_with("rate");
                assert!(!(health && rate), "review potential healing rate {field}");
            }
        } else {
            assert!(!fields.contains("hitType"), "review {name}.hitType");
        }
    }
    assert_eq!(seen, BTreeSet::from(TOOL_ACTIONS));
    watch
        .check()
        .map_err(|_| "Archive changed during inspection")?;
    Ok(())
}

pub(super) fn check_default_attachments(row: &Json, selection: &Json) -> TestResult<(usize, bool)> {
    assert!(
        selection.get("ammoRecordIndex").is_none(),
        "unbound declaration"
    );
    let defaults = selection
        .get("defaultAttachments")
        .and_then(Json::as_array)
        .ok_or("default attachments")?;
    let complete = selection
        .get("defaultAttachmentsComplete")
        .and_then(Json::as_bool)
        .ok_or("default coverage")?;
    let unplaced = selection
        .get("unplacedAttachments")
        .and_then(Json::as_array)
        .ok_or("unplaced defaults")?;
    assert_eq!(complete, unplaced.is_empty(), "default coverage mismatch");
    for entry in unplaced {
        assert!(
            entry
                .get("reasons")
                .and_then(Json::as_array)
                .is_some_and(|reasons| !reasons.is_empty()),
            "unplaced entry without reasons"
        );
    }
    for attachment in defaults {
        assert_eq!(
            attachment.pointer("/port/ownerRecordIndex"),
            row.pointer("/ownerRecordIndex/value")
        );
        for field in [
            "/declaredContainer/type",
            "/magazineRecordIndex/value",
            "/ammoRecordIndex/value",
            "/attachmentGuid/value",
        ] {
            assert!(
                attachment.pointer(field).is_some_and(|id| !id.is_null()),
                "missing {field}"
            );
        }
    }
    Ok((defaults.len(), complete))
}

pub(super) fn check_live_default_reference(
    parsed: &ParsedCatalogQueries<'_>,
    routes: &[Json],
) -> TestResult {
    let (index, guid) = check_tool_defaults(routes)?;
    let summary = parsed.visit_loadout_owners(
        LoadoutOwnerSelection::RecordIndices(&[index]),
        None,
        |owner| -> TestResult {
            assert_eq!(owner.record_index, index);
            let loadout = owner.row.as_ref().ok_or("canonical loadout")?;
            let mut missing = loadout
                .ports()
                .iter()
                .filter(|port| port.unresolved().is_some());
            let port = missing.next().ok_or("one unresolved default")?;
            assert!(missing.next().is_none(), "another unresolved default");
            assert_eq!(port.unresolved(), Some("unknown_class"));
            assert!(port.item_guid().is_none(), "unexpected alternate GUID");
            let name = port.name().value().ok_or("unresolved port name")?;
            let class = port.item_class_name().ok_or("authored class name")?;
            parsed.project_fallible(None, |_, _, forge| {
                let record = forge.record(index).ok_or("unfiltered physical owner")?;
                assert_eq!(record.type_name()?, ENTITY_TYPE);
                assert!(
                    record.guid() == guid && guid == owner.entity_guid,
                    "owner GUID mismatch"
                );
                verify_default_entry(record.tree()?.root(), name, class)?;
                verify_missing_entity(forge, class)
            })
        },
    )?;
    assert_eq!(summary.owner_count, 1);
    assert_eq!(summary.row_count, 1);
    assert!(summary.missing_record_indices.is_empty(), "missing owner");
    Ok(())
}

fn check_tool_defaults(routes: &[Json]) -> TestResult<(u32, Guid)> {
    let mut defaults = 0_usize;
    let mut incomplete = None;
    let mut salvage = None;
    for row in routes {
        let selection = row.pointer("/selection/value").ok_or("selection")?;
        if selection.get("reason").and_then(Json::as_str) != Some("attachmentMagazine") {
            continue;
        }
        defaults += 1;
        if row
            .pointer("/ownerRecordIndex/value")
            .and_then(Json::as_u64)
            == Some(u64::from(expectations::SALVAGE_REPAIR))
        {
            assert!(
                salvage.replace(selection).is_none(),
                "multiple salvage repair declarations"
            );
        }
        let complete = selection
            .get("defaultAttachmentsComplete")
            .and_then(Json::as_bool)
            .ok_or("default attachment coverage")?;
        if !complete {
            assert!(
                incomplete.replace((row, selection)).is_none(),
                "multiple incomplete declarations"
            );
        }
    }
    assert_eq!(defaults, 27, "all affected declarations");
    let (row, grapple) = incomplete.ok_or("one incomplete declaration")?;
    expectations::check_salvage_repair(salvage.ok_or("salvage repair declaration")?)?;
    expectations::check_grapple(grapple)?;
    let index = u32::try_from(
        row.pointer("/ownerRecordIndex/value")
            .and_then(Json::as_u64)
            .ok_or("physical owner")?,
    )?;
    assert_eq!(index, expectations::GRAPPLE, "the nominated LIVE owner");
    let guid = row
        .pointer("/ownerGuid/value")
        .and_then(Json::as_str)
        .ok_or("reduced owner GUID")?
        .parse::<Guid>()
        .map_err(|_| "invalid owner GUID")?;
    Ok((index, guid))
}

fn verify_default_entry(root: &StructValue<'_>, name: &str, class: &str) -> TestResult {
    let Some(Value::Array(components)) = root.field("Components") else {
        return Err("unreadable component list".into());
    };
    let mut default = None;
    for value in components {
        let component = match value {
            Value::Null => continue,
            Value::Struct(component) => component,
            _ => return Err("unreadable owner component".into()),
        };
        if component.type_name() == "SEntityComponentDefaultLoadoutParams" {
            assert!(
                default.replace(component).is_none(),
                "ambiguous default component"
            );
        }
    }
    let Some(Value::Struct(loadout)) = default.ok_or("default component")?.field("loadout") else {
        return Err("unreadable default loadout".into());
    };
    let Some(Value::Array(entries)) = loadout.field("entries") else {
        return Err("unreadable default entries".into());
    };
    let mut matches = 0_usize;
    for value in entries {
        let Value::Struct(entry) = value else {
            return Err("unreadable default entry".into());
        };
        let Some(Value::String(port)) = entry.field("itemPortName") else {
            return Err("unreadable default port name".into());
        };
        if !port.eq_ignore_ascii_case(name) {
            continue;
        }
        matches += 1;
        assert!(
            matches!(entry.field("entityClassName"), Some(Value::String(text)) if *text == class),
            "class mismatch between the raw default and the unresolved assignment"
        );
        assert!(
            matches!(entry.field("entityClassReference"), Some(Value::Null)),
            "the authored alternate reference must be explicitly null"
        );
    }
    assert_eq!(matches, 1, "unique original default assignment");
    Ok(())
}

fn verify_missing_entity(forge: &DataForge<'_>, class: &str) -> TestResult {
    assert!(!class.trim().is_empty(), "empty target name");
    let qualified = format!("{ENTITY_TYPE}.{class}");
    let mut entities = 0_usize;
    let mut unnamed = 0_usize;
    for record in forge.records() {
        if record.type_name()? != ENTITY_TYPE {
            continue;
        }
        entities += 1;
        let name = record.name()?;
        unnamed += usize::from(name.is_empty());
        assert!(
            !name.eq_ignore_ascii_case(class) && !name.eq_ignore_ascii_case(&qualified),
            "matching Entity outside the projected data"
        );
    }
    assert!(entities > 0, "empty Entity inventory");
    assert!(
        Entities::records_of_class(forge, class).is_empty(),
        "class lookup resolved an alternative"
    );
    writeln!(
        io::stdout().lock(),
        "unfilteredRecords={} entities={entities} unnamed={unnamed} matchingClasses=0 nullClassReferences=1 unresolvedDefaults=1",
        forge.records().len()
    )?;
    Ok(())
}
