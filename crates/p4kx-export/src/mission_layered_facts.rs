// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Guid, SourceUse, SourcedValue, StructValue};

use crate::catalog_origins::CatalogOrigins;
use crate::catalog_read::original::OriginalFlowFields;
use crate::contract_facts::{
    LayeredFacts, MissingTemplateDefaults, MissingTemplateFields, MissingTemplateTarget, Stated,
};
use crate::mission_index::{MissionIndex, TemplateSelection};
use crate::record_read::ReadError;
use crate::{CatalogError, ExportAccountingError};

use super::choice::{Choice, Evidence, Selected};
use super::source::{Field, Layer, ParentLayers, Reader, TemplateCaller};

const SHARE: Field<bool> = Field::flag("canBeShared");
const ILLEGAL: Field<bool> = Field::flag("illegal");
const ONCE: Field<bool> = Field::flag("onceOnly");
const PLAYERS: Field<i64> = Field::integer("maxPlayersPerInstance");
const PRISON: Field<bool> = Field::flag("availableInPrison");
const ABANDON: Field<bool> = Field::flag("canReacceptAfterAbandoning");
const FAIL: Field<bool> = Field::flag("canReacceptAfterFailing");
const HIDE: Field<bool> = Field::flag("hideInMobiGlas");

/// The reusable parent choices and the actual source scope for sub-contract overrides.
pub(crate) struct PreparedFacts<'fields, 'scope, 'read, 'source> {
    reader: Reader<'fields, 'scope, 'read, 'source>,
    parent: Choices,
    pub(crate) preview: SourcedValue<bool>,
    missing_template_target: Option<MissingTemplateTarget>,
}

struct Choices {
    share: Choice<bool>,
    illegal: Choice<bool>,
    once: Choice<bool>,
    players: Choice<i64>,
    prison: Choice<bool>,
    abandon: Choice<bool>,
    fail: Choice<bool>,
    hide: Choice<bool>,
}

impl<'fields, 'scope, 'read, 'source> PreparedFacts<'fields, 'scope, 'read, 'source> {
    pub(crate) fn read(
        fields: &'fields OriginalFlowFields<'scope, 'read, 'source>,
        (handler, contract): (&StructValue<'source>, &StructValue<'source>),
        (index, origins): (&MissionIndex<'source>, &CatalogOrigins),
    ) -> Result<Self, ReadError> {
        fields.check_context(&origins.uses, &origins.dataforge, fields.record_index())?;
        index.check_template_source(origins)?;
        let reader = Reader::new(fields);
        let mut layers = ParentLayers::new(handler, contract);
        let mut template = TemplateDefaults {
            index,
            contract,
            origins,
            caller: None,
        };
        let parent = Choices {
            share: reader.with_template(&SHARE, &mut layers, |evidence| {
                template.select(&reader, evidence, TemplateField::Sharing)
            })?,
            illegal: reader.with_template(&ILLEGAL, &mut layers, |evidence| {
                template.select(&reader, evidence, TemplateField::Legality)
            })?,
            once: reader.parent(&ONCE, &mut layers)?,
            players: reader.parent(&PLAYERS, &mut layers)?,
            prison: reader.parent(&PRISON, &mut layers)?,
            abandon: reader.parent(&ABANDON, &mut layers)?,
            fail: reader.parent(&FAIL, &mut layers)?,
            hide: reader.parent(&HIDE, &mut layers)?,
        };
        let missing_template_target = template
            .caller
            .as_mut()
            .and_then(|caller| caller.missing_target.take());
        let mut evidence = Evidence::default();
        let selected = template.select(&reader, &mut evidence, TemplateField::Preview)?;
        let preview = Choice::new(selected, evidence)
            .bind(reader.sources())?
            .value;
        Ok(Self {
            reader,
            parent,
            preview,
            missing_template_target,
        })
    }

    pub(crate) fn resolve(
        &self,
        sub: Option<&StructValue<'source>>,
    ) -> Result<LayeredFacts, CatalogError> {
        let layer = sub.map(|sub| self.reader.sub(sub)).transpose()?;
        self.parent.project(
            &self.reader,
            layer.as_ref(),
            self.missing_template_target.as_ref(),
        )
    }
}

impl Choices {
    fn project<'fields, 'scope, 'read, 'source>(
        &self,
        reader: &Reader<'fields, 'scope, 'read, 'source>,
        child: Option<&Layer<'fields, 'scope, 'read, 'source>>,
        missing_target: Option<&MissingTemplateTarget>,
    ) -> Result<LayeredFacts, CatalogError> {
        let share = bind(reader, child, &SHARE, &self.share)?;
        let illegal = bind(reader, child, &ILLEGAL, &self.illegal)?;
        let missing_fields = match (share.missing_template, illegal.missing_template) {
            (true, true) => Some(MissingTemplateFields::CanBeSharedAndIllegal),
            (true, false) => Some(MissingTemplateFields::CanBeShared),
            (false, true) => Some(MissingTemplateFields::Illegal),
            (false, false) => None,
        };
        let missing_template_defaults =
            missing_fields.zip(missing_target).map(|(fields, target)| {
                Box::new(MissingTemplateDefaults {
                    target: target.clone(),
                    fields,
                })
            });
        let flag = |field, parent| bind(reader, child, field, parent).map(|choice| choice.stated);
        Ok(LayeredFacts {
            can_be_shared: share.stated,
            illegal: illegal.stated,
            once_only: flag(&ONCE, &self.once)?,
            max_players_per_instance: bind(reader, child, &PLAYERS, &self.players)?.stated,
            available_in_prison: flag(&PRISON, &self.prison)?,
            can_reaccept_after_abandoning: flag(&ABANDON, &self.abandon)?,
            can_reaccept_after_failing: flag(&FAIL, &self.fail)?,
            hide_in_mobi_glas: flag(&HIDE, &self.hide)?,
            missing_template_defaults,
        })
    }
}

struct BoundChoice<T> {
    stated: Stated<T>,
    missing_template: bool,
}

fn bind<'fields, 'scope, 'read, 'source, T: Copy>(
    reader: &Reader<'fields, 'scope, 'read, 'source>,
    child: Option<&Layer<'fields, 'scope, 'read, 'source>>,
    field: &Field<T>,
    parent: &Choice<T>,
) -> Result<BoundChoice<T>, CatalogError> {
    let resolved;
    let choice = if let Some(child) = child {
        resolved = reader.child(field, child, parent)?;
        &resolved
    } else {
        parent
    };
    Ok(BoundChoice {
        stated: choice.bind(reader.sources())?,
        missing_template: choice.missing_template(),
    })
}

#[derive(Clone, Copy)]
enum TemplateField {
    Sharing,
    Legality,
    Preview,
}

struct TemplateDefaults<'owner, 'source> {
    index: &'owner MissionIndex<'source>,
    contract: &'owner StructValue<'source>,
    origins: &'owner CatalogOrigins,
    caller: Option<TemplateCaller>,
}

impl<'source> TemplateDefaults<'_, 'source> {
    fn select<'fields, 'scope, 'read>(
        &mut self,
        reader: &Reader<'fields, 'scope, 'read, 'source>,
        evidence: &mut Evidence,
        field: TemplateField,
    ) -> Result<Option<Selected<bool>>, ReadError> {
        let caller = match &mut self.caller {
            Some(caller) => caller,
            empty => empty.insert(reader.template_caller(self.contract)?),
        };
        evidence.extend(&caller.evidence)?;
        let Some(guid) = caller.guid else {
            return Ok(None);
        };
        let mut consulted = Vec::new();
        let selected = self.retain(guid, field, &mut consulted)?;
        for source in consulted {
            evidence.retain(source)?;
        }
        selected
            .map(|selected| Selected::template(selected.value, selected.payload))
            .transpose()
            .map_err(Into::into)
    }

    fn retain(
        &self,
        guid: Guid,
        field: TemplateField,
        consulted: &mut Vec<SourceUse>,
    ) -> Result<Option<TemplateSelection>, ReadError> {
        let Some(template) = self.index.lookup_template(guid)? else {
            for failure in self.index.failed_templates(guid) {
                failure.retain_attempted(self.origins, consulted)?;
            }
            return Ok(None);
        };
        let facts = template
            .facts
            .as_deref()
            .ok_or_else(|| CatalogError::from(ExportAccountingError::ConflictingSourceDatum))?;
        match field {
            TemplateField::Sharing => facts
                .retain_can_be_shared(self.origins, consulted)
                .map_err(Into::into),
            TemplateField::Preview => facts
                .retain_preview(self.origins, consulted)
                .map_err(Into::into),
            TemplateField::Legality => facts
                .retain_illegal(self.origins, consulted)
                .map_err(Into::into),
        }
    }
}
