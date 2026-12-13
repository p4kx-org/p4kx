// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::Deserialize;
use serde::de::{Deserializer, Error as _, SeqAccess, Visitor};
use serde_json::{Value, json};

use super::super::super::selected_origins::SelectOrigin;
use super::super::super::{TestResult, collect_references};

#[derive(Default)]
pub(in crate::real_archive_catalog_table_parity) struct DocumentOrigins {
    rows: RefCell<RowOrigins>,
    sources: RefCell<HashSet<String>>,
}

#[derive(Default)]
struct RowOrigins {
    references: HashSet<String>,
    physical: HashMap<String, PhysicalClaim>,
    attributes: Vec<AttributeClaim>,
}

#[derive(PartialEq, Eq)]
struct PhysicalClaim {
    entry_index: u64,
    parent: Option<String>,
}

struct AttributeClaim {
    document: String,
    node: u64,
    attribute_ordinal: u64,
    references: Vec<String>,
}

impl DocumentOrigins {
    pub(super) fn record(&self, row: &Value) -> TestResult {
        let parent = entry_ref(row, "/containingContainer/value")?;
        let document = entry_ref(row, "/document/value")?;
        let mut rows = self.rows.borrow_mut();
        rows.remember_physical(parent, None)?;
        rows.remember_physical(document, Some(parent.0))?;
        let mut references = HashSet::new();
        collect_references(row, &mut references);
        for id in references {
            if !rows.references.contains(id) {
                rows.references.insert(id.to_owned());
            }
        }
        let links = row
            .pointer("/links/value")
            .and_then(Value::as_array)
            .ok_or("original Loot document links")?;
        for link in links {
            if let Some(claim) = AttributeClaim::read(document.0, link)? {
                rows.attributes.push(claim);
            }
        }
        Ok(())
    }

    pub(super) fn read_sources<'de, D: Deserializer<'de>>(
        &self,
        deserializer: D,
    ) -> Result<Value, D::Error> {
        deserializer.deserialize_seq(SourceRows(self))
    }

    pub(super) fn read_uses<'de, D: Deserializer<'de>>(
        &self,
        deserializer: D,
    ) -> Result<Value, D::Error> {
        deserializer.deserialize_seq(UseRows(self))
    }

    pub(super) fn verified_counts(
        catalog: &Value,
        use_path: &str,
        source_path: &str,
    ) -> TestResult<(usize, usize)> {
        let counts = catalog
            .pointer(use_path)
            .ok_or("missing retained Loot source usage")?;
        let use_count = count(counts.get("uses"))?;
        let source_count = count(counts.get("sources"))?;
        if catalog.pointer(source_path).is_none() || use_count == 0 || source_count == 0 {
            return Err("the retained Loot document proof has no physical source closure".into());
        }
        Ok((use_count, source_count))
    }
}

impl RowOrigins {
    fn remember_physical(&mut self, (id, index): (&str, u64), parent: Option<&str>) -> TestResult {
        let claim = PhysicalClaim {
            entry_index: index,
            parent: parent.map(str::to_owned),
        };
        if let Some(known) = self.physical.get(id) {
            if known != &claim {
                return Err("the Full Loot rows disagree on an Entry's physical identity".into());
            }
        } else {
            self.physical.insert(id.to_owned(), claim);
        }
        Ok(())
    }
}

fn entry_ref<'row>(row: &'row Value, path: &str) -> TestResult<(&'row str, u64)> {
    let entry = row
        .pointer(path)
        .ok_or("missing physical Loot Entry reference")?;
    Ok((
        entry
            .get("inputRef")
            .and_then(Value::as_str)
            .ok_or("physical Loot Entry source ID")?,
        entry
            .get("entryIndex")
            .and_then(Value::as_u64)
            .ok_or("physical Loot Entry index")?,
    ))
}

fn count(value: Option<&Value>) -> TestResult<usize> {
    Ok(usize::try_from(
        value
            .and_then(Value::as_u64)
            .ok_or("retained Loot inventory count")?,
    )?)
}

impl AttributeClaim {
    fn read(document: &str, link: &Value) -> TestResult<Option<Self>> {
        let cell = link.get("declaredPath").ok_or("original Loot link path")?;
        let uses = cell
            .get("sourceUsesRefs")
            .and_then(Value::as_array)
            .ok_or("Full Loot link attributes")?;
        if uses.is_empty() && cell.get("sourceSetComplete").and_then(Value::as_bool) == Some(false)
        {
            return Ok(None);
        }
        let node = link
            .pointer("/nodeIndex/value")
            .and_then(Value::as_u64)
            .ok_or("original Loot XML node index")?;
        let attribute_ordinal = link
            .pointer("/attributeOrdinal/value")
            .and_then(Value::as_u64)
            .ok_or("original Loot XML attribute ordinal")?;
        let references = uses
            .iter()
            .map(|id| {
                id.as_str()
                    .map(str::to_owned)
                    .ok_or("original Loot XML use ID")
            })
            .collect::<Result<_, _>>()?;
        Ok(Some(Self {
            document: document.to_owned(),
            node,
            attribute_ordinal,
            references,
        }))
    }

    fn proves(&self, used: &Value) -> bool {
        let location = &used["location"];
        if used["source"].as_str() != Some(self.document.as_str())
            || used["role"].as_str() != Some("payload")
            || used["scope"].as_str() != Some("payload")
            || location["type"].as_str() != Some("subresource")
            || location["namespace"].as_str() != Some("xml")
            || !location["field"]
                .as_str()
                .is_some_and(|field| field.eq_ignore_ascii_case("@objectContainer"))
        {
            return false;
        }
        let Some([first, second]) = location["indices"].as_array().map(Vec::as_slice) else {
            return false;
        };
        ordinal(first) == Some(self.node) && ordinal(second) == Some(self.attribute_ordinal)
    }
}

fn ordinal(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PhysicalRow {
    id: String,
    kind: String,
    #[serde(default)]
    entry_index: Value,
    ancestors: Vec<String>,
}

struct SourceRows<'scope>(&'scope DocumentOrigins);

impl<'de> Visitor<'de> for SourceRows<'_> {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the Full Catalog physical source identities")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Value, A::Error> {
        let rows = self.0.rows.borrow();
        if rows.physical.is_empty() {
            return Err(A::Error::custom(
                "the Full physical sources precede the selected Loot document rows",
            ));
        }
        let mut sources = self.0.sources.borrow_mut();
        while let Some(source) = sequence.next_element::<PhysicalRow>()? {
            if let Some(claim) = rows.physical.get(&source.id)
                && (!matches!(source.kind.as_str(), "archiveEntry" | "archiveEntryProof")
                    || ordinal(&source.entry_index) != Some(claim.entry_index)
                    || claim
                        .parent
                        .as_ref()
                        .is_some_and(|parent| !source.ancestors.contains(parent)))
            {
                return Err(A::Error::custom(
                    "a Full Loot Entry does not match its physical Archive lineage",
                ));
            }
            if !sources.insert(source.id) {
                return Err(A::Error::custom(
                    "duplicate Full Catalog physical source ID",
                ));
            }
        }
        if !rows.physical.keys().all(|id| sources.contains(id)) {
            return Err(A::Error::custom("an original Loot Entry source is missing"));
        }
        Ok(Value::from(sources.len()))
    }
}

struct UseRows<'scope>(&'scope DocumentOrigins);

impl<'de> Visitor<'de> for UseRows<'_> {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the Full Catalog's Loot document source-use closure")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Value, A::Error> {
        let rows = self.0.rows.borrow();
        let sources = self.0.sources.borrow();
        let mut includes = |id: &str| Ok(rows.references.contains(id));
        let mut uses = HashMap::new();
        let mut consumed_sources: HashSet<String> = rows.physical.keys().cloned().collect();
        while let Some(selected) = sequence.next_element_seed(SelectOrigin(&mut includes))? {
            let Some((id, row)) = selected else { continue };
            let source = row
                .get("source")
                .and_then(Value::as_str)
                .ok_or_else(|| A::Error::custom("missing Full Loot use source ID"))?;
            if !sources.contains(source)
                || !matches!(
                    row.get("role").and_then(Value::as_str),
                    Some("payload" | "selector" | "conversion")
                )
            {
                return Err(A::Error::custom(
                    "a Full Loot use lacks an original physical source or contributing role",
                ));
            }
            if !consumed_sources.contains(source) {
                consumed_sources.insert(source.to_owned());
            }
            if uses.insert(id, row).is_some() {
                return Err(A::Error::custom("duplicate Full Loot use ID"));
            }
        }
        if uses.len() != rows.references.len() {
            return Err(A::Error::custom(
                "a Full Loot source-use reference is unresolved",
            ));
        }
        for attribute in &rows.attributes {
            if !attribute
                .references
                .iter()
                .filter_map(|id| uses.get(id))
                .any(|used| attribute.proves(used))
            {
                return Err(A::Error::custom(
                    "a Full Loot link lost its original objectContainer attribute",
                ));
            }
        }
        Ok(json!({"uses": uses.len(), "sources": consumed_sources.len()}))
    }
}
