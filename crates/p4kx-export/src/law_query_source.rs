// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Build, CancelToken, EvidenceMode, Language, LocalizationNote, SourceUses};

use super::{
    InfractionDefinition, InfractionSetDefinition, JurisdictionDefinition, LawFamily, LawRows,
    SecurityNetworkManifest,
};
use crate::build::catalog_queries::unlocalized_record_query;
use crate::build::catalog_queries::unlocalized_record_query::plan::Plan;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::record_selection::RecordVisit;
use crate::catalog_queries::{CatalogRecordCoverage, ParsedCatalogQueries, values_only};
use crate::catalog_query_session;
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};
use crate::catalog_v3::law_kinds::{self, LawKinds, LawPick};
use crate::record_observation::RecordObservation;
use crate::texts::{TextSources, Texts};
use crate::{CatalogError, ExportAccountingError, Kind};

pub(super) struct Batch<'source> {
    pub(super) build: Option<Build>,
    pub(super) infractions: Option<LawRows<InfractionDefinition<'source>>>,
    pub(super) infraction_sets: Option<LawRows<InfractionSetDefinition<'source>>>,
    pub(super) jurisdictions: Option<LawRows<JurisdictionDefinition<'source>>>,
    pub(super) security_network_manifests: Option<LawRows<SecurityNetworkManifest<'source>>>,
    pub(super) public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    pub(super) game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    pub(super) requested_languages: Vec<Language>,
    pub(super) available_languages: Vec<Language>,
    pub(super) localization_notes: Vec<LocalizationNote>,
    pub(super) coverage: CatalogRecordCoverage,
}

pub(super) fn query<T>(
    parsed: &ParsedCatalogQueries<'_>,
    family: LawFamily,
    selection: RecordVisit<'_>,
    cancel: Option<&CancelToken>,
    mode: EvidenceMode,
    finish: impl FnOnce(Batch<'_>, &SourceUses) -> Result<T, CatalogError>,
) -> Result<T, CatalogError> {
    parsed.project(cancel, |archive, entry, forge| {
        let requested_languages = parsed.languages();
        let plan = Plan::read_with(forge, selection, cancel, None, |record, _, coverage| {
            let Ok(source_type) = record.type_name() else {
                coverage.unreadable_headers.push(record.index());
                return Ok(false);
            };
            Ok(law_kinds::kind_for_type(source_type).is_some_and(|kind| {
                family.includes(kind) && unlocalized_record_query::selected(record, kind, coverage)
            }))
        })?;
        let selected_languages = if needs_locales(&plan) {
            requested_languages
        } else {
            &[]
        };
        catalog_query_session::checkpoint(cancel)?;
        let sources = TextSources::read_languages(archive, selected_languages)?;
        catalog_query_session::checkpoint(cancel)?;
        let origins = values_only::origins(mode, archive, entry, &sources)?;
        let input = OriginalCatalogInput::new(forge, &origins);
        let texts = Texts::parse(&sources)?;
        let registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(&texts, &input, &registry);
        let (rows, coverage) = project(plan, &projection, cancel)?;
        let tables = rows.into_tables(forge);
        let text_rows = projection.finish_rows()?;
        finish(
            Batch {
                build: archive.build().cloned(),
                infractions: family.selected(Kind::Infractions, tables.infractions),
                infraction_sets: family.selected(Kind::InfractionSets, tables.infraction_sets),
                jurisdictions: family.selected(Kind::Jurisdictions, tables.jurisdictions),
                security_network_manifests: family.selected(
                    Kind::SecurityNetworkManifests,
                    tables.security_network_manifests,
                ),
                public_names: text_rows.public_names,
                game_texts: text_rows.game_texts,
                requested_languages: requested_languages.to_vec(),
                available_languages: selected_languages
                    .iter()
                    .copied()
                    .filter(|language| sources.entry(*language).is_some())
                    .collect(),
                localization_notes: texts.into_notes(),
                coverage,
            },
            &origins.uses,
        )
    })
}

fn needs_locales(plan: &Plan<'_>) -> bool {
    plan.owners
        .iter()
        .any(|owner| owner.tree.type_name() != law_kinds::SECURITY_NETWORK_TYPE)
}

fn project<'source>(
    plan: Plan<'source>,
    projection: &CatalogProjection<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<(LawKinds<'source>, CatalogRecordCoverage), CatalogError> {
    let mut coverage = plan.coverage;
    let mut rows = LawKinds::default();
    for owner in plan.owners {
        catalog_query_session::checkpoint(cancel)?;
        let kind = law_kinds::kind_for_type(owner.tree.type_name())
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let observed = RecordObservation::project(projection.original(), &owner.record)?;
        let (row, notes) = LawPick::read(
            kind,
            &owner.tree,
            &projection.for_kind(kind),
            &observed,
            cancel,
        )?;
        if projection.original().collects_evidence()
            && notes
                .iter()
                .any(|note| note.description().issue.blocks_projection())
        {
            coverage.incomplete_fields.push(owner.record.index());
        }
        rows.push(row);
    }
    rows.order();
    Ok((rows, coverage))
}
