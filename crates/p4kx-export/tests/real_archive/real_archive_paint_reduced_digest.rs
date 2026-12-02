// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::paints::PaintCompatibilityRow;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ProvenanceMode,
};
use p4kx_extraction::{Checksum, DataForge, DataForgeEntry, FieldPath, Guid};
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::PaintCensus;
use crate::real_archive_catalog_table_parity::TestResult;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

const DIGEST_FORMAT: &str = "p4kx-paint-ordered-v1";
const ITEM_ADDRESS: &str = "/itemGuid";

#[test]
#[ignore = "installed Archive: configure the exact Build for the reduced Paint readback"]
fn installed_paint_visitor_records_reduced_digest() -> TestResult {
    let mut receipt = None;
    equipment_input::with_archive(|archive| {
        let build = archive
            .build()
            .ok_or("the installed Archive has no Build")?;
        let entry = DataForgeEntry::read(archive)?;

        let mode = ProvenanceMode::MarkersOnly;
        let session = CatalogQuerySession::from_entry(
            archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?
        .with_provenance_mode(mode);
        let headers = entry.open()?;
        let mut census = PaintCensus::default();
        let mut digest = PaintDigest::new();
        let summary = session.parsed(None)?.visit_paint_compatibility(
            CatalogRecordSelection::All,
            None,
            |row| {
                census.observe(&row, mode)?;
                digest.add_row(&PaintRow::read(&row, &headers)?)
            },
        )?;
        census.check_complete(&summary, build)?;
        let inventory = &summary.source_inventory;
        if inventory.provenance_mode() != mode
            || inventory.use_count() != 0
            || inventory.source_count() != 0
            || summary.row_count != digest.rows
        {
            return Err("the Paint readback requires all rows from MarkersOnly".into());
        }
        receipt = Some(serde_json::to_string(&serde_json::json!({
            "format": DIGEST_FORMAT,
            "build": build.change_number(),
            "provenanceMode": "markers-only",
            "digest": digest.finish(),
        }))?);
        Ok(())
    })?;
    let receipt = receipt.ok_or("the complete Paint visit did not return its evidence")?;
    real_archive_verification::print_line(&format!("P4KX_BASETOOL_PAINT_SDK {receipt}"));
    Ok(())
}

#[derive(Serialize)]
struct PaintRow {
    item: PaintField,
    ships: Vec<PaintField>,
}

impl PaintRow {
    fn read(row: &PaintCompatibilityRow<'_>, headers: &DataForge<'_>) -> TestResult<Self> {
        let paint = row.paint();
        let item = PaintField::from_header(
            headers,
            row.record_index(),
            paint.item_guid(),
            ITEM_ADDRESS.to_owned(),
            paint.item_guid_origin().contains_encrypted_source(),
        )?;
        let guids = paint.ship_guids();
        let origins = paint.ship_guid_origins();
        let mut ships = Vec::with_capacity(guids.len());
        for (ordinal, (guid, record_index)) in guids.zip(row.ship_record_indices()).enumerate() {
            let address = format!("/shipGuids/{ordinal}");
            let path = FieldPath::parse(&address)?;
            let origin = origins
                .get(&path)
                .ok_or("a Paint link lacks its addressed origin")?;
            ships.push(PaintField::from_header(
                headers,
                record_index,
                guid,
                address,
                origin.contains_encrypted_source(),
            )?);
        }
        Ok(Self { item, ships })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PaintField {
    record_index: u32,
    guid: String,
    address: String,
    marker: Option<bool>,
}

impl PaintField {
    fn from_header(
        headers: &DataForge<'_>,
        record_index: u32,
        guid: Guid,
        address: String,
        marker: Option<bool>,
    ) -> TestResult<Self> {
        if headers
            .record(record_index)
            .is_none_or(|record| record.guid() != guid)
        {
            return Err("a Paint or Ship position differs from its stored Record GUID".into());
        }
        Ok(Self {
            record_index,
            guid: guid.to_string(),
            address,
            marker,
        })
    }
}

#[derive(Default, Debug, PartialEq, Eq, Serialize)]
struct MarkerCounts {
    encrypted: usize,
    unencrypted: usize,
    unknown: usize,
}

impl MarkerCounts {
    const fn add(&mut self, marker: Option<bool>) {
        match marker {
            Some(true) => self.encrypted += 1,
            Some(false) => self.unencrypted += 1,
            None => self.unknown += 1,
        }
    }
}

struct PaintDigest {
    sha256: Sha256,
    encoded: Vec<u8>,
    markers: MarkerCounts,
    rows: usize,
    links: usize,
}

#[derive(Serialize)]
struct DigestSummary {
    sha256: String,
    markers: MarkerCounts,
    rows: usize,
    links: usize,
}

impl PaintDigest {
    fn new() -> Self {
        let mut sha256 = Sha256::new();
        sha256.update(DIGEST_FORMAT);
        sha256.update(b"\n");
        Self {
            sha256,
            encoded: Vec::new(),
            markers: MarkerCounts::default(),
            rows: 0,
            links: 0,
        }
    }

    fn add_row(&mut self, row: &PaintRow) -> TestResult {
        self.encoded.clear();
        serde_json::to_writer(&mut self.encoded, row)?;
        self.sha256.update(&self.encoded);
        self.sha256.update(b"\n");
        self.rows += 1;
        self.links += row.ships.len();
        self.markers.add(row.item.marker);
        for ship in &row.ships {
            self.markers.add(ship.marker);
        }
        Ok(())
    }

    fn finish(self) -> DigestSummary {
        DigestSummary {
            sha256: Checksum::Sha256(self.sha256.finalize().into()).hex(),
            markers: self.markers,
            rows: self.rows,
            links: self.links,
        }
    }
}

#[test]
fn ordered_paint_digest_matches_the_cross_language_wire_vector() -> TestResult {
    let paint_guid = "00000000-0000-0000-0000-000000000001";
    let ship_guid = "00000000-0000-0000-0000-000000000002";
    let field = |record_index, guid: &str, address: &str, marker| PaintField {
        record_index,
        guid: guid.to_owned(),
        address: address.to_owned(),
        marker,
    };
    let mut row = PaintRow {
        item: field(7, paint_guid, ITEM_ADDRESS, Some(true)),
        ships: vec![
            field(9, ship_guid, "/shipGuids/0", Some(false)),
            field(11, ship_guid, "/shipGuids/1", None),
        ],
    };
    let mut digest = PaintDigest::new();
    digest.add_row(&row)?;
    let summary = digest.finish();
    assert_eq!(
        summary.sha256, "e9dff9d8c37172611a728e7cd8de1e9ca08daf00d82979892b0ced788728a5d7",
        "the exact ordered marker encoding must match the frame readback"
    );
    assert_eq!(
        (summary.rows, summary.links),
        (1, 2),
        "the two physical records that share a Ship GUID must both count as links"
    );
    assert_eq!(
        summary.markers,
        MarkerCounts {
            encrypted: 1,
            unencrypted: 1,
            unknown: 1,
        },
        "the owner and both links must contribute their distinct encryption states"
    );

    row.ships
        .last_mut()
        .ok_or("the fixture must include its unknown Ship marker")?
        .marker = Some(false);
    let mut changed = PaintDigest::new();
    changed.add_row(&row)?;
    assert_ne!(
        changed.finish().sha256,
        summary.sha256,
        "unknown and unencrypted markers must produce different digests"
    );
    Ok(())
}
