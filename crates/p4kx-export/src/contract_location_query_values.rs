// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;

use p4kx_extraction::{CancelToken, Guid, Record, SourceValue, Value};

use super::super::ContractLocationOccurrence;
use super::Content;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::unlocalized_record_query::plan::Owner;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValueFact};
use crate::mission_flow_owner::FlowOwnerKind;
use crate::mission_property_fields;
use crate::record_observation::RecordObservation;
use crate::record_read::ReadError;
use crate::spawn_read::{Reader, Spawn};
use crate::template_field_capture::TemplateFieldCapture;
use crate::template_property_kind::PropertyValueKind;
use crate::template_reference_index::TemplateReferences;
use crate::template_spawn_context::TemplateSpawnContext;
use crate::template_spawn_plan::TemplateSpawnPlan;
use crate::template_tag_cache::{DeferredTemplateTags, TemplateTagCache, TemplateTagInput};
use crate::{CatalogError, CatalogReadFailure, ExportAccountingError, Kind};

pub(super) fn read<'source>(
    owner: &Owner<'source>,
    kind: Kind,
    input: &OriginalCatalogInput<'_, 'source>,
    tags: &DeferredTemplateTags<'_, 'source>,
    selected: Option<Guid>,
    output: &mut Content<'source>,
    cancel: Option<&CancelToken>,
) -> Result<(), CatalogError> {
    let admission = RecordObservation::capture(input, &owner.record)?;
    let scope = input.record_scope(&owner.record, &owner.tree)?;
    let fields = OriginalFlowFields::read(&scope, cancel)?;
    let capture = TemplateFieldCapture::new(&fields, input, &admission)?;
    let references = RefCell::new(TemplateReferences::new(&fields));
    let tags = TemplateTagCache::new(&fields, TemplateTagInput::OnDemand(tags));
    let mut observe = |ordinal: u64| -> Result<(), ReadError> {
        let fact = fields
            .facts()
            .get(usize::try_from(ordinal)?)
            .ok_or_else(|| CatalogError::from(ExportAccountingError::ConflictingSourceDatum))?;
        let Value::Struct(source) = fact.value() else {
            return Ok(());
        };
        if !matches!(
            PropertyValueKind::read(source.type_name()),
            Some(PropertyValueKind::Location | PropertyValueKind::Locations)
        ) {
            return Ok(());
        }
        let context = TemplateSpawnContext::new(&fields, &references, &tags, Some(fact), &capture)?;
        let reader = Reader::for_context(&owner.tree, &context)?;
        match reader.spawn(source) {
            Ok(Some(Spawn::Location(row)))
                if selected.is_none_or(|guid| guid == row.guid.get()) =>
            {
                let key = context
                    .finish()
                    .bind(SourceValue::Present(row.guid), fields.sources())?;
                output.occurrences.push(ContractLocationOccurrence {
                    value_ordinal: fact.ordinal(),
                    query_guid: key.sourced()?.into_owned(),
                });
                output.rows.entry(row.guid.text()).or_insert(row);
            }
            Ok(Some(Spawn::Location(_))) => {}
            Ok(_) => {
                return Err(Box::new(CatalogError::from(
                    ExportAccountingError::ConflictingSourceDatum,
                )));
            }
            Err(error) => retain_failure(&owner.record, error, &mut output.failures)?,
        }
        Ok(())
    };
    if let Err(error) = selected_values(owner, kind, &fields, &capture, &mut observe) {
        retain_failure(&owner.record, error, &mut output.failures)?;
    }
    Ok(())
}

fn selected_values<'scope, 'read, 'source>(
    owner: &Owner<'source>,
    kind: Kind,
    fields: &OriginalFlowFields<'scope, 'read, 'source>,
    capture: &TemplateFieldCapture<'_, 'scope, 'read, 'source>,
    visit: &mut impl FnMut(u64) -> Result<(), ReadError>,
) -> Result<(), ReadError> {
    let family = match kind {
        Kind::Contracts => return generator_values(owner, fields, capture, visit),
        Kind::ContractTemplates => FlowOwnerKind::ContractTemplate,
        Kind::MissionBrokerEntries => FlowOwnerKind::MissionBrokerEntry,
        _ => {
            return Err(Box::new(CatalogError::from(
                ExportAccountingError::ConflictingSourceDatum,
            )));
        }
    };
    let objectives = crate::template_objective_plan::read(fields)?;
    let properties = crate::template_property_plan::read(fields, &objectives, family)?;
    TemplateSpawnPlan::read(fields, &properties, family)?
        .values
        .into_iter()
        .map(OriginalValueFact::ordinal)
        .try_for_each(visit)
}

fn generator_values<'scope, 'read, 'source>(
    owner: &Owner<'source>,
    fields: &OriginalFlowFields<'scope, 'read, 'source>,
    capture: &TemplateFieldCapture<'_, 'scope, 'read, 'source>,
    mut visit: impl FnMut(u64) -> Result<(), ReadError>,
) -> Result<(), ReadError> {
    crate::mission_property_sources::visit(owner.tree.root(), capture, |_, params| {
        let Some(params) = params else { return Ok(()) };
        let Some(overrides) = mission_property_fields::overrides(params, capture)? else {
            return Ok(());
        };
        for value in overrides.values {
            let Some(property) =
                mission_property_fields::structure(params, value, "propertyOverrides[]", capture)?
            else {
                continue;
            };
            if let Some(value) = property.field("value")
                && mission_property_fields::structure(property, value, "value", capture)?.is_some()
            {
                visit(fields.fact(value)?.ordinal())?;
            }
        }
        Ok(())
    })
}

fn retain_failure<'source>(
    record: &Record<'source>,
    error: ReadError,
    failures: &mut Vec<CatalogReadFailure<'source>>,
) -> Result<(), CatalogError> {
    match error.downcast::<CatalogError>() {
        Ok(error) => Err(*error),
        Err(error) => {
            failures.push(CatalogReadFailure::of(record, error.as_ref()));
            Ok(())
        }
    }
}
