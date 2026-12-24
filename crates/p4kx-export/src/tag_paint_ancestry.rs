// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_assembly::PaintTagAncestry;
use p4kx_extraction::{
    FieldOrigin, SourceEvidenceError, SourceLocation, SourceUse, SourceUseRole, SourceUses, Tag,
    TagPathEdgeKind,
};

use super::CapturedTags;
use crate::CatalogError;
use crate::export_ledger::ExportAccountingError;
use crate::record_header_field::RecordHeaderField;

#[cfg(test)]
#[path = "tag_paint_ancestry_tests.rs"]
mod tests;

/// One selected position and its operands in the admitted Tag arena.
struct SelectedTag<'capture> {
    qualification: &'capture [SourceUse],
    record_index: u32,
    name: Option<&'capture SourceUse>,
    incoming: Option<&'capture SourceUse>,
}

impl CapturedTags<'_, '_> {
    pub(crate) const fn paint_source_uses(&self) -> &SourceUses {
        &self.input.origins().uses
    }

    /// Materializes the selected positive tag segments from their original retained uses.
    pub(crate) fn paint_ancestry_origin(
        &self,
        ancestries: &[PaintTagAncestry<'_>],
    ) -> Result<FieldOrigin, CatalogError> {
        let mut selected = BTreeMap::new();
        for ancestry in ancestries {
            self.select_ancestry(ancestry, &mut selected)?;
        }
        let mut uses = Vec::new();
        let mut complete = true;
        for tag in selected.into_values() {
            tag.append_to(&mut uses, &mut complete);
        }
        Ok(self.receipts()?.uses.origin(&uses, complete))
    }

    fn select_ancestry<'capture>(
        &'capture self,
        ancestry: &PaintTagAncestry<'_>,
        selected: &mut BTreeMap<usize, SelectedTag<'capture>>,
    ) -> Result<(), CatalogError> {
        let offered = ancestry.offered();
        let required = ancestry.required();
        for endpoint in [offered, required] {
            if self.tree().at(endpoint.position()) != Some(endpoint) {
                return Err(SourceEvidenceError::ForeignEvidence.into());
            }
        }
        if offered == required || !offered.is_within(&required) {
            return Err(ExportAccountingError::ConflictingTagTrace.into());
        }
        for tag in ancestry.tags() {
            let node = self
                .receipts()?
                .get(tag.position())
                .filter(|node| {
                    Some(node.record_index) == tag.record_index() && node.guid == tag.guid()
                })
                .ok_or(ExportAccountingError::ConflictingTagTrace)?;
            let receipt = selected
                .entry(tag.position())
                .or_insert_with(|| SelectedTag {
                    qualification: node.qualification(),
                    record_index: node.record_index,
                    name: None,
                    incoming: None,
                });
            if tag == offered || tag == required {
                receipt.name = Some(node.name_input());
            }
            if tag != required && receipt.incoming.is_none() {
                let parent = tag
                    .parent()
                    .ok_or(ExportAccountingError::ConflictingTagTrace)?;
                if node.parent.as_ref().map(|edge| edge.position as usize)
                    != Some(parent.position())
                {
                    return Err(ExportAccountingError::ConflictingTagTrace.into());
                }
                receipt.incoming = Some(incoming_qualification(tag, parent, node.qualification())?);
            }
        }
        Ok(())
    }
}

impl SelectedTag<'_> {
    fn append_to(&self, uses: &mut Vec<SourceUse>, complete: &mut bool) {
        uses.extend(
            self.qualification
                .iter()
                .filter(|used| {
                    matches!(used.description().location(),
                SourceLocation::Subresource { namespace, indices, .. }
                    if namespace == RecordHeaderField::NAMESPACE
                        && indices.as_slice() == [u64::from(self.record_index)])
                })
                .cloned(),
        );
        uses.extend(self.incoming.cloned());
        if let Some(name) = self.name {
            *complete &= name.role() != SourceUseRole::Attempted;
            uses.push(name.clone());
        }
    }
}

fn incoming_qualification<'capture>(
    child: Tag<'_>,
    parent: Tag<'_>,
    uses: &'capture [SourceUse],
) -> Result<&'capture SourceUse, ExportAccountingError> {
    let (parent, ordinal) = parent
        .record_index()
        .zip(child.parent_child_ordinal())
        .ok_or(ExportAccountingError::ConflictingTagTrace)?;
    let field = format!("{}[{ordinal}]", TagPathEdgeKind::Child.field());
    uses.iter()
        .find(|used| {
            used.role() == SourceUseRole::Selector
                && matches!(used.description().location(),
                SourceLocation::DataForge { record_index, field: observed }
                    if *record_index == parent && observed == &field)
        })
        .ok_or(ExportAccountingError::ConflictingTagTrace)
}
