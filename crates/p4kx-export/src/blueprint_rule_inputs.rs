// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{CancelToken, Guid, Record, RecordTree, SourceUse, SourceUseRole, Value};

use crate::CatalogError;
use crate::blueprint_field_source::BlueprintField;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValuePart};
use crate::record_header_field::{RecordHeaderField, RecordHeaderInput};
use crate::record_observation::RecordObservation;

#[derive(Default)]
pub(crate) struct BlueprintRules {
    pub(super) defaults: RuleInputs,
    pub(super) item_exclusions: RuleInputs,
    pub(super) processes: Vec<SourceUse>,
    pub(super) process_unavailable: bool,
}

#[derive(Default)]
pub(super) struct RuleInputs {
    pub(super) sources: Vec<SourceUse>,
    pub(super) members: BTreeMap<Guid, Vec<SourceUse>>,
    pub(super) unavailable: bool,
}

impl BlueprintRules {
    pub(crate) fn failed_header(record: &Record<'_>) -> Self {
        let globals = possible_family(record, crate::crafting_records::GLOBALS);
        Self {
            defaults: RuleInputs {
                unavailable: globals,
                ..RuleInputs::default()
            },
            item_exclusions: RuleInputs {
                unavailable: globals,
                ..RuleInputs::default()
            },
            process_unavailable: possible_family(record, crate::crafting_records::DISMANTLES),
            ..Self::default()
        }
    }

    pub(crate) fn merge(&mut self, other: Self) {
        self.defaults.merge(other.defaults);
        self.item_exclusions.merge(other.item_exclusions);
        self.processes.extend(other.processes);
        self.process_unavailable |= other.process_unavailable;
    }

    pub(crate) fn read_globals<'source>(
        tree: &RecordTree<'source>,
        admission: &RecordObservation<'_, 'source>,
        input: &OriginalCatalogInput<'_, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        let scope = input.record_scope(admission.record(), tree)?;
        let fields = OriginalFlowFields::read(&scope, cancel)?;
        Self::read_globals_fields(tree, &fields)
    }

    pub(crate) fn read_globals_fields<'source>(
        tree: &RecordTree<'source>,
        fields: &OriginalFlowFields<'_, '_, 'source>,
    ) -> Result<Self, CatalogError> {
        let defaults = BlueprintField::read(fields, tree.root(), "defaultBlueprintSelection")?
            .child("blueprintRecords")?;
        let items = BlueprintField::read(fields, tree.root(), "dismantleBlacklistEntityClasses")?;
        Ok(Self {
            defaults: RuleInputs::read(fields, &defaults)?,
            item_exclusions: RuleInputs::read(fields, &items)?,
            ..Self::default()
        })
    }

    pub(crate) fn read_dismantle<'source>(
        tree: &RecordTree<'source>,
        admission: &RecordObservation<'_, 'source>,
        input: &OriginalCatalogInput<'_, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        let scope = input.record_scope(admission.record(), tree)?;
        if !input.collects_evidence() {
            crate::catalog_query_session::checkpoint(cancel)?;
            let process = match tree.field("blueprint") {
                Some(Value::Struct(blueprint)) => blueprint.field("processSpecificData"),
                value => value,
            };
            // Only a failed read needs the exact field ordinal for its mandatory attempt.
            if !matches!(process, Some(Value::Error(_))) {
                return Ok(Self::default());
            }
        }
        let fields = OriginalFlowFields::read(&scope, cancel)?;
        Self::dismantle_fields(tree, admission, input, &fields)
    }

    pub(crate) fn dismantle_fields<'source>(
        tree: &RecordTree<'source>,
        admission: &RecordObservation<'_, 'source>,
        input: &OriginalCatalogInput<'_, 'source>,
        fields: &OriginalFlowFields<'_, '_, 'source>,
    ) -> Result<Self, CatalogError> {
        let process =
            BlueprintField::read(fields, tree.root(), "blueprint")?.child("processSpecificData")?;
        let context = input.record_context(admission.record())?;
        let mut selectors = Vec::new();
        if input.collects_evidence() {
            for header in [
                RecordHeaderInput::Field(RecordHeaderField::Guid),
                RecordHeaderInput::Field(RecordHeaderField::SourceType),
                RecordHeaderInput::NormalizedPath,
                RecordHeaderInput::Field(RecordHeaderField::RecordName),
            ] {
                context.append_header_input(header, SourceUseRole::Selector, &mut selectors)?;
            }
        }
        let mut readable = true;
        if let Some(fact) = process.fact() {
            readable = !matches!(fact.value(), Value::Error(_));
            let part = if matches!(fact.value(), Value::Struct(_)) {
                OriginalValuePart::ConcreteType
            } else {
                OriginalValuePart::Value
            };
            if readable {
                fact.push_selector(part, &mut selectors)?;
            } else {
                selectors.push(fact.observe(part, SourceUseRole::Attempted)?);
            }
        } else {
            selectors.extend(process.absence_input()?);
        }
        Ok(Self {
            processes: selectors,
            process_unavailable: !readable,
            ..Self::default()
        })
    }
}

impl RuleInputs {
    fn read<'source>(
        fields: &OriginalFlowFields<'_, '_, 'source>,
        field: &BlueprintField<'_, '_, '_, 'source>,
    ) -> Result<Self, CatalogError> {
        let mut result = Self::default();
        let Some(fact) = field.fact() else {
            result.sources.extend(field.absence_input()?);
            return Ok(result);
        };
        result.unavailable = matches!(fact.value(), Value::Error(_));
        fact.observe_selection(|observed| {
            result.sources.push(observed);
            Ok(())
        })?;
        if !field.is_blocked() && matches!(fact.value(), Value::Array(_)) {
            for value in fields.elements(fact)? {
                fields.check_cancel()?;
                if let Some(guid) = crate::record_fields::record_reference(value.value()) {
                    let member = result.members.entry(guid.0).or_default();
                    value.push_selector(OriginalValuePart::Value, member)?;
                } else if matches!(value.value(), Value::Error(_)) {
                    result
                        .sources
                        .push(value.observe(OriginalValuePart::Value, SourceUseRole::Attempted)?);
                    result.unavailable = true;
                }
            }
        }
        Ok(result)
    }

    fn merge(&mut self, other: Self) {
        self.sources.extend(other.sources);
        self.unavailable |= other.unavailable;
        for (guid, values) in other.members {
            self.members.entry(guid).or_default().extend(values);
        }
    }
}

fn possible_family(record: &Record<'_>, rule: crate::selection::KindRule) -> bool {
    record
        .record_path()
        .map_or(true, |path| rule.matches_path(path))
        && record
            .type_name()
            .map_or(true, |name| name == rule.type_name)
}
