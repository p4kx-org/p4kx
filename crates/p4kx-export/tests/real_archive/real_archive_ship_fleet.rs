// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeSet, HashSet};
use std::env;
use std::time::Instant;

use p4kx_export::catalog_queries::equipment::{ShipSnapshot, with_ships};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_extraction::{Archive, Checksum, DataForgeEntry, Guid};
use sha2::{Digest as _, Sha256};

use super::TestResult;
use super::digest_parity::WireDigest;
use super::ship_markers::Issues;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

#[path = "real_archive_ship_fleet_compare.rs"]
mod compare;

pub(super) use compare::ShipRows;

#[derive(Debug, Eq, PartialEq)]
struct Owner {
    index: u32,
    guid: Guid,
    path: String,
    issues: Issues,
    digest: WireDigest,
}

struct Fleet {
    rows: Vec<Owner>,
    skipped: usize,
}

impl Fleet {
    fn claim(&self) -> String {
        let mut digest = Sha256::new();
        let mut incomplete = 0;
        for row in &self.rows {
            digest.update(row.digest);
            digest.update([u8::from(row.issues.owner), u8::from(row.issues.dependency)]);
            incomplete += usize::from(row.issues.owner);
        }
        let hash = Checksum::Sha256(digest.finalize().into()).hex();
        format!("{},{},{incomplete},{hash}", self.rows.len(), self.skipped)
    }

    fn check_headers(&self, entry: &DataForgeEntry) -> TestResult {
        let forge = entry.open()?;
        for owner in &self.rows {
            let record = forge
                .record(owner.index)
                .ok_or("missing original Ship owner")?;
            if record.guid() != owner.guid || record.record_path()? != owner.path {
                return Err("the Ship differs from its physical Record".into());
            }
        }
        Ok(())
    }

    fn check_selection(&self, selected: &Self, matches: impl Fn(&Owner) -> bool) -> TestResult {
        if !self
            .rows
            .iter()
            .filter(|owner| matches(owner))
            .eq(&selected.rows)
        {
            return Err(
                "narrow Ship rows, order or diagnostics differ from the complete scope".into(),
            );
        }
        Ok(())
    }
}

fn capture(archive: &Archive, snapshot: &ShipSnapshot<'_>) -> TestResult<Fleet> {
    let sources = snapshot.sources();
    let coverage = sources.coverage();
    let dependencies = sources.dependency_coverage();
    if sources.build().is_none()
        || sources.build() != archive.build()
        || !matches!(sources.availability(), DatasetAvailability::Available)
        || snapshot.rows().is_empty()
        || !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !dependencies.directory_complete()
        || !dependencies.failed_entries().is_empty()
        || !dependencies.failed_records().is_empty()
        || dependencies.incomplete_fields() != 0
    {
        return Err("incomplete Ship selection, reads or dependency operations".into());
    }
    super::require_marker_inventory(sources.source_inventory())?;
    if !snapshot.provenance().variant_source_use_sets().is_empty() {
        return Err("unexpected SDK variant inventory".into());
    }
    let mut owners = issue_set(&coverage.incomplete_fields)?;
    let mut inputs = issue_set(dependencies.incomplete_records())?;
    let mut seen = BTreeSet::new();
    let mut rows = Vec::with_capacity(snapshot.rows().len());
    for ship in snapshot.rows() {
        let source = ship.source();
        let index = *source.record_index().value().ok_or("missing Ship index")?;
        if !seen.insert(index)
            || ship.variant_source_use_set_ref().is_some()
            || !ship.variant_failed_source_uses().is_empty()
        {
            return Err("duplicate Ship or unexpected detailed variant evidence".into());
        }
        let row = ship.catalog_row().ok_or("missing canonical Ship")?;
        rows.push(Owner {
            index,
            guid: *source.guid().value().ok_or("missing Ship GUID")?,
            path: source
                .record_path()
                .value()
                .copied()
                .ok_or("missing Ship path")?
                .to_owned(),
            issues: Issues {
                owner: owners.remove(&index),
                dependency: inputs.remove(&index),
            },
            digest: super::fingerprint(super::wire_row(row)?)?,
        });
    }
    if !owners.is_empty() || !inputs.is_empty() {
        return Err("a diagnosed Ship has no physical output row".into());
    }
    Ok(Fleet {
        rows,
        skipped: coverage.skipped_leftovers,
    })
}

fn issue_set(indices: &[u32]) -> TestResult<BTreeSet<u32>> {
    if !indices.is_sorted_by(|left, right| left < right) {
        return Err("duplicate or unordered diagnostic indices".into());
    }
    Ok(indices.iter().copied().collect())
}

#[test]
#[ignore = "same Build: configure the complete Normal Full producer and revision"]
fn installed_ships_match_complete_catalog() -> TestResult {
    let producer = env::var("P4KX_SHIP_FLEET_PRODUCER_REVISION")?;
    let claim = super::with_bound_measurement_from_producer(&producer, |archive, measurement| {
        let entry = DataForgeEntry::read(archive)?;
        let session = CatalogQuerySession::from_entry(
            archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?;
        let parsed = session.parsed(None)?;
        let query = |selection| -> TestResult<Fleet> {
            parsed.with_ships(selection, None, |snapshot| capture(archive, &snapshot))?
        };
        let all = query(CatalogRecordSelection::All)?;

        let first = all.rows.first().ok_or("empty Ship fleet")?;
        let mut witnesses = vec![first];
        let mut seen = HashSet::new();
        for owner in [
            all.rows.iter().find(|row| row.issues.owner),
            all.rows.iter().find(|row| !seen.insert(row.guid)),
        ]
        .into_iter()
        .flatten()
        {
            if !witnesses.contains(&owner) {
                witnesses.push(owner);
            }
        }
        for owner in witnesses {
            let exact = query(CatalogRecordSelection::RecordIndex(owner.index))?;
            if exact.skipped != 0 {
                return Err("a selected physical Ship cannot also be skipped".into());
            }
            all.check_selection(&exact, |row| row.index == owner.index)?;
            let group = query(CatalogRecordSelection::Guid(owner.guid))?;
            all.check_selection(&group, |row| row.guid == owner.guid)?;
        }
        drop(parsed);
        all.check_headers(&entry)?;
        compare::verify(measurement, &all)?;
        Ok(all.claim())
    })?;
    real_archive_verification::print_line(&format!("shipFleetMarkerExpected={claim}"));
    Ok(())
}

#[test]
#[ignore = "isolated SDK query: configure the successful same-Build Ship comparison claim"]
fn installed_ships_cold_all() -> TestResult {
    let expected = env::var("P4KX_SHIP_FLEET_EXPECTED")?;
    equipment_input::with_archive(|archive| {
        let start = Instant::now();
        let (result, callback) = with_ships(
            archive,
            CatalogRecordSelection::All,
            CatalogLanguageSelection::Selected(&[]),
            None,
            |snapshot| {
                let check = Instant::now();
                let result = capture(archive, &snapshot);
                (result, check.elapsed())
            },
        )?;
        let elapsed = start.elapsed();
        let fleet = result?;
        let claim = fleet.claim();
        if claim != expected {
            return Err("cold Ship rows or coverage differ from the verified fleet".into());
        }
        real_archive_verification::print_line(&format!(
            "Ship query including callback {} us, verification callback {} us",
            elapsed.as_micros(),
            callback.as_micros()
        ));
        real_archive_verification::print_line(&format!("shipFleetMarkerVerified={claim}"));
        Ok(())
    })
}
