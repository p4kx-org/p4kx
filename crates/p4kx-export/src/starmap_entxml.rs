// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};

use p4kx_extraction::{
    Archive, CancelToken, Entry, Guid, SourceUse, SourceUseRole, SourceUses, SourceValue,
    SourcedValue,
};
use schemars::JsonSchema;
use serde::Serialize;

use super::companion_inputs::{self, Directory};
use crate::catalog_read::original::{
    EntryCapture, EntryDiagnosis, EntryRead, EntryXml, PhysicalEntryRef,
};
use crate::entry_source::EntrySource;
use crate::export_diagnostic::ExportDiagnosticCode;
use crate::export_ledger::{ExportLedger, SourceDisposition};
use crate::schema_fields::every_field_required;
use crate::starmap_xml::{Node, Root, attribute};
use crate::{CatalogError, Kind};

#[path = "starmap_entxml_document.rs"]
mod document;
pub use document::{AreaEntity, EntXmlDocument, HarvestableComponent};
use document::{ENTITY, ENTITY_GUID, parse_guid};

#[path = "starmap_nav_point.rs"]
mod navigation;
pub use navigation::{NavigationLink, NavigationPoint, NavigationStatus};

const CHILD_GUID: &str = "guid";

pub(super) fn child_guid(child: Root<'_>) -> Option<Guid> {
    attribute(child, CHILD_GUID).and_then(parse_guid)
}

/// Results of the same-container entity lookup for this original Child.
#[derive(Clone, Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct EntXmlLink {
    candidates: SourcedValue<Vec<EntXmlCandidate>>,
    inventory_complete: bool,
    selected: SourcedValue<PhysicalEntryRef>,
}

impl EntXmlLink {
    /// Returns matched entity candidates in directory order.
    #[must_use]
    pub const fn candidates(&self) -> &SourcedValue<Vec<EntXmlCandidate>> {
        &self.candidates
    }

    /// Reports whether the same-container lookup completed.
    #[must_use]
    pub const fn inventory_complete(&self) -> bool {
        self.inventory_complete
    }

    /// Returns the uniquely selected physical member.
    #[must_use]
    pub const fn selected(&self) -> &SourcedValue<PhysicalEntryRef> {
        &self.selected
    }
}

/// One physical member that contains the requested entity declaration.
#[derive(Clone, Debug, Serialize, JsonSchema)]
#[schemars(transform = every_field_required)]
pub struct EntXmlCandidate {
    entry: SourcedValue<PhysicalEntryRef>,
    document: SourcedValue<EntXmlDocument>,
}

impl EntXmlCandidate {
    /// Returns the physical member identity.
    #[must_use]
    pub const fn entry(&self) -> &SourcedValue<PhysicalEntryRef> {
        &self.entry
    }

    /// Returns the authored entity document.
    #[must_use]
    pub const fn document(&self) -> &SourcedValue<EntXmlDocument> {
        &self.document
    }
}
/// The original Child selector and the identity bucket it may select.
#[derive(Clone, Debug)]
pub(crate) struct EntXmlRequest {
    guid: Option<Guid>,
    selector: Option<SourceUse>,
    markers: navigation::Markers,
    complete: bool,
}

impl EntXmlRequest {
    pub(crate) fn capture(
        xml: &EntryXml<'_, '_, '_>,
        child: Root<'_>,
        guid: Option<Guid>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            markers: navigation::Markers::read(xml, child)?,
            guid: guid.filter(|guid| *guid != Guid::default()),
            selector: companion_inputs::attribute(xml, child, CHILD_GUID, SourceUseRole::Selector)?,
            complete: !xml.is_lossy(),
        })
    }

    pub(crate) const fn guid(&self) -> Option<Guid> {
        self.guid
    }
}

struct Candidate {
    row: EntXmlCandidate,
    root_selector: Option<SourceUse>,
}

/// Members of one original physical container, with only requested identities retained.
pub(crate) struct EntXmlIndex {
    complete: bool,
    selected: HashMap<Guid, Vec<Candidate>>,
    surveyed_paths: Option<Directory>,
    navigation: navigation::Survey,
    repeated: HashSet<Guid>,
}

pub(crate) struct EntXmlFiles<'a, 'input> {
    pub(crate) archive: &'a Archive,
    pub(crate) outer: &'a Entry,
    pub(crate) container: &'a Archive,
    pub(crate) capture: &'a EntryCapture<'input>,
    pub(crate) cancel: Option<&'a CancelToken>,
}

impl EntXmlFiles<'_, '_> {
    pub(crate) fn scan(
        &self,
        wanted: &HashMap<Guid, usize>,
        truncated: bool,
        descriptor: &EntryXml<'_, '_, '_>,
        ledger: &mut ExportLedger,
    ) -> Result<EntXmlIndex, CatalogError> {
        let mut index = EntXmlIndex {
            complete: true,
            selected: HashMap::new(),
            surveyed_paths: None,
            navigation: navigation::Survey::new(truncated),
            repeated: wanted
                .iter()
                .filter_map(|(&id, &count)| (count > 1).then_some(id))
                .collect(),
        };
        if wanted.is_empty() {
            return Ok(index);
        }
        index.surveyed_paths = Some(Directory::bind(
            self.archive,
            self.outer,
            self.container,
            self.capture,
            descriptor,
        )?);
        for entry in self.container.entries() {
            if self.cancel.is_some_and(CancelToken::is_cancelled) {
                return Err(CatalogError::Cancelled);
            }
            if selected_entry(entry.path()) {
                index.complete &= self.read_member(entry, wanted, &mut index.selected, ledger)?;
            } else {
                index.navigation.inspect(self, entry, wanted, ledger)?;
            }
        }
        Ok(index)
    }

    fn dependency(&self, entry: &Entry) -> Result<EntrySource, CatalogError> {
        Ok(EntrySource::inner(
            self.capture,
            self.archive,
            self.outer,
            self.container,
            entry,
        )?
        .dependency())
    }

    fn read_member(
        &self,
        entry: &Entry,
        wanted: &HashMap<Guid, usize>,
        selected: &mut HashMap<Guid, Vec<Candidate>>,
        ledger: &mut ExportLedger,
    ) -> Result<bool, CatalogError> {
        let source = self.dependency(entry)?;
        let Ok(bytes) =
            EntryRead::read_verified(source.receipt().clone(), self.container, entry, self.cancel)?
        else {
            source.record(ledger, Kind::StarmapObjects, SourceDisposition::ReadFailed);
            return Ok(false);
        };
        let Ok(xml) = EntryXml::parse(&bytes, self.capture)? else {
            return Ok(failed_projection(
                ledger,
                source,
                ExportDiagnosticCode::MalformedSource,
            ));
        };
        if xml.is_lossy() || xml.root().name() != ENTITY {
            return Ok(failed_projection(
                ledger,
                source,
                ExportDiagnosticCode::UnsupportedValue,
            ));
        }
        let Some(guid) = entity_guid(xml.root()) else {
            return Ok(failed_projection(
                ledger,
                source,
                ExportDiagnosticCode::MalformedSource,
            ));
        };
        if wanted.contains_key(&guid) {
            let (document, root_selector) = EntXmlDocument::project(&xml)?;
            let reference = source
                .receipt()
                .payload_reference(self.capture)?
                .into_cell(self.capture.source_uses());
            selected.entry(guid).or_default().push(Candidate {
                row: EntXmlCandidate {
                    entry: reference,
                    document: self.capture.source_uses().value(
                        SourceValue::Present(document),
                        root_selector.as_slice(),
                        true,
                    ),
                },
                root_selector,
            });
        }
        source.record(ledger, Kind::StarmapObjects, SourceDisposition::Projected);
        Ok(true)
    }
}

fn entity_guid(root: Root<'_>) -> Option<Guid> {
    let mut ids = root
        .attributes()
        .filter(|(name, _)| name.eq_ignore_ascii_case(ENTITY_GUID));
    let (_, raw) = ids.next()?;
    parse_guid(raw).filter(|_| ids.next().is_none())
}

fn failed_projection(
    ledger: &mut ExportLedger,
    source: EntrySource,
    code: ExportDiagnosticCode,
) -> bool {
    source.diagnosed(
        ledger,
        Kind::StarmapObjects,
        SourceDisposition::ProjectionFailed,
        EntryDiagnosis::technical(code, ENTITY_GUID, ENTITY),
    );
    false
}

impl EntXmlIndex {
    pub(crate) fn navigation(
        &self,
        request: &EntXmlRequest,
        sources: &SourceUses,
    ) -> NavigationLink {
        let repeated = request.guid.is_some_and(|id| self.repeated.contains(&id));
        self.navigation
            .link(request, self.surveyed_paths.as_ref(), repeated, sources)
    }

    pub(crate) fn project(&self, request: &EntXmlRequest, sources: &SourceUses) -> EntXmlLink {
        let uses = request.selector.as_slice();
        let Some(guid) = request.guid else {
            return EntXmlLink {
                candidates: sources.value(SourceValue::Invalid, uses, request.complete),
                inventory_complete: false,
                selected: sources.value(SourceValue::Invalid, uses, request.complete),
            };
        };
        let matches = self.selected.get(&guid).map_or(&[][..], Vec::as_slice);
        let mut candidate_uses = uses.to_vec();
        candidate_uses.extend(
            self.surveyed_paths
                .as_ref()
                .and_then(|survey| survey.proof.clone()),
        );
        candidate_uses.extend(
            matches
                .iter()
                .filter_map(|candidate| candidate.root_selector.clone()),
        );
        let candidate_refs = matches
            .iter()
            .map(|candidate| candidate.row.clone())
            .collect();
        let exact_set = self.complete && request.complete;
        // Directory paths do not prove the contents of unmatched members.
        let candidates =
            sources.value(SourceValue::Present(candidate_refs), &candidate_uses, false);
        let selected = match matches {
            [candidate] if exact_set => sources.value(
                candidate
                    .row
                    .entry
                    .value()
                    .cloned()
                    .map_or(SourceValue::Invalid, SourceValue::Present),
                &candidate_uses,
                false,
            ),
            [] if exact_set => sources.value(SourceValue::Absent, &candidate_uses, false),
            [_, _, ..] => sources.value(SourceValue::Invalid, &candidate_uses, false),
            _ => sources.value(SourceValue::Unreadable, &candidate_uses, false),
        };
        EntXmlLink {
            candidates,
            inventory_complete: exact_set,
            selected,
        }
    }
}

fn selected_entry(path: &str) -> bool {
    let mut segments = path.rsplit(['/', '\\']);
    let Some(leaf) = segments.next() else {
        return false;
    };
    leaf.rsplit_once('.')
        .is_some_and(|(_, suffix)| suffix.eq_ignore_ascii_case("entxml"))
        && segments.any(|segment| segment.eq_ignore_ascii_case("entdata"))
}
