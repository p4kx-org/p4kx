// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::Deserialize;
use serde::de::{DeserializeSeed, Deserializer, Error as _, SeqAccess, Visitor};
use serde_json::{Value, json};

use super::compare_rows::Projection;
use super::selected_origins::SelectOrigin;
use super::stream_parity::RowDigest;
use super::{
    BoundMeasurement, Origins, SOURCES, TestResult, USES, collect_references, measurement,
    project_full_value,
};
use crate::catalog_capture::CatalogCapture;

#[path = "real_archive_retained_origin_constraints.rs"]
mod constraints;
use constraints::{ContributorCounts, NonlocalizedOrigins};

#[path = "real_archive_topology_origins.rs"]
mod topology;

#[derive(Clone, Copy)]
pub(super) enum PlacementTable {
    Nodes,
    Links,
    Rooms,
}

#[derive(Default)]
pub(crate) struct RetainedOriginClosure {
    references: RefCell<HashSet<String>>,
    inputs: Option<RefCell<HashSet<String>>>,
    sources: RefCell<HashMap<String, Vec<String>>>,
    checked_scope: Cell<Option<ContributorCounts>>,
    expected: Origins,
    addressed: AddressedOrigins,
    nonlocalized: NonlocalizedOrigins,
    topology: RefCell<topology::TopologyOrigins>,
}

pub(super) type AddressedOrigins = HashMap<String, Vec<(String, String)>>;

impl RetainedOriginClosure {
    pub(super) fn with_expected(expected: Origins) -> Self {
        Self {
            references: RefCell::new(expected.uses.keys().cloned().collect()),
            expected,
            ..Self::default()
        }
    }

    pub(super) fn with_inputs() -> Self {
        Self {
            inputs: Some(RefCell::default()),
            ..Self::default()
        }
    }

    pub(super) fn with_addressed_origins(mut self, addressed: AddressedOrigins) -> Self {
        self.addressed = addressed;
        self
    }

    pub(crate) fn record_row(&self, row: &Value) -> TestResult {
        self.record_scoped_row(row, false)
    }

    pub(super) fn record_scoped_row(&self, row: &Value, nonlocalized: bool) -> TestResult {
        let mut references = HashSet::new();
        collect_references(row, &mut references);
        if references.is_empty() {
            return Err("a retained Full row lacks contributing source uses".into());
        }
        if let Some(inputs) = &self.inputs {
            collect_input_refs(row, &mut inputs.borrow_mut())?;
        }
        if nonlocalized {
            self.nonlocalized.record(&references);
        }
        for (path, expected) in references
            .iter()
            .filter_map(|id| self.addressed.get(*id))
            .flatten()
        {
            let actual = row.pointer(path).and_then(Value::as_array);
            if !actual.is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(expected))) {
                return Err(format!(
                    "the retained Full row lacks its addressed source use at {path}"
                )
                .into());
            }
        }
        let mut union = self.references.borrow_mut();
        for reference in references {
            if !union.contains(reference) {
                union.insert(reference.to_owned());
            }
        }
        Ok(())
    }

    pub(super) fn project<'scope>(&'scope self, capture: &mut CatalogCapture<Projection<'scope>>) {
        capture.project(
            SOURCES,
            Projection::RetainedOrigins(RetainedOriginProjection::Sources(self)),
        );
        capture.project(
            USES,
            Projection::RetainedOrigins(RetainedOriginProjection::Uses(self)),
        );
    }

    pub(super) fn project_member<'scope>(
        &'scope self,
        capture: &mut CatalogCapture<Projection<'scope>>,
        path: &str,
    ) {
        capture.project(
            path,
            Projection::RetainedOrigins(RetainedOriginProjection::Member(self)),
        );
    }

    pub(super) fn finish(
        &self,
        catalog: &Value,
        replay: impl FnOnce() -> TestResult<Value>,
    ) -> TestResult<(usize, usize)> {
        if self
            .checked_scope
            .get()
            .is_none_or(|checked| checked == self.contributors())
        {
            return self.counts(catalog);
        }
        // The serialized Full inventory can precede selected text and legacy rows.
        self.sources.borrow_mut().clear();
        self.counts(&replay()?)
    }

    fn contributors(&self) -> ContributorCounts {
        ContributorCounts {
            uses: self.references.borrow().len(),
            inputs: self
                .inputs
                .as_ref()
                .map_or(0, |inputs| inputs.borrow().len()),
            nonlocalized: self.nonlocalized.len(),
        }
    }

    pub(super) fn counts(&self, catalog: &Value) -> TestResult<(usize, usize)> {
        self.topology.borrow().verify()?;
        let evidence = catalog
            .pointer(USES)
            .ok_or("missing retained Full source usage")?;
        let read_count = |name| -> TestResult<usize> {
            Ok(usize::try_from(
                evidence
                    .get(name)
                    .and_then(Value::as_u64)
                    .ok_or("retained Full inventory count")?,
            )?)
        };
        let uses = read_count("uses")?;
        let sources = read_count("sources")?;
        let contributors = self.contributors();
        if catalog.pointer(SOURCES).is_none()
            || self.checked_scope.get() != Some(contributors)
            || uses != contributors.uses
            || (uses == 0) != (sources == 0)
            || self
                .expected
                .sources
                .keys()
                .any(|id| !self.sources.borrow().contains_key(id))
        {
            return Err(
                "the retained Full use and physical source inventories do not close".into(),
            );
        }
        Ok((uses, sources))
    }
}

impl BoundMeasurement {
    pub(super) fn verify_retained_origin_counts(
        &self,
        scope: &RetainedOriginClosure,
        catalog: &Value,
    ) -> TestResult<(usize, usize)> {
        scope.finish(catalog, || {
            let mut capture = measurement::normal_capture();
            scope.project(&mut capture);
            self.read_catalog(&capture)
        })
    }
}

#[derive(Clone, Copy)]
pub(super) enum RetainedOriginProjection<'scope> {
    Rows(RowDigest, &'scope RetainedOriginClosure),
    Placements(RowDigest, &'scope RetainedOriginClosure, PlacementTable),
    Member(&'scope RetainedOriginClosure),
    Sources(&'scope RetainedOriginClosure),
    Uses(&'scope RetainedOriginClosure),
}

impl<'de> DeserializeSeed<'de> for RetainedOriginProjection<'_> {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        match self {
            Self::Rows(rows, origins) => {
                rows.read_with_witness(deserializer, |row| origins.record_row(row))
            }
            Self::Placements(rows, origins, table) => rows.read_with_witness(deserializer, |row| {
                origins.record_placement(table, row, false)
            }),
            Self::Member(origins) => {
                let mut row = Value::deserialize(deserializer)?;
                origins.record_row(&row).map_err(D::Error::custom)?;
                project_full_value(&mut row).map_err(D::Error::custom)?;
                Ok(row)
            }
            Self::Sources(origins) => deserializer.deserialize_seq(SourceRows(origins)),
            Self::Uses(origins) => deserializer.deserialize_seq(UseRows(origins)),
        }
    }
}

#[derive(Deserialize)]
struct PhysicalSource {
    id: String,
    ancestors: Vec<String>,
}

struct SourceRow<'scope>(&'scope Origins);

impl<'de> DeserializeSeed<'de> for SourceRow<'_> {
    type Value = PhysicalSource;

    fn deserialize<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<PhysicalSource, D::Error> {
        if self.0.sources.is_empty() {
            return PhysicalSource::deserialize(deserializer);
        }
        let row = Value::deserialize(deserializer)?;
        let id = row
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| D::Error::custom("a retained physical source has no ID"))?;
        if self
            .0
            .sources
            .get(id)
            .is_some_and(|expected| expected != &row)
        {
            return Err(D::Error::custom(
                "an independent physical source differs in the retained Full Catalog",
            ));
        }
        PhysicalSource::deserialize(row).map_err(D::Error::custom)
    }
}

struct SourceRows<'scope>(&'scope RetainedOriginClosure);

impl<'de> Visitor<'de> for SourceRows<'_> {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the retained Full physical source inventory")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Value, A::Error> {
        let mut sources = self.0.sources.borrow_mut();
        while let Some(source) = sequence.next_element_seed(SourceRow(&self.0.expected))? {
            if sources.insert(source.id, source.ancestors).is_some() {
                return Err(A::Error::custom(
                    "duplicate retained Full physical source ID",
                ));
            }
        }
        Ok(Value::from(sources.len()))
    }
}

struct UseRows<'scope>(&'scope RetainedOriginClosure);

impl<'de> Visitor<'de> for UseRows<'_> {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the retained Full row source-use closure")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Value, A::Error> {
        let references = self.0.references.borrow();
        let sources = self.0.sources.borrow();
        let mut includes = |id: &str| Ok(references.contains(id));
        let mut seen = HashSet::with_capacity(references.len());
        let mut physical = HashSet::new();
        if let Some(inputs) = &self.0.inputs {
            for id in inputs.borrow().iter() {
                collect_lineage(&sources, &mut physical, id).map_err(A::Error::custom)?;
            }
        }
        while let Some(selected) = sequence.next_element_seed(SelectOrigin(&mut includes))? {
            let Some((id, row)) = selected else { continue };
            self.0
                .nonlocalized
                .verify(&id, &row)
                .map_err(A::Error::custom)?;
            if self
                .0
                .expected
                .uses
                .get(&id)
                .is_some_and(|expected| expected != &row)
            {
                return Err(A::Error::custom(
                    "an independent use differs in the retained Full Catalog",
                ));
            }
            if !seen.insert(id) {
                return Err(A::Error::custom("duplicate retained Full source-use ID"));
            }
            let source = row
                .get("source")
                .and_then(Value::as_str)
                .ok_or_else(|| A::Error::custom("missing retained Full source ID"))?;
            collect_lineage(&sources, &mut physical, source).map_err(A::Error::custom)?;
        }
        if seen.len() != references.len() {
            return Err(A::Error::custom(
                "a retained Full source-use reference is unresolved",
            ));
        }
        self.0.checked_scope.set(Some(self.0.contributors()));
        Ok(json!({"uses": seen.len(), "sources": physical.len()}))
    }
}

fn collect_input_refs(value: &Value, sources: &mut HashSet<String>) -> TestResult {
    match value {
        Value::Array(values) => {
            for value in values {
                collect_input_refs(value, sources)?;
            }
        }
        Value::Object(fields) => {
            for (name, field) in fields {
                if name == "inputRef" {
                    let reference = field.as_str().ok_or("a physical inputRef is not an ID")?;
                    if !sources.contains(reference) {
                        sources.insert(reference.to_owned());
                    }
                } else {
                    collect_input_refs(field, sources)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn collect_lineage<'sources>(
    sources: &'sources HashMap<String, Vec<String>>,
    physical: &mut HashSet<&'sources str>,
    source: &str,
) -> TestResult {
    if physical.contains(source) {
        return Ok(());
    }
    let (source, _) = sources
        .get_key_value(source)
        .ok_or("a retained Full use has no physical source")?;
    let mut pending = vec![source.as_str()];
    while let Some(id) = pending.pop() {
        if physical.insert(id) {
            let parents = sources
                .get(id)
                .ok_or("a retained Full physical ancestor is absent")?;
            pending.extend(parents.iter().map(String::as_str));
        }
    }
    Ok(())
}

pub(super) fn verify_members(catalog: &Value, members: &[(&str, &Value)]) -> TestResult {
    for &(path, expected) in members {
        if catalog.pointer(path) != Some(expected) {
            return Err(format!("the retained Full member or its marker differs at {path}").into());
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "real_archive_retained_full_origins_tests.rs"]
mod tests;
