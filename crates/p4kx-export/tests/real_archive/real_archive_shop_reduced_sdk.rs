// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_export::catalog_queries::shops::{
    self, ResolutionStatus, Shop, ShopInventoryResolution, ShopResolutionSelection,
};
use p4kx_export::catalog_queries::{DatasetAvailability, ProvenanceMode};
use p4kx_export::{ExportEntryCounts, StarmapTraversalBudget};
use p4kx_extraction::{Archive, SourceInventory, SourceValueState, SourcedValue};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::real_archive_catalog_table_parity::TestResult;
use crate::real_archive_marker_sdk_ab::finish_lower;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

#[path = "real_archive_shop_reduced_inventory.rs"]
mod inventory;

const ROWS: usize = 1_184;
const MAXIMUM_ROW_BYTES: usize = 1024 * 1024;
const MAXIMUM_SEQUENCE_BYTES: usize = 32 * 1024 * 1024;

#[test]
#[ignore = "installed LIVE 13220821 Archive: verify selected reduced Shop rows"]
fn installed_reduced_shop_rows_digest() -> TestResult {
    run("shops", digest_shops)
}

#[test]
#[ignore = "installed LIVE 13220821 Archive: verify selected reduced Shop resolution rows"]
fn installed_reduced_shop_resolutions_digest() -> TestResult {
    run("resolutions", digest_resolutions)
}

fn run(scope: &str, digest: impl FnOnce(&Archive) -> TestResult<Value>) -> TestResult {
    let mut result = None;
    equipment_input::with_archive(|archive| {
        let build = archive.build().ok_or("the Shop witness requires a Build")?;
        if build.change_number() != "13220821" {
            return Err("the Shop witness requires the exact retained LIVE Build".into());
        }
        let proof = digest(archive)?;
        result = Some(serde_json::to_string(&serde_json::json!({
            "format": "p4kx-basetool-shops-ordered-v1",
            "scope": scope,
            "build": build.change_number(),
            "provenanceMode": "markers-only",
            "proof": proof,
        }))?);
        Ok(())
    })?;
    let result = result.ok_or("the exact Shop witness did not complete")?;
    real_archive_verification::print_line(&format!("P4KX_BASETOOL_SHOPS_SDK {result}"));
    Ok(())
}

fn digest_shops(archive: &Archive) -> TestResult<Value> {
    let mut witness = OrderedRows::default();
    let summary = shops::visit_shops(archive, StarmapTraversalBudget::default(), None, |shop| {
        witness.add(&shop.registry.key, &shop_wire(shop))
    })?;
    let coverage = &summary.coverage;
    let names = coverage
        .names
        .as_ref()
        .ok_or("the Shop visit did not survey location names")?;
    if summary.build.as_ref() != archive.build()
        || !matches!(summary.availability, DatasetAvailability::Available)
        || summary.row_count != witness.rows
        || !coverage.registry_complete
        || coverage.declarations_complete != Some(true)
        || !names.routes_complete
        || !names.records.unreadable_headers.is_empty()
        || !names.records.unreadable_bodies.is_empty()
        || !names.records.incomplete_fields.is_empty()
    {
        return Err(
            "the complete Shop visit requires registry, declaration and name coverage".into(),
        );
    }
    check_sources(&summary.source_inventory, &coverage.entries)?;
    Ok(serde_json::json!({ "rows": witness.finish()? }))
}

fn digest_resolutions(archive: &Archive) -> TestResult<Value> {
    let snapshot =
        shops::read_shop_inventory_resolutions(archive, ShopResolutionSelection::All, None)?;
    let coverage = &snapshot.coverage;
    let discovery = coverage
        .discovery
        .as_ref()
        .ok_or("the resolution query did not survey declarations and the inventory directory")?;
    if snapshot.build.as_ref() != archive.build()
        || !matches!(snapshot.availability, DatasetAvailability::Available)
        || !coverage.registry_complete
        || !discovery.declarations_complete
        || !discovery.inventory_directory.source_set_complete()
    {
        return Err("the resolution witness does not cover the complete original input".into());
    }
    check_sources(&snapshot.source_inventory, &coverage.entries)?;

    let mut witness = OrderedRows::default();
    let mut status_counts = BTreeMap::new();
    for row in &snapshot.rows {
        let status = public_status(row)?;
        *status_counts.entry(status).or_insert(0_u32) += 1;
        witness.add(
            row.shop_key(),
            &ResolutionWire {
                shop_key: Cell::read(row.shop_key()),
                status: Cell::read(row.status()),
            },
        )?;
    }
    let expected = BTreeMap::from([
        ("ambiguous", 29),
        ("emptySource", 1),
        ("noDeclaredFile", 379),
        ("placeholder", 420),
        ("resolved", 310),
        ("unscanned", 45),
    ]);
    if status_counts != expected {
        return Err("the exact LIVE Shop resolution census has changed".into());
    }
    Ok(serde_json::json!({
        "rows": witness.finish()?,
        "availability": "available",
        "statusCounts": status_counts,
        "publicUnscannedCohort": 45,
    }))
}

fn check_sources(inventory: &SourceInventory, entries: &ExportEntryCounts) -> TestResult {
    if inventory.provenance_mode() != ProvenanceMode::MarkersOnly
        || inventory.use_count() != 0
        || inventory.source_count() != 0
        || entries.failed_required_reads != 0
        || entries.failed_dependencies != 0
        || entries.failed_projections != 0
        || entries.failed_selection_candidates != 0
    {
        return Err("the Shop witness requires complete MarkersOnly source coverage".into());
    }
    Ok(())
}

fn public_status(row: &ShopInventoryResolution) -> TestResult<&'static str> {
    let status = row.status();
    match status.value() {
        Some(ResolutionStatus::Resolved) => Ok("resolved"),
        Some(ResolutionStatus::Placeholder) => Ok("placeholder"),
        Some(ResolutionStatus::NoDeclaredFile) => Ok("noDeclaredFile"),
        Some(ResolutionStatus::Ambiguous) => Ok("ambiguous"),
        Some(ResolutionStatus::EmptySource) if status.origin().source_set_complete() => {
            Ok("emptySource")
        }
        Some(ResolutionStatus::Unscanned)
            if row.shop_key().origin().source_set_complete()
                && status.origin().contains_encrypted_source().is_none()
                && row.candidates().value().is_some_and(Vec::is_empty)
                && row.physical_targets().value().is_some_and(Vec::is_empty) =>
        {
            Ok("unscanned")
        }
        _ => Err("expected a verified public resolution status for the exact LIVE census".into()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Cell<T> {
    state: SourceValueState,
    value: Option<T>,
    contains_encrypted_source: Option<bool>,
}

impl<'source, T> Cell<&'source T> {
    fn read(value: &'source SourcedValue<T>) -> Self {
        Self {
            state: value.state(),
            value: value.value(),
            contains_encrypted_source: value.origin().contains_encrypted_source(),
        }
    }

    fn project<U>(self, read: impl FnOnce(&'source T) -> U) -> Cell<U> {
        Cell {
            state: self.state,
            value: self.value.map(read),
            contains_encrypted_source: self.contains_encrypted_source,
        }
    }

    fn try_project<U>(self, read: impl FnOnce(&'source T) -> TestResult<U>) -> TestResult<Cell<U>> {
        Ok(Cell {
            state: self.state,
            value: self.value.map(read).transpose()?,
            contains_encrypted_source: self.contains_encrypted_source,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShopWire<'source, Guid> {
    key: Cell<&'source String>,
    entity_guid: Cell<&'source String>,
    starmap_object_guid: Cell<Guid>,
    system: Cell<&'source String>,
    entity_name: Cell<&'source String>,
    registry_name: Cell<&'source String>,
    location: Cell<&'source String>,
    kind: Cell<&'source String>,
    brand: Cell<&'source String>,
    commodity_exchange: Cell<&'source bool>,
    inventory: Cell<&'source String>,
    containers: Cell<Vec<Cell<&'source String>>>,
    item_guids: Cell<Vec<Cell<&'source String>>>,
}

fn shop_wire(shop: &Shop) -> impl Serialize + '_ {
    let registry = &shop.registry;
    ShopWire {
        key: Cell::read(&registry.key),
        entity_guid: Cell::read(&registry.entity_guid),
        starmap_object_guid: Cell::read(&shop.starmap_object_guid),
        system: Cell::read(&registry.system),
        entity_name: Cell::read(&registry.entity_name),
        registry_name: Cell::read(&registry.registry_name),
        location: Cell::read(&registry.location),
        kind: Cell::read(&shop.kind),
        brand: Cell::read(&shop.brand),
        commodity_exchange: Cell::read(&registry.commodity_exchange),
        inventory: Cell::read(&shop.inventory),
        containers: Cell::read(&registry.containers)
            .project(|items| items.iter().map(Cell::read).collect()),
        item_guids: Cell::read(&shop.item_guids)
            .project(|items| items.as_slice().iter().map(Cell::read).collect()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ResolutionWire<'source> {
    shop_key: Cell<&'source String>,
    status: Cell<&'source ResolutionStatus>,
}

#[derive(Default)]
struct OrderedRows {
    rows: usize,
    bytes: usize,
    hash: Sha256,
    keys: Sha256,
    previous: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RowDigest {
    rows: usize,
    bytes: usize,
    sha256: String,
    key_sha256: String,
}

impl OrderedRows {
    fn add(&mut self, field: &SourcedValue<String>, row: &impl Serialize) -> TestResult {
        let key = field.value().ok_or("the Shop row requires a present key")?;
        if key.is_empty() || key <= &self.previous || self.rows == ROWS {
            return Err("the Shop scope has a missing, repeated or out-of-order key".into());
        }
        self.write(key, row)?;
        self.previous.clone_from(key);
        Ok(())
    }

    fn write(&mut self, key: &impl Serialize, row: &impl Serialize) -> TestResult {
        let encoded = serde_json::to_vec(row)?;
        if encoded.len() >= MAXIMUM_ROW_BYTES
            || self.bytes + encoded.len() + 1 > MAXIMUM_SEQUENCE_BYTES
        {
            return Err("the selected Shop row exceeded its private digest byte budget".into());
        }
        self.hash.update(&encoded);
        self.hash.update(b"\n");
        self.keys.update(serde_json::to_vec(key)?);
        self.keys.update(b"\n");
        self.bytes += encoded.len() + 1;
        self.rows += 1;
        Ok(())
    }

    fn finish(self) -> TestResult<RowDigest> {
        self.finish_count(ROWS)
    }

    fn finish_count(self, expected: usize) -> TestResult<RowDigest> {
        if self.rows != expected {
            return Err("the Shop scope differs from the exact LIVE row count".into());
        }
        Ok(RowDigest {
            rows: self.rows,
            bytes: self.bytes,
            sha256: finish_lower(self.hash)?,
            key_sha256: finish_lower(self.keys)?,
        })
    }
}
