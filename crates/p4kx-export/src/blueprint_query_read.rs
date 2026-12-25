// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{
    Archive, CancelToken, CanonicalReadObserver, DataForge, EvidenceMode, EvidenceStatus, Language,
    LocalizationNote, SourceUses,
};

use super::plan::Plan;
use super::project::{self, Projected};
use super::snapshot::BlueprintSnapshot;
use super::{BlueprintDependencySelection, BlueprintValues};
use crate::blueprint_catalog_rows;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::{
    CatalogRecordSelection, DatasetAvailability, ValueSelection, values_only,
};
use crate::catalog_query_session::{CatalogQuerySource, checkpoint};
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};
use crate::{CatalogError, Kind};

pub(super) struct Query<'query> {
    pub(super) archive: &'query Archive,
    pub(super) entry: CatalogQuerySource<'query>,
    pub(super) forge: &'query DataForge<'query>,
    pub(super) selection: CatalogRecordSelection,
    pub(super) languages: &'query [Language],
    pub(super) cancel: Option<&'query CancelToken>,
    pub(super) observer: Option<Arc<dyn CanonicalReadObserver>>,
}

struct Localized<'source> {
    availability: DatasetAvailability,
    rows: Projected<'source>,
    public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    available_languages: Vec<Language>,
    localization_notes: Vec<LocalizationNote>,
}

impl Query<'_> {
    pub(super) fn run<T>(
        self,
        inspect: impl FnOnce(BlueprintSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        let archive = self.archive;
        let cancel = self.cancel;
        let languages = self.languages;
        self.project(EvidenceMode::Checked, |data, uses| {
            let source_inventory = uses.finish_with(|| checkpoint(cancel))?;
            checkpoint(cancel)?;
            Ok(inspect(BlueprintSnapshot {
                build: archive.build().cloned(),
                availability: data.availability,
                definitions: data.rows.definitions,
                tiers: data.rows.tiers,
                presentations: data.rows.presentations,
                public_names: data.public_names,
                game_texts: data.game_texts,
                requested_languages: languages.to_vec(),
                available_languages: data.available_languages,
                localization_notes: data.localization_notes,
                source_inventory,
                coverage: data.rows.coverage,
                dependency_coverage: data.rows.dependency_coverage,
                unsupported_ranges: data.rows.unsupported_ranges,
            }))
        })
    }

    pub(super) fn values<T>(
        self,
        inspect: impl FnOnce(BlueprintValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        let archive = self.archive;
        let languages = self.languages;
        let cancel = self.cancel;
        self.project(EvidenceMode::ValuesOnly, |data, _| {
            checkpoint(cancel)?;
            Ok(inspect(BlueprintValues {
                build: archive.build().cloned(),
                availability: data.availability,
                definitions: data.rows.definitions,
                tiers: data.rows.tiers,
                presentations: data.rows.presentations,
                public_names: data.public_names,
                game_texts: data.game_texts,
                requested_languages: languages.to_vec(),
                available_languages: data.available_languages,
                localization_notes: data.localization_notes,
                selection: ValueSelection::physical(data.rows.coverage),
                dependencies: BlueprintDependencySelection::physical(data.rows.dependency_coverage),
                unsupported_ranges: data.rows.unsupported_ranges,
                evidence: EvidenceStatus::Unassessed,
            }))
        })
    }

    fn project<T>(
        self,
        mode: EvidenceMode,
        finish: impl FnOnce(Localized<'_>, &SourceUses) -> Result<T, CatalogError>,
    ) -> Result<T, CatalogError> {
        let plan = Plan::read(
            self.forge,
            self.selection,
            self.cancel,
            self.observer.clone(),
        )?;
        let languages = plan.languages(self.languages);
        let localized = self.entry.localization(self.archive, languages)?;
        let sources = localized.sources();
        checkpoint(self.cancel)?;
        let origins = values_only::origins(mode, self.archive, self.entry, sources)?;
        let input = OriginalCatalogInput::new(self.forge, &origins);
        let texts = localized.parse()?;
        let registry = CatalogTextRegistry::default();
        let projection =
            CatalogProjection::new(&texts, &input, &registry).for_kind(Kind::Blueprints);
        let rows = project::project(plan, &projection, self.observer, self.cancel)?;
        let canonical = projection.finish_rows()?;
        finish(
            Localized {
                availability: blueprint_catalog_rows::availability(
                    self.forge,
                    rows.definitions.len(),
                ),
                rows,
                public_names: canonical.public_names,
                game_texts: canonical.game_texts,
                available_languages: languages
                    .iter()
                    .copied()
                    .filter(|language| sources.entry(*language).is_some())
                    .collect(),
                localization_notes: texts.into_notes(),
            },
            &origins.uses,
        )
    }
}
