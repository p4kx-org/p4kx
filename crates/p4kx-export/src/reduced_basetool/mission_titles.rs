// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::path::Path;

use p4kx_extraction::{
    CancelToken, DecimalU64, Language, SourceEncryptionState, SourceValueState, SourcedValue,
};
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::selected_texts::{SelectedTexts, TextRefs};
use crate::catalog_queries::{
    ContractOccurrence, ContractSnapshot, MissionTitles, ProjectedMissionText,
};
use crate::catalog_query_session::checkpoint;
use crate::catalog_rows::staged::{StagedCatalogRows, StagedCatalogTable};
use crate::catalog_text_contract::GameTextRef;
use crate::contract_facts::MissingTemplateTarget;
use crate::guid_text::CatalogGuid;

#[cfg(test)]
#[path = "mission_title_tests.rs"]
mod tests;

pub(super) const PATH: &str = "projections.missionTitles";

/// Stages the title of each canonical contract in the same physical order.
pub(super) fn collect(
    input: &ContractSnapshot<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
    texts: &mut SelectedTexts,
) -> Result<StagedCatalogTable, ReducedError> {
    completeness::inventory(PATH, input.availability, &input.coverage.selected)?;
    if !input.coverage.projection_failures.is_empty()
        || !input.coverage.dependencies.unreadable_headers.is_empty()
        || !input.coverage.dependencies.survey_failures.is_empty()
        || !matches!(
            input.requested_languages.as_slice(),
            [Language::English, Language::German] | [Language::German, Language::English]
        )
    {
        return Err(ReducedError::IncompleteScope(PATH));
    }
    completeness::rows(PATH, input.rows.len(), input.mission_titles.len())?;
    let mut refs = TextRefs::default();
    let mut staged = StagedCatalogRows::new(scratch, cancel);
    for (row, titles) in input.rows.iter().zip(&input.mission_titles) {
        checkpoint(cancel)?;
        let source = &row.base.source;
        let contract = ContractPosition::from(source);
        if source.input_ref() != titles.contract.input_ref()
            || contract != ContractPosition::from(&titles.contract)
        {
            return Err(ReducedError::IncompleteScope(PATH));
        }
        let (title, title_diagnostic) = read_title(PATH, titles, &mut refs)?;
        let description = completeness::cell(PATH, &titles.description.key)?;
        refs.game_text(description.value);
        staged.append(&Row {
            contract,
            title: ProjectedText::read(&titles.title, title)?,
            title_diagnostic,
            description: ProjectedText::read(&titles.description, description)?,
        })?;
    }
    let table = staged.finish(input.availability)?;
    completeness::rows(PATH, input.rows.len(), table.len())?;
    texts.add(refs, &[], &input.game_texts, cancel)?;
    Ok(table)
}

/// Address of a published contract within the selected DataForge.
#[derive(PartialEq, Eq, Serialize)]
pub(super) struct ContractPosition {
    #[serde(rename = "recordIndex")]
    record: u32,
    #[serde(rename = "handlerIndex")]
    handler: DecimalU64,
    #[serde(rename = "contractIndex")]
    contract: DecimalU64,
    #[serde(rename = "subContractIndex")]
    sub_contract: Option<DecimalU64>,
}

impl From<&ContractOccurrence> for ContractPosition {
    fn from(source: &ContractOccurrence) -> Self {
        Self {
            record: source.record_index(),
            handler: DecimalU64::new(source.handler().value_index()),
            contract: DecimalU64::new(source.contract().value_index()),
            sub_contract: source
                .sub_contract()
                .map(|sub| DecimalU64::new(sub.value_index())),
        }
    }
}

#[derive(Serialize)]
struct Row<'read> {
    contract: ContractPosition,
    title: ProjectedText<'read>,
    #[serde(rename = "titleDiagnostic", skip_serializing_if = "Option::is_none")]
    title_diagnostic: Option<TemplateDiagnostic>,
    description: ProjectedText<'read>,
}

#[derive(Serialize)]
struct ProjectedText<'read> {
    key: Cell<&'read GameTextRef>,
    translations: BTreeMap<&'static str, Cell<&'read str>>,
}

impl<'read> ProjectedText<'read> {
    fn read(
        source: &'read ProjectedMissionText<'_>,
        key: Cell<&'read GameTextRef>,
    ) -> Result<Self, ReducedError> {
        let mut translations = BTreeMap::new();
        for (&language, value) in &source.translations {
            translations.insert(
                language,
                completeness::cell(PATH, value)?.map(AsRef::as_ref),
            );
        }
        Ok(Self { key, translations })
    }
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(super) enum TemplateDiagnostic {
    VerifiedMissingTemplateTarget { target_guid: Cell<CatalogGuid> },
}

impl TemplateDiagnostic {
    pub(super) const fn missing(target: &MissingTemplateTarget) -> Self {
        Self::VerifiedMissingTemplateTarget {
            target_guid: Cell {
                state: SourceValueState::Present,
                value: Some(target.guid),
                contains_encrypted_source: match target.encryption {
                    SourceEncryptionState::Encrypted => Some(true),
                    SourceEncryptionState::Unencrypted => Some(false),
                    _ => None,
                },
            },
        }
    }
}

pub(super) fn unreadable_template_cell<'read, T>(
    path: &'static str,
    source: &'read SourcedValue<T>,
) -> Result<Cell<&'read T>, ReducedError> {
    if source.state() != SourceValueState::Unreadable
        || source.origin().source_set_complete()
        || source.origin().contains_encrypted_source() == Some(false)
    {
        return Err(ReducedError::IncompleteScope(path));
    }
    Ok(Cell::from(source))
}

pub(super) fn read_title<'read>(
    path: &'static str,
    source: &'read MissionTitles<'_>,
    refs: &mut TextRefs<'read>,
) -> Result<(Cell<&'read GameTextRef>, Option<TemplateDiagnostic>), ReducedError> {
    let title = &source.title;
    if let Some(target) = &source.missing_template_target {
        if !title.translations.is_empty() || !title.item_tokens.is_empty() {
            return Err(ReducedError::IncompleteScope(path));
        }
        return Ok((
            unreadable_template_cell(path, &title.key)?,
            Some(TemplateDiagnostic::missing(target)),
        ));
    }
    let key = completeness::cell(path, &title.key)?;
    refs.game_text(key.value);
    Ok((key, None))
}
