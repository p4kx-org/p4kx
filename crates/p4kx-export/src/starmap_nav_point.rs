// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Navigation metadata indexed within a single physical container.

use std::collections::HashMap;

use p4kx_extraction::{Entry, Guid, SourceUse, SourceUses, SourceValue, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use super::{EntXmlFiles, EntXmlRequest};
use crate::catalog_read::original::{EntryDiagnosis, EntryRead, EntryXml};
use crate::entry_source::EntrySource;
use crate::export_diagnostic::ExportDiagnosticCode;
use crate::export_ledger::{ExportLedger, SourceDisposition};
use crate::schema_fields::every_field_required;
use crate::starmap_xml::{Node, Root};
use crate::{CatalogError, ExportAccountingError, Kind};

#[path = "starmap_nav_point_document.rs"]
mod document;
pub use document::NavigationPoint;

const COMPONENT: &str = "EntityComponentNavPointMetadata";

/// The local link state, independent of DataForge resolution and live route availability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(extend("x-p4kx-vocabularyClass" = "control"))]
#[non_exhaustive]
pub enum NavigationStatus {
    /// No direct marker and no matching companion.
    Undeclared,
    /// A direct marker has no companion in a complete inventory.
    Missing,
    /// One marker and one companion agree on the placement GUID.
    Matched,
    /// Multiple declarations or candidates share this identity.
    Ambiguous,
    /// The marker or action area disagrees with the companion.
    Conflicting,
    /// A required identity is missing or malformed.
    Invalid,
    /// An incomplete read prevents a unique conclusion.
    Incomplete,
}

/// Direct markers and all navigation candidates in physical member and XML order.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct NavigationLink {
    /// Number of direct marker declarations under the Child's instance metadata.
    pub marker_count: SourcedValue<u32>,
    /// Whether the descriptor and selected member inventory were readable.
    pub inventory_complete: bool,
    /// Every point whose entity GUID matches this Child in this physical container.
    pub candidates: SourcedValue<Vec<NavigationPoint>>,
    /// Result of checking the local identity and declaration cardinality.
    pub status: SourcedValue<NavigationStatus>,
}

impl NavigationLink {
    /// Returns a point only for a uniquely matched declaration.
    #[must_use]
    pub fn matched(&self) -> Option<&NavigationPoint> {
        match (self.status.value()?, self.candidates.value()?.as_slice()) {
            (NavigationStatus::Matched, [point]) => Some(point),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct Markers {
    count: u32,
    selectors: Vec<SourceUse>,
}

impl Markers {
    pub(super) fn read(xml: &EntryXml<'_, '_, '_>, child: Root<'_>) -> Result<Self, CatalogError> {
        let mut count = 0_u32;
        let mut selectors = vec![xml.node_source(child)?.selected()?];
        for scope in child
            .children()
            .filter(|node| node.name().eq_ignore_ascii_case("InstanceMetadata"))
        {
            selectors.push(xml.node_source(scope)?.selected()?);
            for marker in scope
                .children()
                .filter(|node| node.name().eq_ignore_ascii_case(COMPONENT))
            {
                count = count
                    .checked_add(1)
                    .ok_or(ExportAccountingError::CounterOverflow)?;
                selectors.push(xml.node_source(marker)?.selected()?);
            }
        }
        Ok(Self { count, selectors })
    }
}

pub(super) struct Candidate {
    pub(super) point: NavigationPoint,
    pub(super) selectors: Vec<SourceUse>,
}

pub(super) struct Survey {
    incomplete: bool,
    rows: HashMap<Guid, Vec<Candidate>>,
}

impl Survey {
    pub(super) fn new(incomplete: bool) -> Self {
        Self {
            incomplete,
            rows: HashMap::new(),
        }
    }

    pub(super) fn inspect(
        &mut self,
        files: &EntXmlFiles<'_, '_>,
        entry: &Entry,
        wanted: &HashMap<Guid, usize>,
        ledger: &mut ExportLedger,
    ) -> Result<(), CatalogError> {
        let mut segments = entry.path().rsplit(['/', '\\']);
        if !segments
            .next()
            .is_some_and(|leaf| leaf.eq_ignore_ascii_case("entitycomponentnavpointmetadata.xml"))
            || !segments.any(|part| part.eq_ignore_ascii_case("metadata"))
        {
            return Ok(());
        }
        let source = EntrySource::inner(
            files.capture,
            files.archive,
            files.outer,
            files.container,
            entry,
        )?
        .dependency();
        let Ok(bytes) = EntryRead::read_verified(
            source.receipt().clone(),
            files.container,
            entry,
            files.cancel,
        )?
        else {
            self.incomplete = true;
            source.record(ledger, Kind::StarmapObjects, SourceDisposition::ReadFailed);
            return Ok(());
        };
        let complete = match EntryXml::parse(&bytes, files.capture)? {
            Ok(xml) if !xml.is_lossy() && xml.root().name().eq_ignore_ascii_case(COMPONENT) => {
                let member = source
                    .receipt()
                    .payload_reference(files.capture)?
                    .into_cell(files.capture.source_uses());
                document::collect(&xml, &member, wanted, &mut self.rows, files.cancel)?
            }
            _ => false,
        };
        if complete {
            source.record(ledger, Kind::StarmapObjects, SourceDisposition::Projected);
        } else {
            self.incomplete = true;
            source.diagnosed(
                ledger,
                Kind::StarmapObjects,
                SourceDisposition::ProjectionFailed,
                EntryDiagnosis::technical(
                    ExportDiagnosticCode::MalformedSource,
                    "CryGUID",
                    COMPONENT,
                ),
            );
        }
        Ok(())
    }

    pub(super) fn link(
        &self,
        request: &EntXmlRequest,
        directory: Option<&SourceUse>,
        repeated: bool,
        sources: &SourceUses,
    ) -> NavigationLink {
        let count = request.markers.count;
        let marker_count = sources.value(
            SourceValue::Present(count),
            &request.markers.selectors,
            request.complete,
        );
        let mut selectors = request.markers.selectors.clone();
        selectors.push(request.selector.clone());
        selectors.extend(directory.cloned());
        let inventory_complete = request.complete && !self.incomplete && directory.is_some();
        let Some(id) = request.guid else {
            return NavigationLink {
                marker_count,
                inventory_complete,
                candidates: sources.value(SourceValue::Invalid, &selectors, false),
                status: sources.value(
                    SourceValue::Present(NavigationStatus::Invalid),
                    &selectors,
                    false,
                ),
            };
        };
        let matches = self.rows.get(&id).map_or(&[][..], Vec::as_slice);
        selectors.extend(
            matches
                .iter()
                .flat_map(|candidate| candidate.selectors.iter().cloned()),
        );
        let status = if repeated || count > 1 || matches.len() > 1 {
            NavigationStatus::Ambiguous
        } else if !inventory_complete {
            NavigationStatus::Incomplete
        } else {
            match (count, matches.first()) {
                (0, None) => NavigationStatus::Undeclared,
                (0, Some(_)) => NavigationStatus::Conflicting,
                (_, None) => NavigationStatus::Missing,
                (_, Some(candidate)) => candidate.point.check(id),
            }
        };
        let candidates = matches
            .iter()
            .map(|candidate| candidate.point.clone())
            .collect();
        // Directory membership cannot certify the identities inside unmatched documents.
        NavigationLink {
            marker_count,
            inventory_complete,
            candidates: sources.value(SourceValue::Present(candidates), &selectors, false),
            status: sources.value(SourceValue::Present(status), &selectors, false),
        }
    }
}
