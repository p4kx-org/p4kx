// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Relative pointers for emitted wheel and movement values.

use std::collections::BTreeMap;
use std::fmt::Display;
use std::sync::Arc;

use p4kx_extraction::SourceUseRole;

use super::aggregate_evidence::VehicleEvidenceCapture;
use super::{
    VehicleAggregateEvidence, VehicleAggregateIssue, VehicleAttributeEvidence,
    VehicleImplementation,
};
use crate::markup::Element;

#[derive(Clone, Copy)]
pub(super) enum Role {
    Payload,
    Conversion,
}

type Groups<'a> = [(SourceUseRole, &'a VehicleAggregateEvidence); 3];

#[derive(Debug, Clone)]
struct Contributions {
    selectors: Arc<VehicleEvidenceCapture>,
    labels: VehicleAggregateEvidence,
    values: VehicleAggregateEvidence,
}

impl Contributions {
    fn groups(&self) -> Groups<'_> {
        [
            (SourceUseRole::Selector, self.selectors.evidence()),
            (SourceUseRole::Payload, &self.labels),
            (SourceUseRole::Conversion, &self.values),
        ]
    }
}

#[derive(Debug, Clone)]
pub(super) struct Evidence {
    aggregate: Contributions,
    fields: BTreeMap<String, Contributions>,
}

impl VehicleImplementation {
    /// Borrows the aggregate of the effective wheel and movement contributions.
    #[must_use]
    pub fn running_gear_evidence(&self) -> Option<[(SourceUseRole, &VehicleAggregateEvidence); 3]> {
        Some(self.declarations.running_gear.as_ref()?.aggregate.groups())
    }

    /// Yields relative JSON Pointers for emitted scalars, arrays and empty objects.
    ///
    /// Bind the caller's selection separately. Wheel fields include the effective part prefix.
    /// The optional modification name comes directly from the caller.
    pub fn running_gear_field_evidence(
        &self,
    ) -> impl Iterator<Item = (&str, [(SourceUseRole, &VehicleAggregateEvidence); 3])> {
        self.declarations.running_gear.iter().flat_map(|evidence| {
            evidence
                .fields
                .iter()
                .map(|(path, inputs)| (path.as_str(), inputs.groups()))
        })
    }
}

#[derive(Default)]
pub(super) struct Capture {
    pub(super) wheels: VehicleEvidenceCapture,
    selectors: VehicleEvidenceCapture,
    labels: VehicleEvidenceCapture,
    values: VehicleEvidenceCapture,
    fields: BTreeMap<String, Contributions>,
}

impl Capture {
    pub(super) fn from_prefix(prefix: &VehicleEvidenceCapture) -> Self {
        Self {
            wheels: prefix.clone(),
            ..Self::default()
        }
    }

    pub(super) fn wheel(&mut self, index: usize) -> Trace<'_> {
        let selectors = self.wheels.clone();
        Trace::new(self, format!("/wheels/{index}"), selectors)
    }

    pub(super) fn finish(mut self, modified: bool) -> Evidence {
        let wheels = std::mem::take(&mut self.wheels);
        self.selectors.include(&wheels);
        Trace::new(&mut self, "/wheels".into(), wheels).shape();
        if modified {
            Trace::new(
                &mut self,
                "/modification".into(),
                VehicleEvidenceCapture::new(),
            )
            .shape();
        }
        Evidence {
            aggregate: Contributions {
                selectors: Arc::new(self.selectors),
                labels: self.labels.finish(),
                values: self.values.finish(),
            },
            fields: self.fields,
        }
    }
}

struct Cursor<'a> {
    output: &'a mut Capture,
    path: String,
    // All fields selected by the same XML prefix share its coordinates.
    selectors: Arc<VehicleEvidenceCapture>,
}

/// Only observed projections allocate paths or retain XML coordinates.
#[derive(Default)]
pub(super) struct Trace<'a>(Option<Cursor<'a>>);

impl<'a> Trace<'a> {
    fn new(output: &'a mut Capture, path: String, selectors: VehicleEvidenceCapture) -> Self {
        Self(Some(Cursor {
            output,
            path,
            selectors: Arc::new(selectors),
        }))
    }

    pub(super) fn movement(output: Option<&'a mut Capture>) -> Self {
        output.map_or_else(Self::default, |output| {
            Self::new(output, "/movement".into(), VehicleEvidenceCapture::new())
        })
    }

    pub(super) fn child(&mut self, key: impl Display) -> Trace<'_> {
        Trace(self.0.as_mut().map(|cursor| Cursor {
            output: cursor.output,
            path: format!("{}/{key}", cursor.path),
            selectors: Arc::clone(&cursor.selectors),
        }))
    }

    pub(super) fn select(&mut self, node: &Element, field: &str) {
        if let Some(cursor) = &mut self.0 {
            Arc::make_mut(&mut cursor.selectors).element(node, field);
            cursor.output.selectors.element(node, field);
        }
    }

    pub(super) fn select_name(&mut self, evidence: Option<&VehicleAttributeEvidence>) {
        if let Some(cursor) = &mut self.0 {
            let selectors = Arc::make_mut(&mut cursor.selectors);
            if let Some(evidence) = evidence {
                selectors.assignment(evidence);
                cursor.output.selectors.assignment(evidence);
            } else {
                selectors.issue(VehicleAggregateIssue::OriginalEvidenceUnavailable);
                cursor
                    .output
                    .selectors
                    .issue(VehicleAggregateIssue::OriginalEvidenceUnavailable);
            }
        }
    }

    pub(super) fn shape(self) {
        if let Some(cursor) = self.0 {
            cursor.record(VehicleEvidenceCapture::new(), VehicleEvidenceCapture::new());
        }
    }

    pub(super) fn indices(mut self, count: usize) {
        for index in 0..count {
            self.child(index).shape();
        }
        self.shape();
    }

    pub(super) fn element(self, node: &Element, role: Role) {
        if let Some(cursor) = self.0 {
            let mut source = VehicleEvidenceCapture::new();
            source.element(node, "$name");
            cursor.value(source, role);
        }
    }

    pub(super) fn assignment(self, evidence: Option<&VehicleAttributeEvidence>, role: Role) {
        if let Some(mut cursor) = self.0 {
            let mut source = VehicleEvidenceCapture::new();
            if let Some(evidence) = evidence {
                source.selection(Some(evidence.original().clone()));
                for site in evidence.selectors() {
                    Arc::make_mut(&mut cursor.selectors).selection(Some(site.clone()));
                    cursor.output.selectors.selection(Some(site.clone()));
                }
            } else {
                source.issue(VehicleAggregateIssue::OriginalEvidenceUnavailable);
            }
            cursor.value(source, role);
        }
    }

    pub(super) fn missing(&mut self, node: &Element, name: &str) {
        if let Some(cursor) = &mut self.0 {
            cursor.output.selectors.field(node, name);
        }
    }

    pub(super) fn count(&self) -> usize {
        self.0
            .as_ref()
            .map_or(0, |cursor| cursor.output.fields.len())
    }

    pub(super) fn finish_object(mut self, node: &Element, start: usize) {
        if self.0.is_some() && self.count() == start {
            self.select(node, "$attributes");
            self.shape();
        }
    }
}

impl Cursor<'_> {
    fn value(self, source: VehicleEvidenceCapture, role: Role) {
        if matches!(role, Role::Conversion) {
            self.output.values.include(&source);
            self.record(VehicleEvidenceCapture::new(), source);
        } else {
            self.output.labels.include(&source);
            self.record(source, VehicleEvidenceCapture::new());
        }
    }

    fn record(self, labels: VehicleEvidenceCapture, values: VehicleEvidenceCapture) {
        self.output.fields.insert(
            self.path,
            Contributions {
                selectors: self.selectors,
                labels: labels.finish(),
                values: values.finish(),
            },
        );
    }
}
