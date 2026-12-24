// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_extraction::{
    CancelToken, DataForge, SourceUseRole, TAG_DATABASE_TYPE, TagBuildEvent, TagTree, Value,
};

use super::{CapturedTags, PathCapture};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_query_session;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValuePart};
use crate::record_header_field::RecordHeaderField;

impl<'context, 'source> CapturedTags<'context, 'source> {
    /// Resolves location operands without retaining dependency reports for unassessed templates.
    pub(crate) fn for_mission_locations(
        forge: &'source DataForge<'source>,
        input: &'context OriginalCatalogInput<'context, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        if input.collects_evidence() {
            return Ok(super::read_context(forge, input, cancel)?.context);
        }
        input.check_forge(forge)?;
        let tree = TagTree::build_observed(
            forge,
            &|| cancel.is_some_and(CancelToken::is_cancelled),
            &mut |event| observe(input, &event, cancel),
        )?
        .ok_or(CatalogError::Cancelled)?;
        Self::finish(
            input,
            tree,
            PathCapture::default(),
            BTreeSet::new(),
            false,
            cancel,
        )
    }
}

pub(super) fn observe<'source>(
    input: &OriginalCatalogInput<'_, 'source>,
    event: &TagBuildEvent<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<(), CatalogError> {
    catalog_query_session::checkpoint(cancel)?;
    match event {
        TagBuildEvent::CanonicalRead {
            record,
            outcome: Ok(tree),
        } => {
            let scope = input.record_scope(record, tree)?;
            if tree.type_name() != TAG_DATABASE_TYPE
                && let Some(value @ Value::Error(_)) = tree.field("tagName")
            {
                OriginalFlowFields::read(&scope, cancel)?
                    .fact(value)?
                    .observe(OriginalValuePart::Value, SourceUseRole::Attempted)?;
            }
        }
        TagBuildEvent::CanonicalRead {
            record,
            outcome: Err(_),
        } => {
            input
                .record_context(record)?
                .observe("", SourceUseRole::Attempted)?;
        }
        TagBuildEvent::MetadataFailed { record, .. } => {
            input
                .record_context(record)?
                .observe_header(RecordHeaderField::SourceType, SourceUseRole::Attempted)?;
        }
        TagBuildEvent::Cancelled => return Err(CatalogError::Cancelled),
        TagBuildEvent::Projected { .. }
        | TagBuildEvent::DuplicateSkipped { .. }
        | TagBuildEvent::PathChosen { .. }
        | TagBuildEvent::RelationSkipped { .. } => {}
    }
    Ok(())
}
