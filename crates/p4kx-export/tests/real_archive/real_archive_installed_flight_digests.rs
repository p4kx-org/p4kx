// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_export::catalog_queries::equipment::InstalledConfigurationSnapshot;
use p4kx_extraction::SourceValueState;
use serde_json::Value;

use super::super::compare_rows::{Projection, ship_row};
use super::super::digest_parity::fingerprint;
use super::super::{BoundMeasurement, Counts, TestResult, require_marker_inventory, wire_row};
use super::digest_runs::Fingerprint;
use super::interior_loadouts::{LOADOUTS, ShipLoadoutDigest};
use super::wire::{EncounterRow, OrderedRows};
use super::{RetainedMarkerEvidence, StreamedRowPaths};

pub(crate) struct StreamedFlightDigests {
    rows: OrderedRows,
    roots: ShipLoadoutDigest,
}

impl StreamedFlightDigests {
    pub(crate) fn new() -> TestResult<Self> {
        let mut rows = OrderedRows::with_encounter(EncounterRow::InstalledFlight);
        rows.use_marker_projection()?;
        Ok(Self {
            rows,
            roots: ShipLoadoutDigest::default(),
        })
    }

    pub(crate) fn retain(&mut self, snapshot: &InstalledConfigurationSnapshot) -> TestResult {
        require_marker_inventory(&snapshot.source_inventory)?;
        if snapshot.loadout_state == SourceValueState::Present {
            self.roots.append(snapshot.ship_record_index)?;
        }
        for row in &snapshot.rows {
            let wire = wire_row(row)?;
            let key = occurrence_key(&wire)?;
            self.rows.append_encounter_row(key, fingerprint(wire)?)?;
        }
        Ok(())
    }

    pub(crate) fn compare(
        self,
        measurement: &BoundMeasurement,
        path: &str,
        availability: DatasetAvailability,
    ) -> TestResult<Counts<1>> {
        let roots = self.roots.finish();
        measurement.verify_retained_marker_scope(
            StreamedRowPaths::Tables([path]),
            [availability],
            RetainedMarkerEvidence {
                rows: [self.rows.finish()],
                members: &[],
                texts: None,
            },
            |capture| capture.project(LOADOUTS, Projection::ShipLoadoutRows(roots)),
            |catalog| {
                if catalog.pointer(LOADOUTS) != Some(&Value::from(roots.count())) {
                    return Err(
                        "the retained catalog omits the physical Ship Loadout census".into(),
                    );
                }
                Ok(())
            },
        )
    }
}

pub(super) fn occurrence_key(row: &Value) -> TestResult<Fingerprint> {
    let physical_ship = ship_row::physical_ship_index::<serde_json::Error>(row)?;
    let location = row
        .pointer("/source/position")
        .filter(|cell| cell.get("state").and_then(Value::as_str) == Some("present"))
        .and_then(|cell| cell.get("value"))
        .ok_or("the Flight row lacks a present Loadout occurrence")?;
    if location.get("loadoutRecordIndex").and_then(Value::as_u64) != Some(u64::from(physical_ship))
    {
        return Err("the Flight occurrence belongs to another physical Ship".into());
    }
    let ordinals = location
        .get("portOrdinals")
        .and_then(Value::as_array)
        .filter(|path| {
            path.iter().all(|entry| {
                entry
                    .as_u64()
                    .is_some_and(|number| u32::try_from(number).is_ok())
            })
        })
        .ok_or("the Flight row lacks valid ordered port ordinals")?;
    Ok(fingerprint(serde_json::to_value((
        physical_ship,
        ordinals,
    ))?)?)
}

#[test]
fn flight_digest_requires_exact_occurrences_and_contributors() -> TestResult {
    use serde::de::DeserializeSeed as _;
    use serde_json::json;

    let row = |root, path: &[u32], reference| {
        json!({
            "shipRecordIndex": {"state": "present", "value": root},
            "shipGuid": {"state": "present", "value": "shared"},
            "source": {"position": {
                "state": "present",
                "value": {"loadoutRecordIndex": root, "portOrdinals": path},
                "sourceUsesRefs": [reference]
            }}
        })
    };
    let first = row(7, &[], "first");
    let second = row(7, &[1, 0], "second");
    let alias = row(4, &[], "alias");
    let mut rows = OrderedRows::with_encounter(EncounterRow::InstalledFlight);
    for original in [&first, &second, &alias] {
        rows.append_encounter_row(occurrence_key(original)?, fingerprint(original.clone())?)?;
    }
    let expected = rows.finish();
    assert_eq!(
        expected.deserialize(&json!([first, second, alias]))?,
        json!(3),
        "the physical root and Loadout encounter order define the exact fleet",
    );
    for changed in [
        json!([alias, second, first]),
        json!([first, second]),
        json!([first, row(7, &[0, 1], "second"), alias]),
        json!([first, row(7, &[1, 0], "different use"), alias]),
    ] {
        assert!(
            expected.deserialize(&changed).is_err(),
            "changed order, occurrences, or provenance must fail parity"
        );
    }
    let mut wrong_root = alias;
    wrong_root["source"]["position"]["value"]["loadoutRecordIndex"] = json!(7);
    assert!(
        occurrence_key(&wrong_root).is_err(),
        "a matching Ship GUID cannot replace physical Loadout root identity"
    );
    Ok(())
}
