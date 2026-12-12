// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::hash::Hash;
use std::io::Read;
use std::path::PathBuf;

use p4kx_channels::PublicPatches;
use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_export::catalog_queries::equipment::EquipmentSnapshot;
use p4kx_extraction::{Archive, ArchiveWatch, ProvenanceMode, SourceInventory};
use serde::Serialize;
use serde::de::DeserializeSeed;
use serde_json::{Map, Value};

use crate::catalog_capture::CatalogCapture;
use crate::real_archive_catalog_preflight;
use crate::real_archive_catalog_size::replay::bindings::Binding;

#[path = "real_archive_catalog_compare_rows.rs"]
mod compare_rows;
#[path = "real_archive_complete_texts.rs"]
mod complete_texts;

#[path = "real_archive_catalog_digest_parity.rs"]
mod digest_parity;
#[path = "real_archive_json_digest.rs"]
mod json_digest;
#[path = "real_archive_loadout_census.rs"]
mod loadout_census;
#[path = "real_archive_catalog_measurement.rs"]
mod measurement;
#[path = "real_archive_catalog_placement_scope.rs"]
pub(crate) mod placement_scope;
#[path = "real_archive_retained_full_origins.rs"]
mod retained_origins;
#[path = "real_archive_catalog_scope_parity.rs"]
mod scope_parity;
#[path = "real_archive_ship_fleet.rs"]
mod ship_fleet;
#[path = "real_archive_ship_markers.rs"]
pub(crate) mod ship_markers;
#[path = "real_archive_catalog_stream_parity.rs"]
mod stream_parity;

pub(crate) use digest_parity::{DigestedTable, PhysicalSlot, fingerprint};
pub(crate) use json_digest::{SHA256_TEXT_BYTES, hex_digest, update_json_digest};
pub(crate) use loadout_census::ProducerSeal;
pub(crate) use measurement::{with_bound_measurement, with_bound_measurement_from_producer};
pub(crate) use retained_origins::RetainedOriginClosure;
pub(crate) use stream_parity::{
    DefinitionOwner, LootDocumentDigests, LootHarvestDataset, LootHarvestDigests, MarkerTable,
    MissionDisposition, OrderedPlacementEvidence, StreamedDefinitionDigests, StreamedFlightDigests,
    StreamedInteriorDigests, StreamedMarkerComponents, StreamedMissionDigests,
    StreamedPlacementDigests,
};

#[path = "real_archive_catalog_selected_origins.rs"]
mod selected_origins;

#[path = "real_archive_catalog_selected_array.rs"]
mod selected_array;
use selected_array::check_row_array_count;

#[path = "real_archive_catalog_inventory_rows.rs"]
mod inventory_rows;
use inventory_rows::{retain, select_export_rows, verify_inventory};

#[path = "real_archive_catalog_selected_row.rs"]
mod selected_row;

#[path = "real_archive_catalog_selected_texts.rs"]
mod selected_texts;
pub(crate) use selected_texts::ScopedTextProof;

#[path = "real_archive_catalog_selected_ships.rs"]
mod selected_ships;
pub(crate) use selected_row::{check_selected_marker_row, check_selected_row};

pub(crate) use compare_rows::first_difference;
use compare_rows::{ComparedRows, Projection, RowSelection};
#[path = "../support/catalog_marker_projection.rs"]
mod marker_projection;
pub(crate) use marker_projection::{project_full_value, read_full_origin};
use selected_origins::SelectedOrigins;

pub(crate) type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const USES: &str = "/provenance/uses";
const SOURCES: &str = "/provenance/sources";

pub(crate) struct Counts<const TABLES: usize> {
    pub(crate) rows: [usize; TABLES],
    pub(crate) source_uses: usize,
    pub(crate) physical_sources: usize,
}

#[path = "real_archive_guid_headers.rs"]
mod guid_headers;
pub(crate) use guid_headers::GuidHeaders;
pub(crate) use scope_parity::{capture_marker_rows, verify_tables};

pub(crate) struct BoundMeasurement {
    directory: PathBuf,
    binding: Binding,
    watch: ArchiveWatch,
}

#[test]
#[ignore = "same Build: set P4KX_DATA_P4K, P4KX_CATALOG_MEASUREMENT_DIR and P4KX_LAUNCHER_LOGS"]
fn installed_public_patch_matches_the_same_catalog_build() -> TestResult {
    let logs = launcher_logs()?;
    if !["log.log", "log.old.log"]
        .iter()
        .any(|name| logs.join(name).is_file())
    {
        return Err("the snapshot contains no launcher log".into());
    }
    compare_public_patch()?;
    Ok(())
}

#[test]
#[ignore = "same Build produced without launcher logs, with P4KX_LAUNCHER_LOGS set to an empty directory"]
fn installed_public_patch_is_null_without_launcher_logs() -> TestResult {
    let logs = launcher_logs()?;
    if std::fs::read_dir(logs)?.next().transpose()?.is_some() {
        return Err("the no-log comparison requires an empty directory".into());
    }
    assert_eq!(
        compare_public_patch()?,
        Value::Null,
        "an explicit null without logs"
    );
    Ok(())
}

fn launcher_logs() -> TestResult<PathBuf> {
    std::env::var_os("P4KX_LAUNCHER_LOGS")
        .map(PathBuf::from)
        .ok_or_else(|| "configure the launcher log directory".into())
}

fn compare_public_patch() -> TestResult<Value> {
    with_bound_measurement(|archive, measurement| {
        let build = archive.build().ok_or("missing installed Build identity")?;
        let patches = PublicPatches::standard_report();
        if !patches.is_complete() {
            return Err("the launcher log scan was incomplete".into());
        }
        let source = real_archive_catalog_preflight::source(&measurement.directory)?;
        measurement.binding.check_source_value(&source)?;
        let expected = serde_json::to_value(patches.value().of(build))?;
        if source.pointer("/build/publicPatch") != Some(&expected) {
            return Err("public patch mismatch: verify that producer and comparison used the same launcher logs".into());
        }
        Ok(expected)
    })
}

pub(crate) struct Table {
    availability: Value,
    rows: Vec<Value>,
    selection: RowSelection,
    provenance_mode: ProvenanceMode,
    nonlocalized_origins: bool,
}

impl Table {
    pub(crate) fn physical_ship_markers(
        availability: DatasetAvailability,
        ship: u32,
        rows: Vec<Value>,
    ) -> TestResult<Self> {
        Self::from_wire(
            availability,
            rows,
            RowSelection::PhysicalShip(ship),
            ProvenanceMode::MarkersOnly,
        )
    }

    pub(crate) fn rows(&self) -> &[Value] {
        &self.rows
    }

    fn compared_rows<'scope>(&'scope self, path: &'scope str) -> ComparedRows<'scope> {
        ComparedRows::table(path, &self.rows, self.selection)
            .with_provenance_mode(self.provenance_mode)
            .with_nonlocalized_origins(self.nonlocalized_origins)
    }

    fn from_wire(
        availability: DatasetAvailability,
        rows: Vec<Value>,
        selection: RowSelection,
        provenance_mode: ProvenanceMode,
    ) -> TestResult<Self> {
        Ok(Self {
            availability: serde_json::to_value(availability)?,
            rows,
            selection,
            provenance_mode,
            nonlocalized_origins: false,
        })
    }
}

pub(crate) fn capture_table<Row: Serialize, Id: Eq + Hash, Dependencies>(
    sdk: &EquipmentSnapshot<'_, Row, Dependencies>,
    archive: &Archive,
    origins: &mut Origins,
    identity: impl Fn(&Value) -> TestResult<Id>,
) -> TestResult<Table> {
    require_marker_inventory(sdk.source_inventory())?;
    let coverage = sdk.coverage();
    if sdk.build() != archive.build()
        || !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !coverage.incomplete_fields.is_empty()
        || sdk.rows().is_empty()
    {
        return Err("the SDK must read the matching Build and every complete original row".into());
    }
    capture_rows(
        sdk.availability(),
        sdk.rows(),
        sdk.source_inventory(),
        origins,
        identity,
    )
}

pub(crate) fn capture_rows<Row: Serialize, Id: Eq + Hash>(
    availability: DatasetAvailability,
    sdk_rows: &[Row],
    inventory: &SourceInventory,
    origins: &mut Origins,
    identity: impl Fn(&Value) -> TestResult<Id>,
) -> TestResult<Table> {
    let mut rows = Vec::with_capacity(sdk_rows.len());
    let mut physical = HashSet::new();
    for row in sdk_rows {
        let row = wire_row(row)?;
        if !physical.insert(identity(&row)?) {
            return Err("the SDK reports a duplicate physical row identity".into());
        }
        rows.push(row);
    }
    let mode = inventory.provenance_mode();
    if mode == ProvenanceMode::MarkersOnly {
        require_marker_inventory(inventory)?;
    } else if !rows.is_empty() {
        origins.extend(inventory, &rows)?;
    }
    Table::from_wire(availability, rows, RowSelection::All, mode)
}

/// Requires the public SDK inventory to retain only the marker profile.
pub(crate) fn require_marker_inventory(inventory: &SourceInventory) -> TestResult {
    if inventory.provenance_mode() != ProvenanceMode::MarkersOnly
        || inventory.iter_sources().len() != 0
        || inventory.iter_uses().len() != 0
    {
        return Err("the marker-only SDK retained a source inventory".into());
    }
    Ok(())
}

/// Hashes the canonical JSON wire value with object keys sorted and array order intact.
pub(crate) fn marker_digest(value: &impl Serialize) -> TestResult<String> {
    Ok(hex_digest(fingerprint(wire_row(value)?)?)?)
}

pub(crate) fn wire_row(row: &impl Serialize) -> TestResult<Value> {
    Ok(serde_json::from_slice(&serde_json::to_vec(row)?)?)
}

fn check_table(catalog: &Value, path: &str, sdk: &Table) -> TestResult {
    let table = catalog.pointer(path).ok_or("required full Catalog table")?;
    let count = Value::from(sdk.rows.len());
    if table.get("availability") != Some(&sdk.availability) || table.get("rows") != Some(&count) {
        return Err(format!("Catalog and SDK inventories differ at {path}").into());
    }
    Ok(())
}

pub(crate) fn collect_references<'a>(value: &'a Value, references: &mut HashSet<&'a str>) {
    match value {
        Value::Object(fields) => {
            if let Some(ids) = fields.get("sourceUsesRefs").and_then(Value::as_array) {
                references.extend(ids.iter().filter_map(Value::as_str));
            }
            for field in fields.values() {
                collect_references(field, references);
            }
        }
        Value::Array(values) => {
            for value in values {
                collect_references(value, references);
            }
        }
        _ => {}
    }
}

#[derive(Default, PartialEq)]
pub(crate) struct Origins {
    uses: Map<String, Value>,
    sources: Map<String, Value>,
}

impl Origins {
    pub(crate) fn contributing_counts(&self) -> (usize, usize) {
        (self.uses.len(), self.sources.len())
    }

    pub(crate) fn extend(&mut self, inventory: &SourceInventory, rows: &[Value]) -> TestResult {
        let mut needed = HashSet::new();
        for row in rows {
            collect_references(row, &mut needed);
        }
        self.extend_uses(inventory, needed)
    }

    fn extend_uses(&mut self, inventory: &SourceInventory, needed: HashSet<&str>) -> TestResult {
        digest_parity::capture_inventory(
            inventory,
            needed,
            |id, row| retain(&mut self.uses, id, row),
            |id, row| retain(&mut self.sources, id, row),
        )
    }

    pub(crate) fn extend_export_document(
        &mut self,
        document: &Value,
        rows: &[Value],
    ) -> TestResult {
        let mut uses = HashSet::new();
        for row in rows {
            collect_references(row, &mut uses);
        }
        let mut sources = HashSet::new();
        select_export_rows(document, USES, uses, |id, entry| {
            let source = entry
                .get("source")
                .and_then(Value::as_str)
                .ok_or("physical source identity")?;
            sources.insert(source);
            retain(&mut self.uses, id.to_owned(), entry.clone())
        })?;
        select_export_rows(document, SOURCES, sources, |id, entry| {
            retain(&mut self.sources, id.to_owned(), entry.clone())
        })
    }

    /// Captures selected Catalog sections and their expected contributing rows.
    pub(crate) fn read_scope(&self, input: impl Read, paths: &[&str]) -> serde_json::Result<Value> {
        let mut capture = CatalogCapture::default();
        for section in paths {
            capture.keep(section);
        }
        for (path, expected) in self.inventories() {
            capture.project(path, SelectedOrigins(expected));
        }
        capture.read(input)
    }

    pub(crate) fn verify(&self, catalog: &Value) -> TestResult {
        for (path, expected) in self.inventories() {
            verify_inventory(path, catalog.pointer(path), expected)?;
        }
        Ok(())
    }

    pub(crate) fn verify_in_document(&self, catalog: &Value) -> TestResult {
        for (path, expected) in self.inventories() {
            let entries = catalog
                .pointer(path)
                .ok_or("missing Catalog provenance array")?;
            let actual = SelectedOrigins(expected).deserialize(entries)?;
            verify_inventory(path, Some(&actual), expected)?;
        }
        Ok(())
    }

    const fn inventories(&self) -> [(&'static str, &Map<String, Value>); 2] {
        [(USES, &self.uses), (SOURCES, &self.sources)]
    }
}
