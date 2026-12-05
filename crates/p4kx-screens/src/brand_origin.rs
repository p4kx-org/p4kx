// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    FieldOrigin, SourceEvidenceError, SourceLocation, SourceScope, SourceUse, SourceUseRole,
    SourceUses,
};

use crate::brand_diagnostic::BrandStyleDiagnostic;

/// Sources of one brand style diagnostic in the render report.
#[derive(Debug)]
#[non_exhaustive]
pub struct BrandStyleOrigin {
    /// Physical canvas identity from the Record header.
    pub canvas: FieldOrigin,
    /// Original group or reference field at its stored slot.
    pub reference: FieldOrigin,
    /// Known inputs to reference resolution and brand selection.
    pub decision: FieldOrigin,
}

impl BrandStyleOrigin {
    pub(crate) fn capture(
        issue: &BrandStyleDiagnostic,
        scope: &SourceScope,
        registry: &SourceUses,
        dataforge: &SourceUse,
    ) -> Result<Self, SourceEvidenceError> {
        let canvas = scope.at(
            SourceLocation::Subresource {
                namespace: "dataforgeRecordHeader".into(),
                indices: vec![u64::from(issue.record_index)],
                field: "guid".into(),
            },
            SourceUseRole::Selector,
        )?;
        let reference = scope.at(
            SourceLocation::DataForge {
                record_index: issue.record_index,
                field: issue.field_path(),
            },
            SourceUseRole::Selector,
        )?;
        Ok(Self {
            canvas: registry.origin(std::slice::from_ref(&canvas), true),
            reference: registry.origin(std::slice::from_ref(&reference), true),
            decision: registry.origin(&[canvas, reference, dataforge.clone()], false),
        })
    }
}
