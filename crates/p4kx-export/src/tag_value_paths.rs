// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Keeps unreadable path segments distinct from missing Tag references.

use std::collections::BTreeSet;

use p4kx_extraction::{
    CancelToken, Record, RecordTree, SourceUseRole, TAG_DATABASE_TYPE, TagBuildEvent,
    TagPathEdgeKind, Value,
};

use super::{Capture, DependencyCapture};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValuePart, TagRelationReceipts};
use crate::record_observation::RecordObservation;
use crate::template_field_capture::TemplateFieldCapture;
use crate::{CatalogError, CatalogReadFailure};

#[derive(Default)]
pub(super) struct TagValues {
    unreadable_names: BTreeSet<u32>,
    pub(super) unreadable: BTreeSet<usize>,
}

impl<'source> Capture<'_, 'source, '_> {
    pub(super) fn value_event(
        &mut self,
        event: &TagBuildEvent<'_, 'source>,
        dependencies: &[Option<&mut DependencyCapture<'_, 'source>>],
    ) -> Result<bool, CatalogError> {
        if self.input.collects_evidence() {
            return Ok(false);
        }
        let diagnose_relations = dependencies.iter().any(Option::is_some);
        match event {
            TagBuildEvent::CanonicalRead {
                record,
                outcome: Ok(tree),
            } => {
                let relations = diagnose_relations.then_some(&mut self.relations);
                self.values
                    .read(self.input, record, tree, relations, self.cancel)?;
            }
            TagBuildEvent::CanonicalRead {
                record,
                outcome: Err(error),
            }
            | TagBuildEvent::MetadataFailed { record, error } => {
                super::location::observe(self.input, event, self.cancel)?;
                if diagnose_relations || self.rows.is_some() {
                    return Ok(false);
                }
                self.failures.push(CatalogReadFailure::of(record, *error));
            }
            TagBuildEvent::PathChosen {
                record,
                position,
                parent_position,
                ..
            } => {
                self.values
                    .chosen(record.index(), *position, *parent_position);
            }
            TagBuildEvent::Projected { .. } | TagBuildEvent::DuplicateSkipped { .. } => {}
            TagBuildEvent::RelationSkipped { .. } => return Ok(!diagnose_relations),
            _ => return Ok(false),
        }
        Ok(true)
    }
}

impl TagValues {
    fn read<'source>(
        &mut self,
        input: &OriginalCatalogInput<'_, 'source>,
        record: &Record<'source>,
        tree: &RecordTree<'source>,
        relations: Option<&mut TagRelationReceipts>,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        let scope = input.record_scope(record, tree)?;
        let database = tree.type_name() == TAG_DATABASE_TYPE;
        let edge = if database {
            TagPathEdgeKind::Root
        } else {
            TagPathEdgeKind::Child
        };
        let relations = relations.filter(
            |_| matches!(tree.field(edge.field()),Some(Value::Array(items)) if !items.is_empty()),
        );
        let failed_name = tree
            .field("tagName")
            .filter(|value| !database && matches!(value, Value::Error(_)));
        if failed_name.is_none() && relations.is_none() {
            return Ok(());
        }
        let fields = OriginalFlowFields::read(&scope, cancel)?;
        if let Some(value) = failed_name {
            fields
                .fact(value)?
                .observe(OriginalValuePart::Value, SourceUseRole::Attempted)?;
            self.unreadable_names.insert(record.index());
        }
        if let Some(relations) = relations {
            let admission = RecordObservation::capture(input, record)?;
            let capture = TemplateFieldCapture::new(&fields, input, &admission)?;
            relations.capture(edge, tree, &fields, capture.example_body())?;
        }
        Ok(())
    }

    fn chosen(&mut self, record: u32, position: u32, parent: Option<u32>) {
        if self.unreadable_names.contains(&record)
            || parent.is_some_and(|parent| self.unreadable.contains(&(parent as usize)))
        {
            self.unreadable.insert(position as usize);
        }
    }
}
