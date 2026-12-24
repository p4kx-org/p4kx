// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;

use p4kx_extraction::{CancelToken, RecordTree, SourcedValue};

use super::{
    BlueprintPoolDefinition, BlueprintPoolEntry, BlueprintPoolRead, PreparedBlueprintPool,
};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_number_capture::{CapturedNumber, NumberCapture};
use crate::catalog_projection::CatalogProjection;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_v3::authored_fields::Observed;
use crate::record_observation::RecordObservation;
use crate::source_fields::FieldError;
use crate::template_field_capture::TemplateFieldCapture;

pub(crate) fn read<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<BlueprintPoolRead<'source>, CatalogError> {
    let input = projection.original();
    let mut notes = Vec::new();
    let ((definition, weights, interpreted, complete), numbers) =
        with_fields(tree, input, admission, cancel, |originals, fields| {
            let source = CanonicalRecordHeader::read(tree, input.origins())?;
            let interpreted = crate::crafting_records::pool(tree);
            let weights = super::weights::read(&source, originals, interpreted.total_weight())?;
            let complete = input.collects_evidence() && fields.retained_values_complete();
            let definition =
                BlueprintPoolDefinition::project(source, fields, projection, &mut notes)?;
            Ok((definition, weights, interpreted, complete))
        })?;
    Ok(BlueprintPoolRead {
        prepared: PreparedBlueprintPool {
            definition,
            weights,
            numbers,
            physical_guid: tree.guid(),
            physical_path: tree.record_path(),
            physical_index: tree.record_index(),
        },
        interpreted,
        notes,
        complete,
    })
}

pub(crate) fn reward_fields_complete<'source>(
    tree: &RecordTree<'source>,
    input: &OriginalCatalogInput<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<bool, CatalogError> {
    let (complete, _) = with_fields(tree, input, admission, cancel, |_, fields| {
        let mut notes = Vec::new();
        drop(read_reward_slots(&fields, &mut notes)?);
        Ok(fields.retained_values_complete()
            && !notes
                .iter()
                .any(|note| note.description().issue.blocks_projection()))
    })?;
    Ok(complete)
}

fn with_fields<'source, T>(
    tree: &RecordTree<'source>,
    input: &OriginalCatalogInput<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(
        &OriginalFlowFields<'_, '_, 'source>,
        Observed<'_, '_, '_, 'source>,
    ) -> Result<T, CatalogError>,
) -> Result<(T, Vec<CapturedNumber>), CatalogError> {
    let scope = input.record_scope(admission.record(), tree)?;
    let originals = OriginalFlowFields::read(&scope, cancel)?;
    let capture = TemplateFieldCapture::new(&originals, input, admission)?;
    let numbers = RefCell::new(Vec::new());
    let fields = Observed::definition(&originals, input, &capture, &numbers);
    let result = inspect(&originals, fields)?;
    Ok((result, NumberCapture::deduplicate(numbers.into_inner())?))
}

type RewardSlots<'source> = SourcedValue<Vec<SourcedValue<BlueprintPoolEntry<'source>>>>;

fn read_reward_slots<'source>(
    fields: &Observed<'_, '_, '_, 'source>,
    notes: &mut Vec<FieldError>,
) -> Result<RewardSlots<'source>, CatalogError> {
    fields.declared_owned_array("blueprintRewards", notes, BlueprintPoolEntry::read)
}

impl<'source> BlueprintPoolDefinition<'source> {
    fn project(
        source: CanonicalRecordHeader<'source>,
        fields: Observed<'_, '_, '_, 'source>,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let blueprint_pool_display_name =
            fields.protected_locale("blueprintPoolDisplayName", projection, notes)?;
        let use_first_element_as_display_name =
            fields.boolean("useFirstElementAsDisplayName", notes)?;
        let blueprint_rewards = read_reward_slots(&fields, notes)?;
        let additional_fields =
            fields.authored_members_except([("blueprintRewards", blueprint_rewards.state())])?;
        Ok(Self {
            source,
            blueprint_pool_display_name,
            use_first_element_as_display_name,
            blueprint_rewards,
            additional_fields,
        })
    }
}

impl<'source> BlueprintPoolEntry<'source> {
    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let blueprint_record = fields.record_link("blueprintRecord", notes)?;
        let weight = fields.authored_number("weight", notes)?;
        let additional_fields = fields.authored_members_except([
            ("blueprintRecord", blueprint_record.state()),
            ("weight", weight.state()),
        ])?;
        Ok(Self {
            source_type: fields.source_type_value()?,
            blueprint_record,
            weight,
            additional_fields,
        })
    }
}
