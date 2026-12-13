// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fmt;

use serde::de::{DeserializeSeed, Deserializer, Error as _, IgnoredAny, SeqAccess, Visitor};
use serde_json::Value;

use super::super::{
    BoundMeasurement, Projection, TestResult, fingerprint, measurement, ship_markers,
};
use super::{Fleet, Owner};

#[cfg(test)]
#[path = "real_archive_ship_fleet_tests.rs"]
mod tests;

#[derive(Clone, Copy)]
pub(in super::super) struct ShipRows<'fleet>(&'fleet [Owner]);

impl<'de> DeserializeSeed<'de> for ShipRows<'_> {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for ShipRows<'_> {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the complete ordered physical Ship array")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut rows: A) -> Result<Value, A::Error> {
        for (ordinal, expected) in self.0.iter().enumerate() {
            let mut row = rows
                .next_element::<Value>()?
                .ok_or_else(|| A::Error::custom(format!("missing Ship at ordinal {ordinal}")))?;
            let issues = ship_markers::project(&mut row).map_err(A::Error::custom)?;
            if issues != expected.issues {
                return Err(A::Error::custom(format!(
                    "Ship diagnostics differ at ordinal {ordinal}, expected {:?}, found {issues:?}",
                    expected.issues
                )));
            }
            if fingerprint(row).map_err(A::Error::custom)? != expected.digest {
                return Err(A::Error::custom(format!(
                    "Ship row, order or marker differs at ordinal {ordinal}"
                )));
            }
        }
        if rows.next_element::<IgnoredAny>()?.is_some() {
            return Err(A::Error::custom("unexpected additional Ship"));
        }
        Ok(Value::from(self.0.len()))
    }
}

pub(super) fn verify(measurement: &BoundMeasurement, fleet: &Fleet) -> TestResult {
    let mut capture = measurement::normal_capture();
    capture.project("/ships", Projection::CanonicalShips(ShipRows(&fleet.rows)));
    capture.keep("/exportHealth/kinds");
    let catalog = measurement.read_catalog(&capture)?;
    if catalog.get("ships") != Some(&Value::from(fleet.rows.len())) {
        return Err("missing complete Ship projection".into());
    }
    let kinds = catalog
        .pointer("/exportHealth/kinds")
        .and_then(Value::as_array)
        .ok_or("missing producer selection accounting")?;
    verify_counts(kinds, fleet.rows.len(), fleet.skipped)
}

fn verify_counts(kinds: &[Value], rows: usize, skipped: usize) -> TestResult {
    let mut matches = kinds
        .iter()
        .filter(|kind| kind.get("kind").and_then(Value::as_str) == Some("ships"));
    let health = matches.next().ok_or("missing Ship accounting")?;
    if matches.next().is_some()
        || ["read", "projection"]
            .into_iter()
            .any(|key| health.get(key).and_then(Value::as_str) != Some("complete"))
        || ["sourceInventoryComplete", "fieldInventoryComplete"]
            .into_iter()
            .any(|key| health.get(key).and_then(Value::as_bool) != Some(true))
        || ["failedEntries", "failedRecords"].into_iter().any(|key| {
            !health
                .get(key)
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
        })
    {
        return Err("ambiguous or incomplete Ship accounting".into());
    }
    for (path, expected) in [
        ("/writtenRows", rows),
        ("/sourceRecords/projected", rows),
        ("/sourceRecords/intentionallySkipped", skipped),
        (
            "/sourceRecords/selected",
            rows.checked_add(skipped).ok_or("Ship count overflow")?,
        ),
        ("/sourceRecords/omittedAfterReadFailure", 0),
        ("/sourceRecords/omittedAfterProjectionFailure", 0),
        ("/failedDerivedProjections", 0),
    ] {
        if health.pointer(path) != Some(&Value::from(expected)) {
            return Err(format!("Ship selection differs at {path}").into());
        }
    }
    Ok(())
}
