// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;

use crate::CatalogError;
use crate::catalog_read::original::OriginalFlowFields;
use crate::mission_flow_owner::FlowOwnerKind;
use crate::record_observation::RecordObservation;
use crate::template_field_capture::TemplateFieldCapture;
use crate::template_meanings;
use crate::template_plan::TemplatePlan;
use crate::template_reference_index::TemplateReferences;
use crate::template_source::TemplateSource;
use crate::template_source_members::TemplateMembers;

pub(crate) struct SelectedOwner<'source, T> {
    pub(crate) declarations: T,
    pub(crate) source: TemplateSource<'source>,
    pub(crate) complete: bool,
}

/// The canonical selection and retained arena of one original mission owner.
pub(crate) struct PreparedOwner<'fields, 'scope, 'read, 'source> {
    pub(crate) plan: TemplatePlan<'fields, 'scope, 'read, 'source>,
    pub(crate) members: TemplateMembers<'fields, 'scope, 'read, 'source>,
    pub(crate) references: RefCell<TemplateReferences<'fields, 'scope, 'read, 'source>>,
}

impl<'fields, 'scope, 'read, 'source> PreparedOwner<'fields, 'scope, 'read, 'source> {
    pub(crate) fn read(
        fields: &'fields OriginalFlowFields<'scope, 'read, 'source>,
        capture: &'fields TemplateFieldCapture<'_, 'scope, 'read, 'source>,
        owner: FlowOwnerKind,
    ) -> Result<Self, CatalogError> {
        let mut prepared = Self::prepare(fields, owner)?;
        prepared.members = prepared
            .members
            .with_warning_capture(capture.example_body());
        Ok(prepared)
    }

    /// Shares physical owner selection and arena emission between declarations and definition links.
    pub(crate) fn project<T>(
        fields: &'fields OriginalFlowFields<'scope, 'read, 'source>,
        owner: FlowOwnerKind,
        select: impl FnOnce(&Self) -> Result<T, CatalogError>,
    ) -> Result<SelectedOwner<'source, T>, CatalogError> {
        let capture = if fields.collects_evidence() {
            let input = fields.scope().input();
            let admission = RecordObservation::capture(input, fields.scope().record())?;
            Some(TemplateFieldCapture::new(fields, input, &admission)?)
        } else {
            None
        };
        let mut prepared = Self::prepare(fields, owner)?;
        let declarations = select(&prepared)?;
        let references = prepared.references.get_mut();
        let plan = &prepared.plan.flow;
        let members = &prepared.members;
        let (source, complete) = if let Some(capture) = capture {
            let (source, failure) =
                template_meanings::read(members, plan, references, None, &capture)?;
            (
                source,
                failure.is_none() && members.retained_source_complete(),
            )
        } else {
            (
                template_meanings::read_values(members, plan, references)?,
                false,
            )
        };
        Ok(SelectedOwner {
            declarations,
            source,
            complete,
        })
    }

    fn prepare(
        fields: &'fields OriginalFlowFields<'scope, 'read, 'source>,
        owner: FlowOwnerKind,
    ) -> Result<Self, CatalogError> {
        let mut references = RefCell::new(TemplateReferences::new(fields));
        let plan = TemplatePlan::read(fields, references.get_mut(), owner)?;
        let members = TemplateMembers::new(fields, plan.roots(), owner)?;
        Ok(Self {
            plan,
            members,
            references,
        })
    }
}
