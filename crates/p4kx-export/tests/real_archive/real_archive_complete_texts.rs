// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fmt;
use std::io::Write as _;

use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use serde::Serialize;
use serde::de::{DeserializeSeed, Deserializer, Error as _, IgnoredAny, SeqAccess, Visitor};
use serde_json::Value;

use super::measurement::normal_capture;
use super::{
    Projection, TestResult, fingerprint, project_full_value, with_bound_measurement_from_producer,
};

#[path = "real_archive_complete_text_owners.rs"]
mod owners;
#[path = "real_archive_complete_texts_tests.rs"]
mod tests;

#[test]
#[ignore = "same Build: set P4KX_DATA_P4K, P4KX_CATALOG_MEASUREMENT_DIR and P4KX_TEXT_CATALOG_PRODUCER_REVISION"]
fn installed_sdk_texts_match_the_complete_catalog() -> TestResult {
    let producer = std::env::var("P4KX_TEXT_CATALOG_PRODUCER_REVISION")?;
    with_bound_measurement_from_producer(&producer, |archive, measurement| {
        let texts = {
            let session =
                CatalogQuerySession::open(archive, CatalogLanguageSelection::AllAvailable, None)?;
            owners::collect(&session.parsed(None)?)?
        };
        let domains = [&texts.public, &texts.game];
        let mut capture = normal_capture();
        for rows in domains {
            capture.project(rows.path, Projection::CompleteTexts(rows));
        }
        let catalog = measurement.read_catalog(&capture)?;
        for rows in domains {
            let count = rows.by_key.len();
            let repeated = rows.by_key.values().filter(|row| row.repeated).count();
            if repeated == 0 || catalog.pointer(rows.path) != Some(&Value::from(count)) {
                return Err(format!(
                    "missing complete array or overlapping SDK observations for {}",
                    rows.path
                )
                .into());
            }
            writeln!(
                std::io::stdout().lock(),
                "{} rows={count} repeated_across_snapshots={repeated}",
                rows.path
            )?;
        }
        Ok(())
    })
}

struct Texts {
    public: DomainRows,
    game: DomainRows,
}

impl Texts {
    const fn new() -> Self {
        Self {
            public: DomainRows::new("/texts/publicNames", "name"),
            game: DomainRows::new("/texts/gameTexts", "text"),
        }
    }

    fn add(&mut self, public: &[impl Serialize], game: &[impl Serialize]) -> TestResult {
        self.public.add(public)?;
        self.game.add(game)
    }
}

pub(super) struct DomainRows {
    path: &'static str,
    prefix: &'static str,
    by_key: BTreeMap<String, Observed>,
}

struct Observed {
    signature: Signature,
    repeated: bool,
}

#[derive(PartialEq, Eq)]
struct Signature {
    payload: [u8; 32],
    markers: Vec<Option<bool>>,
}

impl DomainRows {
    const fn new(path: &'static str, prefix: &'static str) -> Self {
        Self {
            path,
            prefix,
            by_key: BTreeMap::new(),
        }
    }

    fn add(&mut self, rows: &[impl Serialize]) -> TestResult {
        let mut previous = None;
        for (index, row) in rows.iter().enumerate() {
            let (key, signature) = self.signature(serde_json::to_value(row)?)?;
            if let Some((last, observed)) = previous {
                if last >= key {
                    return Err(
                        format!("{} SDK order or duplicate at row {index}", self.path).into(),
                    );
                }
                self.observe(last, observed)?;
            }
            previous = Some((key, signature));
        }
        if let Some((key, signature)) = previous {
            self.observe(key, signature)?;
        }
        Ok(())
    }

    fn observe(&mut self, key: String, signature: Signature) -> TestResult {
        match self.by_key.entry(key) {
            Entry::Vacant(entry) => {
                entry.insert(Observed {
                    signature,
                    repeated: false,
                });
            }
            Entry::Occupied(mut entry) => {
                let observed = entry.get_mut();
                observed
                    .signature
                    .merge(signature)
                    .map_err(|error| format!("{} SDK overlap: {error}", self.path))?;
                observed.repeated = true;
            }
        }
        Ok(())
    }

    fn signature(&self, mut row: Value) -> TestResult<(String, Signature)> {
        row.sort_all_objects();
        let key = row
            .pointer("/key/value")
            .and_then(Value::as_str)
            .ok_or("missing text key")?
            .to_owned();
        let id = format!("{}:{}:{key}", self.prefix, key.len());
        if row.pointer("/id/value").and_then(Value::as_str) != Some(id.as_str()) {
            return Err("text identity differs from its domain and original key".into());
        }
        let mut markers = Vec::new();
        for field in ["id", "key", "translations"] {
            let cell = row.get_mut(field).ok_or("missing canonical text field")?;
            if cell["state"] != "present" {
                return Err("missing canonical text identity or translation map".into());
            }
            take_marker(cell, &mut markers)?;
        }
        // Sorted language keys give each marker a stable position within an identical payload.
        let translations = row
            .pointer_mut("/translations/value")
            .and_then(Value::as_object_mut)
            .ok_or("invalid translations")?;
        for forms in translations.values_mut() {
            for field in ["sourceText", "displayText"] {
                take_marker(
                    forms.get_mut(field).ok_or("missing text form")?,
                    &mut markers,
                )?;
            }
        }
        Ok((
            key,
            Signature {
                payload: fingerprint(row)?,
                markers,
            },
        ))
    }
}

fn take_marker(cell: &mut Value, markers: &mut Vec<Option<bool>>) -> TestResult {
    let marker = cell
        .as_object_mut()
        .and_then(|object| object.remove("containsEncryptedSource"))
        .ok_or("missing text encryption marker")?;
    markers.push(serde_json::from_value(marker)?);
    Ok(())
}

impl Signature {
    fn merge(&mut self, other: Self) -> TestResult {
        if self.payload != other.payload || self.markers.len() != other.markers.len() {
            return Err("different values, states or languages for one SDK text".into());
        }
        for (left, right) in self.markers.iter_mut().zip(other.markers) {
            *left = match (*left, right) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            };
        }
        Ok(())
    }
}

impl<'de> DeserializeSeed<'de> for &DomainRows {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for &DomainRows {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "the complete retained {} array", self.path)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut rows: A) -> Result<Value, A::Error> {
        for (index, (expected_key, expected)) in self.by_key.iter().enumerate() {
            let difference =
                |reason: &str| A::Error::custom(format!("{} row {index}: {reason}", self.path));
            let mut row = rows
                .next_element::<Value>()?
                .ok_or_else(|| difference("missing Full row"))?;
            project_full_value(&mut row).map_err(A::Error::custom)?;
            let (key, actual) = self.signature(row).map_err(A::Error::custom)?;
            if key != *expected_key {
                return Err(difference("different key or order"));
            }
            if actual.payload != expected.signature.payload {
                return Err(difference("different values, states or languages"));
            }
            if actual.markers != expected.signature.markers {
                return Err(difference("different encryption markers"));
            }
        }
        if rows.next_element::<IgnoredAny>()?.is_some() {
            return Err(A::Error::custom(format!("extra Full row in {}", self.path)));
        }
        Ok(Value::from(self.by_key.len()))
    }
}
