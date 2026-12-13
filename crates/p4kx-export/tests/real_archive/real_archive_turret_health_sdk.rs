// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::env;

use p4kx_export::catalog_queries::equipment::durability::TurretHealth;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ProvenanceMode,
};
use p4kx_extraction::{
    Archive, DataForge, DataForgeEntry, DataType, SourceValueState, StructValue, TreeBuilder,
    Value as Original,
};

use crate::real_archive_catalog_table_parity::{
    Origins, Table, TestResult, capture_table, require_marker_inventory,
    with_bound_measurement_from_producer,
};
use crate::real_archive_resource_configurations_sdk::component_identity;
use crate::real_archive_scoped_equipment_sdk::equipment_input::with_archive;
use crate::real_archive_verification::print_line;

const TABLE_PATH: &str = "/configurations/turretHealth";
const PRODUCER: &str = "P4KX_TURRET_HEALTH_CATALOG_PRODUCER_REVISION";
const TURRET: &str = "SCItemTurretParams";
const REMOTE: &str = "SCItemTurretRemoteParams";
const REMOTE_POINTER: &str = "remoteTurret";
const PILOT: &str = "allowVehiclePilot";

#[test]
#[ignore = "cold marker SDK query: configure the installed Archive, key and Build"]
fn installed_turret_health_sdk_cold_all() -> TestResult {
    with_archive(|archive| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let build = archive.build().ok_or("the bound Archive lacks a Build")?;
        parsed.with_turret_health(CatalogRecordSelection::All, None, |snapshot| {
            let coverage = snapshot.coverage();
            if snapshot.build() != Some(build)
                || !matches!(snapshot.availability(), DatasetAvailability::Available)
                || !coverage.unreadable_headers.is_empty()
                || !coverage.unreadable_bodies.is_empty()
                || !coverage.incomplete_fields.is_empty()
            {
                return Err("the SDK must read the exact available and complete turret table".into());
            }
            require_marker_inventory(snapshot.source_inventory())?;
            if snapshot.rows().is_empty() {
                return Err("the marker turret table must contain rows".into());
            }
            let mut census = PilotCensus::default();
            for row in snapshot.rows() {
                census.observe(sdk_pilot(row)?);
            }
            print_line(&format!(
                "Turret Health SDK cold: build={} rows={} true={} false={} null={} absent={} unsupported={} sourceUses=0 physicalSources=0",
                build.change_number(), snapshot.rows().len(), census.allowed, census.denied,
                census.null, census.absent, census.unsupported,
            ));
            Ok(())
        })?
    })
}

#[test]
#[ignore = "same Build: configure the installed Archive and exact completed Normal Full producer"]
fn installed_turret_health_sdk_matches_complete_catalog() -> TestResult {
    let revision = env::var(PRODUCER)?;
    with_bound_measurement_from_producer(&revision, |archive, measurement| {
        let entry = DataForgeEntry::read(archive)?;
        let proof = prepare_turret_health(archive, &entry)?;
        let counts =
            measurement.verify_tables_with_retained_marker_origins([TABLE_PATH], &proof.tables)?;
        proof.report_census(counts.rows[0]);
        print_line(&format!(
            "retained Turret Health source closure: sourceUses={} physicalSources={}",
            counts.source_uses, counts.physical_sources,
        ));
        Ok(())
    })
}

pub(crate) struct TurretParity {
    pub(crate) tables: [Table; 1],
    census: PilotCensus,
}

impl TurretParity {
    pub(crate) fn report_census(&self, rows: usize) {
        print_line(&format!(
            "complete Turret Health SDK parity: rows={rows} true={} false={} null={} absent={} unsupported={}",
            self.census.allowed,
            self.census.denied,
            self.census.null,
            self.census.absent,
            self.census.unsupported,
        ));
    }
}

pub(crate) fn prepare_turret_health(
    archive: &Archive,
    entry: &DataForgeEntry,
) -> TestResult<TurretParity> {
    let expected = original_pilot_states(entry)?;
    let session = CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    parsed.with_turret_health(CatalogRecordSelection::All, None, |snapshot| {
        let census = check_original_rows(snapshot.rows(), expected)?;
        require_marker_inventory(snapshot.source_inventory())?;
        let table = capture_table(
            &snapshot,
            archive,
            &mut Origins::default(),
            component_identity,
        )?;
        Ok::<_, Box<dyn std::error::Error>>(TurretParity {
            tables: [table],
            census,
        })
    })?
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PilotState {
    Allowed,
    Denied,
    Null,
    Absent,
    Unsupported,
}

#[derive(Default)]
struct PilotCensus {
    allowed: usize,
    denied: usize,
    null: usize,
    absent: usize,
    unsupported: usize,
}

impl PilotCensus {
    const fn observe(&mut self, state: PilotState) {
        match state {
            PilotState::Allowed => self.allowed += 1,
            PilotState::Denied => self.denied += 1,
            PilotState::Null => self.null += 1,
            PilotState::Absent => self.absent += 1,
            PilotState::Unsupported => self.unsupported += 1,
        }
    }
}

fn sdk_pilot(row: &TurretHealth<'_>) -> TestResult<PilotState> {
    let cell = row.allow_vehicle_pilot();
    let origin = cell.origin();
    if origin.provenance_mode() != ProvenanceMode::MarkersOnly
        || !origin.source_set_complete()
        || !origin.source_uses_refs().is_empty()
    {
        return Err("the SDK pilot flag must carry only marker metadata".into());
    }
    match (cell.state(), cell.value().copied()) {
        (SourceValueState::Present, Some(true)) => Ok(PilotState::Allowed),
        (SourceValueState::Present, Some(false)) => Ok(PilotState::Denied),
        (SourceValueState::Null, None) => Ok(PilotState::Null),
        (SourceValueState::Absent, None) => Ok(PilotState::Absent),
        (SourceValueState::Unsupported, None) => Ok(PilotState::Unsupported),
        _ => Err("the turret pilot flag has an unreadable or inconsistent source cell".into()),
    }
}

type PhysicalPilots = BTreeMap<(u32, u32), PilotState>;

fn check_original_rows(
    rows: &[TurretHealth<'_>],
    mut original: PhysicalPilots,
) -> TestResult<PilotCensus> {
    let mut census = PilotCensus::default();
    for row in rows {
        let owner = row.owner();
        let physical = (
            *owner
                .record_index()
                .value()
                .ok_or("the physical turret Record index")?,
            *owner
                .component_ordinal()
                .value()
                .ok_or("the physical turret component ordinal")?,
        );
        let pilot = sdk_pilot(row)?;
        if original.remove(&physical) != Some(pilot) {
            return Err(
                format!("turret pilot source differs at physical component {physical:?}").into(),
            );
        }
        census.observe(pilot);
    }
    if rows.is_empty() || !original.is_empty() {
        return Err(
            "the turret table must cover every original admitted physical component".into(),
        );
    }
    Ok(census)
}

fn original_pilot_states(entry: &DataForgeEntry) -> TestResult<PhysicalPilots> {
    let forge = entry.open()?;
    let probe = forge
        .strict_pointer_probe("Components", TURRET)
        .ok_or("the turret declaration")?;
    let mut trees = TreeBuilder::new();
    let mut original = BTreeMap::new();
    for record in forge.records() {
        if record.type_name()? != "EntityClassDefinition" || !trees.holds(&probe, &record)? {
            continue;
        }
        let tree = trees.build(&record)?;
        let Some(Original::Array(components)) = tree.field("Components") else {
            return Err("the selected original Components array is unreadable".into());
        };
        for (ordinal, component) in components.iter().enumerate() {
            if let Original::Struct(component) = component
                && component.type_name() == TURRET
            {
                let physical = (tree.record_index(), u32::try_from(ordinal)?);
                if original
                    .insert(physical, original_pilot(&forge, component)?)
                    .is_some()
                {
                    return Err("duplicate original physical turret component".into());
                }
            }
        }
    }
    Ok(original)
}

fn original_pilot(forge: &DataForge<'_>, turret: &StructValue<'_>) -> TestResult<PilotState> {
    let Some(pointer) = turret
        .fields()
        .iter()
        .find(|field| field.name() == REMOTE_POINTER)
    else {
        return Ok(PilotState::Absent);
    };
    let storage = pointer.storage();
    if storage.data_type() != DataType::StrongPointer || storage.is_array() {
        return Err("the original turret slot is not a scalar StrongPointer".into());
    }
    let declared_index = u32::from(storage.target());
    let declared = forge
        .struct_at(declared_index)
        .ok_or("invalid original turret pointer target")?;
    if declared.name()? != REMOTE {
        return Ok(PilotState::Unsupported);
    }
    let remote = match pointer.value() {
        Original::Null => return Ok(PilotState::Null),
        Original::Struct(remote) => remote,
        _ => return Err("the original turret pointer is unreadable".into()),
    };
    if !original_target_matches(forge, remote, declared_index)? {
        return Ok(PilotState::Unsupported);
    }
    let Some(flag) = remote.fields().iter().find(|field| field.name() == PILOT) else {
        return Ok(PilotState::Absent);
    };
    if flag.storage().data_type() != DataType::Bool || flag.storage().is_array() {
        return Err("the original pilot flag is not a scalar Bool".into());
    }
    match flag.value() {
        Original::Bool(true) => Ok(PilotState::Allowed),
        Original::Bool(false) => Ok(PilotState::Denied),
        Original::Null => Ok(PilotState::Null),
        _ => Err("the original turret pilot Bool is unreadable".into()),
    }
}

fn original_target_matches(
    forge: &DataForge<'_>,
    remote: &StructValue<'_>,
    declared_index: u32,
) -> TestResult<bool> {
    let mut concrete = forge.struct_at(remote.struct_index());
    for _ in 0..forge.structs().len() {
        let Some(structure) = concrete else {
            return Ok(false);
        };
        if structure.index() == declared_index {
            return Ok(true);
        }
        concrete = structure.parent();
    }
    Err("the original turret target ancestry did not terminate".into())
}
