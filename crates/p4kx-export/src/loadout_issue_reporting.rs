// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{Entities, EntityNode, LoadoutError, Target, Unresolved};
use p4kx_extraction::{Archive, SourcedValue};

use super::ledger::{AttachmentValues, Capture, MissingVehicleSource};
use crate::CatalogError;
use crate::contract_loadout::EntityKind;
use crate::guid_text::CatalogGuid;

#[derive(Clone, Copy)]
pub(crate) enum LoadoutIssueReporting {
    Strict,
    Reduced { class_headers_complete: bool },
}

#[derive(Debug)]
pub(crate) struct ReportableLoadoutIssues {
    pub(crate) missing_vehicle: Option<MissingVehicleSource>,
}

pub(crate) struct ReducedIssueCollector<'source> {
    entities: &'source Entities<'source>,
    class_headers_complete: bool,
    has_unreportable_issue: bool,
}

impl<'source> ReducedIssueCollector<'source> {
    pub(crate) const fn for_reporting(
        entities: &'source Entities<'source>,
        reporting: LoadoutIssueReporting,
    ) -> Option<Self> {
        match reporting {
            LoadoutIssueReporting::Strict => None,
            LoadoutIssueReporting::Reduced {
                class_headers_complete,
            } => Some(Self {
                entities,
                class_headers_complete,
                has_unreportable_issue: false,
            }),
        }
    }

    pub(crate) fn observe_child(&mut self, child: &EntityNode) {
        self.has_unreportable_issue |= !child.issues().is_empty();
    }

    pub(crate) fn observe_attachment(
        &mut self,
        attachment: &Unresolved,
        values: &AttachmentValues,
    ) {
        self.has_unreportable_issue |= !self.reportable_attachment(attachment, values);
    }

    pub(crate) fn finish(
        &mut self,
        root: EntityKind,
        node: &EntityNode,
        archive: &Archive,
        capture: &Capture<'_>,
    ) -> Result<Option<ReportableLoadoutIssues>, CatalogError> {
        if std::mem::take(&mut self.has_unreportable_issue) {
            return Ok(None);
        }
        let missing_vehicle = match node.issues() {
            [] => None,
            // The ledger verifies the request and all NotFound attempts, including XML includes.
            issues if root == EntityKind::Item && issues.iter().all(missing_xml) => None,
            [LoadoutError::MissingVehicleImplementation { path }] if root == EntityKind::Ship => {
                let Some(source) = capture.missing_vehicle_port_source(node, path, archive)? else {
                    return Ok(None);
                };
                Some(source)
            }
            _ => return Ok(None),
        };
        Ok(Some(ReportableLoadoutIssues { missing_vehicle }))
    }

    fn reportable_attachment(&self, attachment: &Unresolved, values: &AttachmentValues) -> bool {
        match (attachment.error(), attachment.target()) {
            (LoadoutError::UnknownClass { name }, Target::ClassName(target)) => {
                self.class_headers_complete
                    && name == target
                    && retained(&values.class_name, target)
            }
            (
                LoadoutError::DanglingReference { guid } | LoadoutError::Cycle { guid },
                Target::Reference(target),
            ) => guid.guid() == *target && retained(&values.guid, &CatalogGuid(*target)),
            (LoadoutError::Cycle { guid }, Target::ClassName(target)) => {
                self.class_headers_complete
                    && retained(&values.class_name, target)
                    && matches!(
                        self.entities.named_class_candidates(target),
                        [candidate] if candidate.guid() == guid.guid()
                    )
            }
            _ => false,
        }
    }
}

fn missing_xml(issue: &LoadoutError) -> bool {
    matches!(issue, LoadoutError::MissingXmlLoadout { path } if !path.value().is_empty())
}

fn retained<T: PartialEq>(source: &SourcedValue<T>, expected: &T) -> bool {
    source.value() == Some(expected) && source.origin().source_set_complete()
}
