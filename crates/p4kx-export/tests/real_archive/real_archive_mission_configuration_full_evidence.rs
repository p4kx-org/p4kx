// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;
use std::collections::HashSet;
use std::fmt;

use p4kx_extraction::{DecimalU64, SourceLocation, SourceScope, SourceUseRole};
use serde::Deserialize;
use serde::de::{DeserializeSeed, Deserializer, Error as _, SeqAccess, Visitor};
use serde_json::Value;

use super::super::super::selected_origins::SelectOrigin;
use super::super::super::{TestResult, collect_references};
use super::super::wire::RowDigest;
use super::EncounterRow;

pub(super) struct MissionEvidence<'scope> {
    input: &'scope SourceScope,
    references: RefCell<HashSet<String>>,
}

impl<'scope> MissionEvidence<'scope> {
    pub(super) fn new(input: &'scope SourceScope) -> Self {
        Self {
            input,
            references: RefCell::default(),
        }
    }

    pub(super) const fn rows(&self, rows: RowDigest, shape: EncounterRow) -> MissionRows<'_> {
        MissionRows {
            rows,
            shape,
            references: &self.references,
        }
    }

    pub(super) const fn uses(&self) -> MissionUses<'_> {
        MissionUses {
            input: self.input,
            references: &self.references,
        }
    }

    pub(super) fn count(&self) -> usize {
        self.references.borrow().len()
    }
}

#[derive(Clone, Copy)]
pub(in crate::real_archive_catalog_table_parity) struct MissionRows<'scope> {
    rows: RowDigest,
    shape: EncounterRow,
    references: &'scope RefCell<HashSet<String>>,
}

impl<'de> DeserializeSeed<'de> for MissionRows<'_> {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        self.rows.read_with_witness(deserializer, |row| {
            let refs = mission_references(self.shape, row)?;
            let mut retained = self.references.borrow_mut();
            for id in refs {
                if !retained.contains(id) {
                    retained.insert(id.to_owned());
                }
            }
            Ok(())
        })
    }
}

fn mission_references(shape: EncounterRow, row: &Value) -> TestResult<HashSet<&str>> {
    let source = if shape == EncounterRow::MissionArena {
        row.get("source").ok_or("missing original mission arena")?
    } else {
        row
    };
    let mut references = HashSet::new();
    collect_references(source, &mut references);
    if shape == EncounterRow::MissionArena && references.is_empty() {
        return Err("a Full mission arena lacks its original contributors".into());
    }
    if row.pointer("/declaration/state").and_then(Value::as_str) == Some("absent")
        && row
            .pointer("/declaration/sourceUsesRefs")
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty)
    {
        return Err("a Full absence lacks its original declaration survey".into());
    }
    Ok(references)
}

#[derive(Clone, Copy)]
pub(in crate::real_archive_catalog_table_parity) struct MissionUses<'scope> {
    input: &'scope SourceScope,
    references: &'scope RefCell<HashSet<String>>,
}

impl<'de> DeserializeSeed<'de> for MissionUses<'_> {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for MissionUses<'_> {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the Full Catalog's mission source-use closure")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Value, A::Error> {
        let references = self.references.borrow();
        let mut includes = |id: &str| Ok(references.contains(id));
        let mut seen = HashSet::with_capacity(references.len());
        while let Some(row) = sequence.next_element_seed(SelectOrigin(&mut includes))? {
            let Some((id, row)) = row else { continue };
            if !seen.insert(id) {
                return Err(A::Error::custom("a Full mission source-use ID is repeated"));
            }
            check_use(self.input, &row).map_err(A::Error::custom)?;
        }
        if seen.len() != references.len() {
            return Err(A::Error::custom(
                "a Full mission source-use reference is unresolved",
            ));
        }
        Ok(Value::from(seen.len()))
    }
}

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum MissionLocation {
    DataForge {
        record_index: u32,
        field: String,
    },
    Subresource {
        namespace: String,
        indices: Vec<DecimalU64>,
        field: String,
    },
}

fn check_use(input: &SourceScope, row: &Value) -> TestResult {
    let role = match row.get("role").and_then(Value::as_str) {
        Some("payload") => SourceUseRole::Payload,
        Some("selector") => SourceUseRole::Selector,
        Some("conversion") => SourceUseRole::Conversion,
        _ => return Err("a Full mission use is not an authored contribution".into()),
    };
    let location = MissionLocation::deserialize(&row["location"])?;
    let location = match location {
        MissionLocation::DataForge {
            record_index,
            field,
        } => SourceLocation::DataForge {
            record_index,
            field,
        },
        MissionLocation::Subresource {
            namespace,
            indices,
            field,
        } => SourceLocation::Subresource {
            namespace,
            indices: indices.into_iter().map(DecimalU64::get).collect(),
            field,
        },
    };
    let reconstructed = input.at(location, role)?;
    if serde_json::to_value(reconstructed.description())? != *row {
        return Err("a Full mission use does not match its original DataForge coordinate".into());
    }
    Ok(())
}
