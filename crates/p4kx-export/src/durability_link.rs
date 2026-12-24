// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{DataType, SourceUseRole, SourceUses, SourceValue, Value, ValueError};
use schemars::JsonSchema;
use serde::Serialize;

use crate::catalog_read::original::{OriginalErrorParameter, OriginalValueFact, OriginalValuePart};
use crate::catalog_record_reference::CatalogRecordReference;
use crate::definition_reference::DefinitionStatus;
use crate::guid_text::CatalogGuid;
use crate::schema_fields::every_field_required;
use crate::source_value_catalog::{
    SourcePayload, SourceRecordReference, SourceWeakReference, read_reference_payload,
};
use crate::{CatalogError, ExportAccountingError};

/// An authored lifecycle link with its actual Record or weak-pointer shape.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub enum HealthLink<'source> {
    /// An original reference to a Record.
    RecordReference {
        #[schemars(with = "CatalogRecordReference")]
        /// The original reference state and target evidence.
        value: Box<SourceRecordReference<'source>>,
    },
    /// An original weak pointer.
    WeakReference {
        /// The original pointer state and target evidence.
        value: Box<SourceWeakReference<'source>>,
    },
}

pub(super) fn read<'source>(
    fact: &OriginalValueFact<'_, '_, 'source>,
    sources: &SourceUses,
) -> Result<Option<(OriginalValuePart, HealthLink<'source>)>, CatalogError> {
    let result = match fact.value() {
        Value::Reference(_) => (OriginalValuePart::Value, resolved(fact, sources)?),
        Value::Error(ValueError::DanglingReference { guid }) => (
            OriginalValuePart::Error(OriginalErrorParameter::Guid),
            missing(
                fact,
                sources,
                CatalogGuid(*guid),
                DefinitionStatus::Dangling,
            )?,
        ),
        Value::Error(ValueError::UnexpectedReferenceType { guid, .. }) => (
            OriginalValuePart::Error(OriginalErrorParameter::Guid),
            missing(
                fact,
                sources,
                CatalogGuid(*guid),
                DefinitionStatus::UnexpectedTargetType,
            )?,
        ),
        _ => return Ok(None),
    };
    Ok(Some(result))
}

fn resolved<'source>(
    fact: &OriginalValueFact<'_, '_, 'source>,
    sources: &SourceUses,
) -> Result<HealthLink<'source>, CatalogError> {
    Ok(
        match read_reference_payload(fact.reference_observation()?, sources)? {
            SourcePayload::RecordReference { value } => HealthLink::RecordReference { value },
            SourcePayload::WeakReference { value } => HealthLink::WeakReference { value },
            _ => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
        },
    )
}

fn missing<'source>(
    fact: &OriginalValueFact<'_, '_, 'source>,
    sources: &SourceUses,
    guid: CatalogGuid,
    status: DefinitionStatus,
) -> Result<HealthLink<'source>, CatalogError> {
    if fact.field().storage().data_type() != DataType::Reference {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    let part = OriginalValuePart::Error(OriginalErrorParameter::Guid);
    let selector = fact
        .collects_evidence()
        .then(|| fact.observe(part, SourceUseRole::Selector))
        .transpose()?;
    let negative = selector.as_slice();
    Ok(HealthLink::RecordReference {
        value: Box::new(SourceRecordReference {
            target_record_index: sources.value(SourceValue::Absent, negative, true),
            guid: fact
                .bind(
                    part,
                    SourceValue::Present(guid),
                    SourceUseRole::Payload,
                    true,
                )?
                .into_cell(sources),
            record_path: sources.value(SourceValue::Absent, negative, true),
            target_type: sources.value(SourceValue::Absent, negative, true),
            status,
        }),
    })
}

#[cfg(test)]
mod tests {
    use p4kx_extraction::{EvidenceMode, SourceUses, SourceValueState};
    use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestType, TestValue};

    use super::HealthLink;
    use crate::build::original_input::test_support::{self, TestResult};
    use crate::catalog_read::original::{OriginalFlowFields, OriginalValueFact};
    use crate::definition_reference::DefinitionStatus;

    #[test]
    fn dangling_links_keep_guid_and_status_without_optional_selectors() -> TestResult {
        let bytes = DataForgeBuilder::new()
            .version(8)
            .structure(
                TestStruct::new("Owner").field("link", TestType::ReferenceTo("Owner".to_owned())),
            )
            .record(
                TestRecord::new(1, "Owner", "Fixture", "fixtures/link.xml")
                    .value("link", TestValue::Reference(2)),
            )
            .build();
        for mode in [EvidenceMode::Checked, EvidenceMode::ValuesOnly] {
            let uses = SourceUses::for_field_projection(mode);
            test_support::with_field_sources(&bytes, uses, |input| {
                let record = input.forge().record(0).ok_or("link owner")?;
                let tree = record.tree()?;
                let scope = input.record_scope(&record, &tree)?;
                let fields = OriginalFlowFields::read(&scope, None)?;
                let [fact] = fields.facts() else {
                    return Err("one dangling link".into());
                };
                let before = OriginalValueFact::observation_count();
                let Some((_, HealthLink::RecordReference { value })) =
                    super::read(fact, &input.origins().uses)?
                else {
                    return Err("record reference".into());
                };
                let observations = OriginalValueFact::observation_count() - before;
                assert_eq!(
                    observations,
                    if mode == EvidenceMode::Checked { 2 } else { 0 },
                    "GUID and selector"
                );
                assert!(
                    matches!(value.status(), DefinitionStatus::Dangling),
                    "dangling status"
                );
                assert!(value.guid().value().is_some(), "original GUID");
                assert_eq!(
                    value.target_record_index().state(),
                    SourceValueState::Absent,
                    "no target"
                );
                assert_eq!(
                    value.target_record_index().origin().evidence_mode(),
                    mode,
                    "requested mode"
                );
                Ok(())
            })?;
        }
        Ok(())
    }
}
