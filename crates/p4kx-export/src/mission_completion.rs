// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{SourceUseRole, SourceValue, SourcedValue, Value};
use schemars::JsonSchema;
use serde::Serialize;

use super::AuthoredIntro;
use super::read::{self, Evidence, Fact, Reader};
use crate::catalog_read::original::{OriginalValueFact, OriginalValuePart};
use crate::contract_missions::StandingLevel;
use crate::guid_text::CatalogGuid;
use crate::{CatalogError, record_fields};

/// One authored completion condition before player state or sharing rules are evaluated.
#[derive(Clone, Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = crate::contract::every_field_required)]
#[non_exhaustive]
pub struct CompletionRequirement {
    /// The layer that declares this group.
    pub level: SourcedValue<StandingLevel>,
    /// Zero-based position in that layer's entire prerequisite array.
    pub prerequisite_index: SourcedValue<usize>,
    /// Required tag slots, preserving GUIDs even when their targets are missing.
    pub required_completed_contract_tags: SourcedValue<Vec<SourcedValue<CatalogGuid>>>,
    /// Excluded tag slots in their original order, including repeats.
    pub excluded_completed_contract_tags: SourcedValue<Vec<SourcedValue<CatalogGuid>>>,
    /// The declared required count, independent of the list length.
    pub required_count_value: SourcedValue<i64>,
    /// The declared exclusion count, independent of the list length.
    pub excluded_count_value: SourcedValue<i64>,
    /// Whether the source includes this condition when sharing the contract.
    pub include_prerequisite_when_sharing: SourcedValue<bool>,
}

pub(super) struct Positive<'a> {
    pub(super) intros: &'a mut Vec<AuthoredIntro>,
    pub(super) evidence: &'a mut Evidence,
    pub(super) level: StandingLevel,
}

pub(super) fn group<'f, 's, 'r, 'a>(
    reader: &Reader<'f, 's, 'r, 'a>,
    owner: Fact<'f, 's, 'r, 'a>,
    path: &Evidence,
    index: usize,
    positive: Positive<'_>,
) -> Result<CompletionRequirement, CatalogError> {
    let sources = reader.sources();
    Ok(CompletionRequirement {
        level: path.bind(sources, positive.level),
        prerequisite_index: path.bind(sources, index),
        required_completed_contract_tags: list(
            reader,
            owner,
            path,
            super::requirements::REQUIRED,
            Some(positive),
        )?,
        excluded_completed_contract_tags: list(
            reader,
            owner,
            path,
            "excludedCompletedContractTags",
            None,
        )?,
        required_count_value: scalar(
            reader,
            owner,
            path,
            "requiredCountValue",
            record_fields::integer_value,
        )?,
        excluded_count_value: scalar(
            reader,
            owner,
            path,
            "excludedCountValue",
            record_fields::integer_value,
        )?,
        include_prerequisite_when_sharing: scalar(
            reader,
            owner,
            path,
            "includePrerequisiteWhenSharing",
            record_fields::boolean_value,
        )?,
    })
}

const fn missing<T>(value: Option<&Value<'_>>) -> SourceValue<T> {
    match value {
        None => SourceValue::Absent,
        Some(Value::Null) => SourceValue::Null,
        Some(Value::Error(_)) => SourceValue::Unreadable,
        Some(_) => SourceValue::Invalid,
    }
}

fn scalar<'f, 's, 'r, 'a, T>(
    reader: &Reader<'f, 's, 'r, 'a>,
    owner: Fact<'f, 's, 'r, 'a>,
    path: &Evidence,
    name: &str,
    decode: impl FnOnce(&Value<'a>) -> Option<T>,
) -> Result<SourcedValue<T>, CatalogError> {
    let mut evidence = path.clone();
    let field = reader.declaration(Some(owner), name, &mut evidence)?;
    if let Some(fact) = field {
        if let Some(value) = decode(fact.value()) {
            if fact.collects_evidence() {
                evidence.retain(fact.observe(OriginalValuePart::Value, SourceUseRole::Payload)?)?;
            }
            return Ok(evidence.bind(reader.sources(), value));
        }
        evidence.consult(fact)?;
    }
    Ok(evidence.state(
        reader.sources(),
        missing(field.map(OriginalValueFact::value)),
    ))
}

pub(super) enum Wrapper<T> {
    Owner(T),
    Missing(Option<T>),
}

/// Retains the first readable owner and checks every slot for conflicting declarations.
pub(super) fn wrapper<'f, 's, 'r, 'a>(
    reader: &Reader<'f, 's, 'r, 'a>,
    owner: Fact<'f, 's, 'r, 'a>,
    name: &str,
    evidence: &mut Evidence,
) -> Result<Wrapper<Fact<'f, 's, 'r, 'a>>, CatalogError> {
    let Some(field) = reader.field(Some(owner), name, evidence)? else {
        return Ok(Wrapper::Missing(None));
    };
    let items = match field.value() {
        Value::Struct(_) => return Ok(Wrapper::Owner(field)),
        Value::Array(items) => items,
        Value::Null => return Ok(Wrapper::Missing(Some(field))),
        _ => {
            evidence.incomplete();
            return Ok(Wrapper::Missing(Some(field)));
        }
    };
    let mut selected = None;
    let mut missing = field;
    for item in items {
        let slot = reader.fact(item)?;
        evidence.consult(slot)?;
        match item {
            Value::Struct(_) if selected.is_none() => selected = Some(slot),
            Value::Null => {}
            Value::Error(_) => missing = slot,
            _ => evidence.incomplete(),
        }
    }
    Ok(selected.map_or(Wrapper::Missing(Some(missing)), Wrapper::Owner))
}

fn list<'f, 's, 'r, 'a>(
    reader: &Reader<'f, 's, 'r, 'a>,
    owner: Fact<'f, 's, 'r, 'a>,
    path: &Evidence,
    name: &str,
    mut positive: Option<Positive<'_>>,
) -> Result<SourcedValue<Vec<SourcedValue<CatalogGuid>>>, CatalogError> {
    let mut evidence = Evidence::default();
    let (tags, raw) = match wrapper(reader, owner, name, &mut evidence)? {
        Wrapper::Owner(parent) => {
            let tags = reader.field(Some(parent), "tags", &mut evidence)?;
            (tags, tags)
        }
        Wrapper::Missing(raw) => (None, raw),
    };
    if let Some(p) = &mut positive {
        p.evidence.extend(&evidence)?;
    }
    evidence.extend(path)?;
    let Some(Value::Array(items)) = tags.map(OriginalValueFact::value) else {
        return Ok(evidence.state(reader.sources(), missing(raw.map(OriginalValueFact::value))));
    };
    let mut slots = Vec::new();
    slots
        .try_reserve_exact(items.len())
        .map_err(CatalogError::SourceUseAllocation)?;
    for item in items {
        let fact = reader.fact(item)?;
        slots.push(read_slot(reader, fact, &evidence, positive.as_mut())?);
    }
    Ok(evidence.bind(reader.sources(), slots))
}

fn read_slot<'f, 's, 'r, 'a>(
    reader: &Reader<'f, 's, 'r, 'a>,
    fact: Fact<'f, 's, 'r, 'a>,
    evidence: &Evidence,
    mut positive: Option<&mut Positive<'_>>,
) -> Result<SourcedValue<CatalogGuid>, CatalogError> {
    let mut slot = Evidence::default();
    let tag = read::tag(fact, &mut slot)?;
    if let Some(p) = &mut positive {
        p.evidence.extend(&slot)?;
    }
    slot.extend(evidence)?;
    let datum = if let Some(tag) = &tag {
        Some(tag.observed.guid()?)
    } else {
        fact.dangling_guid(SourceUseRole::Payload)?
    };
    let intro = tag.zip(positive).map(|(tag, p)| {
        let level = slot.bind(reader.sources(), p.level);
        (tag, p, level)
    });
    let value = if let Some(datum) = datum {
        let (uses, complete) = datum.contributions();
        slot.extend_uses(uses)?;
        if !complete {
            slot.incomplete();
        }
        match datum.value() {
            SourceValue::Present(guid) => SourceValue::Present(CatalogGuid(*guid)),
            _ => return Err(crate::ExportAccountingError::ConflictingSourceDatum.into()),
        }
    } else {
        missing(Some(fact.value()))
    };
    let tag_guid = slot.state(reader.sources(), value);
    if let Some((tag, p, level)) = intro {
        if tag_guid.value().map(|id| id.0) != Some(tag.guid) {
            return Err(crate::ExportAccountingError::ConflictingSourceDatum.into());
        }
        p.intros
            .try_reserve(1)
            .map_err(CatalogError::SourceUseAllocation)?;
        p.intros.push(AuthoredIntro {
            level,
            tag_guid: tag_guid.clone(),
            lookup: tag.lookup(reader)?,
        });
    }
    Ok(tag_guid)
}
