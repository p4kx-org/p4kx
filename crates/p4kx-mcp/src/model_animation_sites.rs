// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::model_info::{
    animation_origin_sites::skeleton_controller_ids_site, primary_skeleton_selection_uses,
};
use p4kx_extraction::{SourceEvidenceError, SourceUse};

use crate::content_origin::EntryPageSources;
use crate::model_item_page::ModelItemPage;

pub(crate) struct SkeletonSites {
    pub(crate) uses: Vec<SourceUse>,
    pub(crate) complete: bool,
}

impl SkeletonSites {
    pub(crate) fn of(
        request: &ModelItemPage<'_>,
        model: &EntryPageSources,
    ) -> Result<Self, SourceEvidenceError> {
        let primary = request.primary();
        let survey = primary.and_then(|source| source.primary_skeleton());
        let skeleton = primary.and_then(|source| source.bone_sources());
        let (mut uses, complete) =
            primary_skeleton_selection_uses(model.payload_scope(), survey, skeleton)?;
        let count = request.source.model().bones.len();
        let word = skeleton
            .map(|skeleton| skeleton_controller_ids_site(model.payload_scope(), skeleton, count))
            .transpose()?
            .flatten();
        let located = word.is_some();
        uses.extend(word);
        Ok(Self {
            uses,
            complete: model.complete() && complete && (count == 0 || located),
        })
    }
}
