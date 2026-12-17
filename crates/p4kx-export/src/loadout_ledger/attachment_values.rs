// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{Attachment, EntityNode, LoadoutError, Target, Unresolved};
use p4kx_extraction::{
    FieldOrigin, SourceScope, SourceUse, SourceUseRole, SourceValue, SourcedValue,
};

use super::Capture;
use crate::catalog_read::original::OriginalDatum;
use crate::contract_loadout::AuthoredTarget;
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
    pub(crate) fn authored_target(
        &self,
        attachment: &Attachment,
    ) -> Result<Option<AuthoredTarget>, CatalogError> {
        let reference = |guid| AuthoredTarget::Reference {
            ambiguous: self
                .input
                .is_some_and(|input| input.forge().records_by_guid(guid).nth(1).is_some()),
        };
        Ok(match attachment {
            Attachment::Empty => None,
            Attachment::Unresolved(unresolved) => match unresolved.target() {
                Target::Reference(guid) => Some(reference(*guid)),
                Target::ClassName(_) => Some(AuthoredTarget::Class {
                    spelling: None,
                    ambiguous: matches!(unresolved.error(), LoadoutError::AmbiguousClass { .. }),
                }),
                Target::Unreadable => None,
            },
            Attachment::Entity(child) => {
                let Some(target) = child.attachment_target() else {
                    return Ok(None);
                };
                if let Some(class) = target.class_selection() {
                    let state = self.lock()?;
                    let name = state.classes.name(class)?.value();
                    let spelling = (name != child.class_name()).then(|| name.into());
                    drop(state);
                    Some(AuthoredTarget::Class {
                        spelling,
                        ambiguous: child
                            .issues()
                            .iter()
                            .any(|issue| matches!(issue, LoadoutError::AmbiguousClass { .. })),
                    })
                } else {
                    target.selection().map(|_| reference(target.guid()))
                }
            }
        })
    }

    pub(super) fn standalone_attachment_values(
        &self,
        attachment: &Attachment,
    ) -> Result<AttachmentValues, CatalogError> {
        match attachment {
            Attachment::Entity(child) => {
                let target = self.attached_target(child)?;
                self.read_attached_values(child, AttachmentContext::StandalonePlacement, target)
            }
            Attachment::Unresolved(target) => self
                .read_unresolved_attachment_values(target, AttachmentContext::StandalonePlacement)
                .map(|(values, _)| values),
            Attachment::Empty => Err(ExportAccountingError::ConflictingSourceDatum.into()),
        }
    }

    pub(crate) fn attached_values(
        &self,
        child: &EntityNode,
        target: Option<OriginalDatum<CatalogGuid>>,
    ) -> Result<AttachmentValues, CatalogError> {
        self.read_attached_values(child, AttachmentContext::CatalogPort, target)
    }

    fn read_attached_values(
        &self,
        child: &EntityNode,
        context: AttachmentContext,
        target: Option<OriginalDatum<CatalogGuid>>,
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
        let guid = target.map_or_else(
            || sources.value(SourceValue::Present(CatalogGuid(guid)), &[], false),
            |target| target.into_cell(sources),
        );
        Ok(AttachmentValues { guid, class_name })
    }

    pub(crate) fn unresolved_attachment_values(
        &self,
        unresolved: &Unresolved,
    ) -> Result<(AttachmentValues, Option<FieldOrigin>), CatalogError> {
        self.read_unresolved_attachment_values(unresolved, AttachmentContext::CatalogPort)
    }

    fn read_unresolved_attachment_values(
        &self,
        unresolved: &Unresolved,
        context: AttachmentContext,
    ) -> Result<(AttachmentValues, Option<FieldOrigin>), CatalogError> {
        let sources = &self.name_sources;
        let standalone = matches!(context, AttachmentContext::StandalonePlacement);
        let catalog_docking = !standalone && self.catalog_docking;
        let mut selectors = Vec::new();
        let (guid, class_name) = match unresolved.target() {
            Target::Reference(guid) => {
                let value = match self.input.zip(unresolved.reference_selection()) {
                    Some((input, selection)) => {
                        let receipt = self.lock()?.references.get(selection, *guid)?;
                        let original = receipt.retained_for(input)?;
                        if standalone || catalog_docking {
                            selectors = reference_selectors(
                                &input.origins().dataforge,
                                original.contributions().0,
                            )?;
                        }
                        original.map(CatalogGuid)?.into_cell(sources)
                    }
                    None => sources.value(SourceValue::Present(CatalogGuid(*guid)), &[], false),
                };
                let selection = if standalone {
                    selectors.as_slice()
                } else {
                    &[]
                };
                (value, sources.value(SourceValue::Absent, selection, false))
            }
            Target::ClassName(name) => {
                let value = match (self.input, unresolved.class_selection()) {
                    (Some(_), Some((selection, usage))) => {
                        let original = self.unresolved_class_datum(selection, name, usage)?;
                        if standalone || catalog_docking {
                            selectors = class_selectors(original.contributions().0);
                        }
                        original.into_cell(sources)
                    }
                    _ => sources.value(SourceValue::Present(name.clone()), &[], false),
                };
                let selection = if standalone {
                    selectors.as_slice()
                } else {
                    &[]
                };
                (sources.value(SourceValue::Absent, selection, false), value)
            }
            Target::Unreadable => (
                sources.value(SourceValue::Unreadable, &[], false),
                sources.value(SourceValue::Unreadable, &[], false),
            ),
        };
        let docking_origin = catalog_docking.then(|| sources.origin(&selectors, false));
        Ok((AttachmentValues { guid, class_name }, docking_origin))
    }
}

pub(super) fn class_selectors(uses: &[SourceUse]) -> Vec<SourceUse> {
    uses.iter()
        .filter(|used| {
            matches!(
                used.role(),
                SourceUseRole::Selector | SourceUseRole::Attempted
            )
        })
        .cloned()
        .collect()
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
