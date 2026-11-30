// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{Attachment, EntityNode, Target, Unresolved};
use p4kx_extraction::{SourceScope, SourceUse, SourceUseRole, SourceValue, SourcedValue};

use super::Capture;
use crate::catalog_read::original::OriginalDatum;
use crate::guid_text::CatalogGuid;
use crate::record_header_field::RecordHeaderField;
use crate::{CatalogError, ExportAccountingError};

pub(crate) struct AttachmentValues {
    pub(crate) guid: SourcedValue<CatalogGuid>,
    pub(crate) class_name: SourcedValue<String>,
}

#[derive(Clone, Copy)]
enum AttachmentContext {
    CatalogPort,
    StandalonePlacement,
}

impl Capture<'_> {
    pub(super) fn standalone_attachment_values(
        &self,
        attachment: &Attachment,
    ) -> Result<AttachmentValues, CatalogError> {
        match attachment {
            Attachment::Entity(child) => {
                self.read_attached_values(child, AttachmentContext::StandalonePlacement)
            }
            Attachment::Unresolved(target) => self
                .read_unresolved_attachment_values(target, AttachmentContext::StandalonePlacement),
            Attachment::Empty => Err(ExportAccountingError::ConflictingSourceDatum.into()),
        }
    }

    pub(crate) fn attached_values(
        &self,
        child: &EntityNode,
    ) -> Result<AttachmentValues, CatalogError> {
        self.read_attached_values(child, AttachmentContext::CatalogPort)
    }

    fn read_attached_values(
        &self,
        child: &EntityNode,
        context: AttachmentContext,
    ) -> Result<AttachmentValues, CatalogError> {
        let guid = child.guid();
        let sources = &self.name_sources;
        let Some(input) = self.input else {
            return Ok(AttachmentValues {
                guid: sources.value(SourceValue::Present(CatalogGuid(guid)), &[], false),
                class_name: sources.value(
                    SourceValue::Present(child.class_name().to_owned()),
                    &[],
                    false,
                ),
            });
        };
        let target = child
            .attachment_target()
            .map(|selection| self.retained_target(guid, selection))
            .transpose()?
            .flatten();
        let (uses, complete) = target
            .as_ref()
            .map_or((&[][..], false), OriginalDatum::contributions);
        let mut name_uses = if matches!(context, AttachmentContext::StandalonePlacement)
            && child
                .attachment_target()
                .is_some_and(|target| target.selection().is_some())
        {
            reference_selectors(&input.origins().dataforge, uses)?
        } else {
            uses.iter()
                .filter(|used| used.role() == SourceUseRole::Selector)
                .cloned()
                .collect()
        };
        if let Some(record) = child.record_index() {
            name_uses.push(input.origins().dataforge.at(
                RecordHeaderField::RecordName.location(record),
                SourceUseRole::Conversion,
            )?);
        }
        let class_name = sources.value(
            SourceValue::Present(child.class_name().to_owned()),
            &name_uses,
            complete && child.record_index().is_some(),
        );
        let guid = match target {
            Some(target) => target.map(CatalogGuid)?.into_cell(sources),
            None => sources.value(SourceValue::Present(CatalogGuid(guid)), &[], false),
        };
        Ok(AttachmentValues { guid, class_name })
    }

    pub(crate) fn unresolved_attachment_values(
        &self,
        unresolved: &Unresolved,
    ) -> Result<AttachmentValues, CatalogError> {
        self.read_unresolved_attachment_values(unresolved, AttachmentContext::CatalogPort)
    }

    fn read_unresolved_attachment_values(
        &self,
        unresolved: &Unresolved,
        context: AttachmentContext,
    ) -> Result<AttachmentValues, CatalogError> {
        let sources = &self.name_sources;
        let standalone = matches!(context, AttachmentContext::StandalonePlacement);
        let (guid, class_name) = match unresolved.target() {
            Target::Reference(guid) => {
                let mut selectors = Vec::new();
                let value = match self.input.zip(unresolved.reference_selection()) {
                    Some((input, selection)) => {
                        let receipt = self.lock()?.references.get(selection, *guid)?;
                        let original = receipt.retained_for(input)?;
                        if standalone {
                            selectors = reference_selectors(
                                &input.origins().dataforge,
                                original.contributions().0,
                            )?;
                        }
                        original.map(CatalogGuid)?.into_cell(sources)
                    }
                    None => sources.value(SourceValue::Present(CatalogGuid(*guid)), &[], false),
                };
                (value, sources.value(SourceValue::Absent, &selectors, false))
            }
            Target::ClassName(name) => {
                let mut selectors = Vec::new();
                let value = match (self.input, unresolved.class_selection()) {
                    (Some(_), Some((selection, usage))) => {
                        let original = self.unresolved_class_datum(selection, name, usage)?;
                        if standalone {
                            selectors.extend(
                                original
                                    .contributions()
                                    .0
                                    .iter()
                                    .filter(|used| {
                                        matches!(
                                            used.role(),
                                            SourceUseRole::Selector | SourceUseRole::Attempted
                                        )
                                    })
                                    .cloned(),
                            );
                        }
                        original.into_cell(sources)
                    }
                    _ => sources.value(SourceValue::Present(name.clone()), &[], false),
                };
                (sources.value(SourceValue::Absent, &selectors, false), value)
            }
            Target::Unreadable => (
                sources.value(SourceValue::Unreadable, &[], false),
                sources.value(SourceValue::Unreadable, &[], false),
            ),
        };
        Ok(AttachmentValues { guid, class_name })
    }
}

pub(super) fn reference_selectors(
    dataforge: &SourceScope,
    uses: &[SourceUse],
) -> Result<Vec<SourceUse>, CatalogError> {
    let mut selectors = Vec::new();
    for used in uses {
        match used.role() {
            SourceUseRole::Selector | SourceUseRole::Attempted => selectors.push(used.clone()),
            SourceUseRole::Payload => {
                selectors.push(dataforge.at_observed_location(used, SourceUseRole::Selector)?);
            }
            _ => {}
        }
    }
    Ok(selectors)
}
