// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, RecordTree};

use crate::catalog_projection::CatalogProjection;
use crate::export_diagnostic::ExportSourceRole;
use crate::export_field_walk;
use crate::record_observation::RecordObservation;
use crate::source_fields::FieldError;
use crate::{CatalogError, Kind};

pub(crate) struct ScopedSourceRead<T> {
    pub(crate) value: T,
    pub(crate) notes: Vec<FieldError>,
    pub(crate) selection_complete: bool,
}

impl<T> ScopedSourceRead<T> {
    pub(crate) const fn new(value: T, notes: Vec<FieldError>, selection_complete: bool) -> Self {
        Self {
            value,
            notes,
            selection_complete,
        }
    }

    pub(crate) fn selected<'source>(
        value: T,
        notes: Vec<FieldError>,
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        kind: Kind,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        let input = projection.original();
        let complete = input.collects_evidence()
            && export_field_walk::inspect_observed(
                Some(input),
                tree,
                admission,
                Some(kind),
                ExportSourceRole::Selected,
                cancel,
            )?
            .field_projection_complete(0, 0);
        Ok(Self::new(value, notes, complete))
    }

    pub(crate) fn blocks_projection(&self) -> bool {
        !self.selection_complete || self.has_blocking_notes()
    }

    pub(crate) fn has_blocking_notes(&self) -> bool {
        self.notes
            .iter()
            .any(|note| note.description().issue.blocks_projection())
    }

    pub(crate) fn map<U>(self, convert: impl FnOnce(T) -> U) -> ScopedSourceRead<U> {
        ScopedSourceRead {
            value: convert(self.value),
            notes: self.notes,
            selection_complete: self.selection_complete,
        }
    }
}
