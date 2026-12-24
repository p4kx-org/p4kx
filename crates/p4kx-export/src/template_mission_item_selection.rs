// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{DecimalU64, SourceUseRole, SourceValue, Value};
use schemars::JsonSchema;
use serde::Serialize;

use super::TemplateDatasetCondition;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValueFact, OriginalValuePart};
use crate::location_condition_kind::LocationConditionKind;
use crate::schema_fields::every_field_required;
use crate::source_value_catalog::SourceValueRef;
use crate::template_source_refs::{DeclarationBinding, SourceFieldRef};
use crate::{CatalogError, ExportAccountingError};

/// Navigates the original authored `MissionItem` selection inputs in the owner's arena.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct TemplateMissionItemSelection {
    min_items_to_find: DeclarationBinding,
    max_items_to_find: DeclarationBinding,
    debug_force_chosen_item: DeclarationBinding,
    match_conditions: DeclarationBinding,
}

impl TemplateMissionItemSelection {
    pub(crate) fn read<'scope, 'read, 'source>(
        fields: &OriginalFlowFields<'scope, 'read, 'source>,
        value: &OriginalValueFact<'scope, 'read, 'source>,
        value_ref: impl Fn(
            &OriginalValueFact<'scope, 'read, 'source>,
        ) -> Result<SourceValueRef, CatalogError>,
    ) -> Result<Self, CatalogError> {
        let bind = |name| field(fields, value, name, &value_ref);
        Ok(Self {
            min_items_to_find: bind("minItemsToFind")?,
            max_items_to_find: bind("maxItemsToFind")?,
            debug_force_chosen_item: bind("debugForceChosenItem")?,
            match_conditions: bind("matchConditions")?,
        })
    }
}

/// Navigates every original candidate slot of one `SpecificItems` condition.
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(transform = every_field_required)]
pub struct TemplateSpecificItems {
    items: DeclarationBinding,
    candidates: Vec<SourceValueRef>,
}

impl TemplateSpecificItems {
    fn read<'scope, 'read, 'source>(
        fields: &OriginalFlowFields<'scope, 'read, 'source>,
        condition: &OriginalValueFact<'scope, 'read, 'source>,
        value_ref: impl Fn(
            &OriginalValueFact<'scope, 'read, 'source>,
        ) -> Result<SourceValueRef, CatalogError>,
    ) -> Result<Self, CatalogError> {
        let items = field(fields, condition, "items", &value_ref)?;
        let mut candidates = Vec::new();
        if let Some((_, array)) = fields.field(Some(condition), "items")?
            && let Value::Array(values) = array.value()
        {
            for value in values {
                fields.check_cancel()?;
                candidates.push(value_ref(fields.fact(value)?)?);
            }
        }
        Ok(Self { items, candidates })
    }
}

fn field<'scope, 'read, 'source>(
    fields: &OriginalFlowFields<'scope, 'read, 'source>,
    parent: &OriginalValueFact<'scope, 'read, 'source>,
    name: &str,
    value_ref: impl FnOnce(
        &OriginalValueFact<'scope, 'read, 'source>,
    ) -> Result<SourceValueRef, CatalogError>,
) -> Result<DeclarationBinding, CatalogError> {
    let Some((ordinal, _)) = fields.field(Some(parent), name)? else {
        let origin = if fields.collects_evidence() {
            fields.absent(Some(parent))?
        } else {
            fields.span(parent)?;
            fields.sources().origin(&[], false)
        };
        return Ok(DeclarationBinding::Absent { origin });
    };
    Ok(DeclarationBinding::Present {
        field: SourceFieldRef::Field {
            parent: value_ref(parent)?,
            field_index: DecimalU64::new(ordinal),
        },
    })
}

pub(crate) fn dataset_conditions<'scope, 'read, 'source>(
    fields: &OriginalFlowFields<'scope, 'read, 'source>,
    parent: &OriginalValueFact<'scope, 'read, 'source>,
    mission_item: bool,
    value_ref: impl Fn(
        &OriginalValueFact<'scope, 'read, 'source>,
    ) -> Result<SourceValueRef, CatalogError>,
) -> Result<Vec<TemplateDatasetCondition>, CatalogError> {
    let Some((_, declaration)) = fields.field(Some(parent), "matchConditions")? else {
        return Ok(Vec::new());
    };
    let selected = if matches!(declaration.value(), Value::Struct(_)) {
        vec![declaration]
    } else {
        fields.structs(declaration)?
    };
    selected
        .into_iter()
        .map(|fact| {
            let Value::Struct(source) = fact.value() else {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            };
            let kind = LocationConditionKind::read(source.type_name());
            let specific_items = (mission_item
                && matches!(kind, Some(LocationConditionKind::SpecificItems)))
            .then(|| TemplateSpecificItems::read(fields, fact, &value_ref))
            .transpose()?;
            let mut kind = fact.bind(
                OriginalValuePart::ConcreteType,
                SourceValue::Present(kind),
                SourceUseRole::Selector,
                true,
            )?;
            if fact.collects_evidence() {
                kind.contribute(
                    fact.observe(OriginalValuePart::ConcreteType, SourceUseRole::Conversion)?,
                );
            }
            Ok(TemplateDatasetCondition {
                source: value_ref(fact)?,
                kind: kind.into_cell(fields.sources()),
                specific_items,
            })
        })
        .collect()
}

impl TemplateMissionItemSelection {
    /// The original minimum item count declaration.
    #[must_use]
    pub const fn min_items_to_find(&self) -> &DeclarationBinding {
        &self.min_items_to_find
    }

    /// The original maximum item count declaration.
    #[must_use]
    pub const fn max_items_to_find(&self) -> &DeclarationBinding {
        &self.max_items_to_find
    }

    /// The original forced-item declaration.
    #[must_use]
    pub const fn debug_force_chosen_item(&self) -> &DeclarationBinding {
        &self.debug_force_chosen_item
    }

    /// The original dataset-condition declaration.
    #[must_use]
    pub const fn match_conditions(&self) -> &DeclarationBinding {
        &self.match_conditions
    }
}

impl TemplateSpecificItems {
    /// The original item-list declaration.
    #[must_use]
    pub const fn items(&self) -> &DeclarationBinding {
        &self.items
    }

    /// The original candidate slots, retaining every source position.
    #[must_use]
    pub fn candidates(&self) -> &[SourceValueRef] {
        &self.candidates
    }
}

#[cfg(test)]
mod tests {
    use p4kx_extraction::{EvidenceMode, SourceUses};
    use p4kx_testkit::{
        DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue,
    };

    use super::{
        DeclarationBinding, LocationConditionKind, OriginalFlowFields, OriginalValueFact,
        TemplateMissionItemSelection,
    };
    use crate::build::original_input::test_support::{self, TestResult};
    use crate::mission_generator;

    fn fixture() -> Vec<u8> {
        const ITEM: &str = "MissionPropertyValue_MissionItem";
        const CONDITION: &str = "DataSetMatchCondition_SpecificItemsDef";
        let item = TestInstance::new(ITEM).value(
            "matchConditions",
            TestValue::Struct(TestInstance::new(CONDITION)),
        );
        DataForgeBuilder::new()
            .version(8)
            .structure(TestStruct::new(CONDITION).field("enabled", TestType::Bool))
            .structure(TestStruct::new(ITEM).field(
                "matchConditions",
                TestType::StrongPointer(CONDITION.to_owned()),
            ))
            .structure(
                TestStruct::new("Owner").field("item", TestType::StrongPointer(ITEM.to_owned())),
            )
            .record(
                TestRecord::new(1, "Owner", "Owner.Item", "item.xml")
                    .value("item", TestValue::Struct(item)),
            )
            .build()
    }

    #[test]
    fn contract_values_keep_item_conditions_without_optional_observations() -> TestResult {
        let sources = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
        test_support::with_field_sources(&fixture(), sources, |input| {
            let record = input.forge().record(0).ok_or("item owner")?;
            let tree = record.tree()?;
            let scope = input.record_scope(&record, &tree)?;
            let fields = OriginalFlowFields::read(&scope, None)?;
            let (_, item) = fields.field(None, "item")?.ok_or("mission item")?;
            let observed = OriginalValueFact::observation_count();
            let uses = fields.sources().registered_use_count()?;
            let selection = TemplateMissionItemSelection::read(&fields, item, |fact| {
                Ok(mission_generator::value_ref(fact))
            })?;
            let DeclarationBinding::Absent { origin } = selection.min_items_to_find() else {
                return Err("missing item count".into());
            };
            assert_eq!(
                origin.evidence_mode(),
                EvidenceMode::ValuesOnly,
                "unassessed absence"
            );
            let conditions = super::dataset_conditions(&fields, item, true, |fact| {
                Ok(mission_generator::value_ref(fact))
            })?;
            let [condition] = conditions.as_slice() else {
                return Err("one matching condition".into());
            };
            assert!(
                matches!(
                    condition.kind().value(),
                    Some(Some(LocationConditionKind::SpecificItems))
                ),
                "specific item condition"
            );
            assert_eq!(
                OriginalValueFact::observation_count(),
                observed,
                "no conversion selectors"
            );
            assert_eq!(
                fields.sources().registered_use_count()?,
                uses,
                "no absence selectors"
            );
            Ok(())
        })
    }
}
