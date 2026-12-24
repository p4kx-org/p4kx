// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, CancelToken, DataForge, EvidenceMode, EvidenceStatus, Language, LocalizationNote,
    SourceUses,
};

use super::super::unlocalized_record_query::plan::{Owner, Plan};
use super::super::values_only::{self, RecordValues, ValueSelection};
use super::super::{
    CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability, ParsedCatalogQueries,
};
use super::{ItemRecovery, ItemRecoverySnapshot};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_query_session::{CatalogQuerySource, checkpoint};
use crate::catalog_text_contract::{CanonicalText, GameTextRef};
use crate::record_observation::RecordObservation;
use crate::recovery::{self, RECOVERY, RecoveryProjection};
use crate::texts::{TextSources, Texts};

pub(super) fn query<T>(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    read: impl FnOnce(Query<'_>) -> Result<T, CatalogError>,
) -> Result<T, CatalogError> {
    parsed.project(cancel, |archive, entry, forge| {
        read(Query {
            archive,
            entry,
            forge,
            selection,
            requested_languages: parsed.languages(),
            cancel,
        })
    })
}

pub(super) struct Query<'query> {
    archive: &'query Archive,
    entry: CatalogQuerySource<'query>,
    forge: &'query DataForge<'query>,
    selection: CatalogRecordSelection,
    requested_languages: &'query [Language],
    cancel: Option<&'query CancelToken>,
}

struct PolicyRead<'source> {
    policy: Option<ItemRecovery<'source>>,
    availability: DatasetAvailability,
    game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    available_languages: Vec<Language>,
    localization_notes: Vec<LocalizationNote>,
    coverage: CatalogRecordCoverage,
}

impl<'query> Query<'query> {
    pub(super) fn run<T>(
        self,
        inspect: impl FnOnce(ItemRecoverySnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(EvidenceMode::Checked, |read, uses| {
            let source_inventory = uses.finish_with(|| checkpoint(self.cancel))?;
            checkpoint(self.cancel)?;
            let (economy, overrides, policy) = read.policy.map_or((None, None, None), |rows| {
                (Some(rows.economy), Some(rows.overrides), Some(rows.policy))
            });
            Ok(inspect(ItemRecoverySnapshot {
                build: self.archive.build().cloned(),
                availability: read.availability,
                economy,
                overrides,
                policy,
                game_texts: read.game_texts,
                requested_languages: self.requested_languages.to_vec(),
                available_languages: read.available_languages,
                localization_notes: read.localization_notes,
                source_inventory,
                coverage: read.coverage,
            }))
        })
    }

    pub(super) fn values<T>(
        self,
        inspect: impl FnOnce(RecordValues<'_, ItemRecovery<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(EvidenceMode::ValuesOnly, |read, _| {
            checkpoint(self.cancel)?;
            Ok(inspect(RecordValues {
                build: self.archive.build().cloned(),
                availability: read.availability,
                rows: read.policy.into_iter().collect(),
                public_names: Vec::new(),
                game_texts: read.game_texts,
                requested_languages: self.requested_languages.to_vec(),
                available_languages: read.available_languages,
                localization_notes: read.localization_notes,
                selection: ValueSelection::physical(read.coverage),
                evidence: EvidenceStatus::Unassessed,
            }))
        })
    }

    fn project<T>(
        &self,
        mode: EvidenceMode,
        finish: impl FnOnce(PolicyRead<'_>, &SourceUses) -> Result<T, CatalogError>,
    ) -> Result<T, CatalogError> {
        let (selected, mut coverage) = self.select()?;
        let languages = if selected.is_some() {
            self.requested_languages
        } else {
            &[]
        };
        checkpoint(self.cancel)?;
        let sources = TextSources::read_languages(self.archive, languages)?;
        checkpoint(self.cancel)?;
        let origins = values_only::origins(mode, self.archive, self.entry, &sources)?;
        let input = OriginalCatalogInput::new(self.forge, &origins);
        let texts = Texts::parse(&sources)?;
        let registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(&texts, &input, &registry);
        let projected = selected
            .map(|owner| project(&owner, &projection, &mut coverage, self.cancel))
            .transpose()?;
        let availability = self.availability(projected.is_some());
        let game_texts = projection.finish_rows()?.game_texts;
        let available_languages = languages
            .iter()
            .copied()
            .filter(|language| sources.entry(*language).is_some())
            .collect();
        finish(
            PolicyRead {
                policy: projected,
                availability,
                game_texts,
                available_languages,
                localization_notes: texts.notes().to_vec(),
                coverage,
            },
            &origins.uses,
        )
    }

    fn select(&self) -> Result<(Option<Owner<'query>>, CatalogRecordCoverage), CatalogError> {
        let Plan { owners, coverage } =
            Plan::read_rule(self.forge, RECOVERY, self.selection, self.cancel, None)?;
        let selected = owners
            .into_iter()
            .min_by_key(|owner| recovery::precedence(&owner.tree));
        Ok((selected, coverage))
    }

    fn availability(&self, projected: bool) -> DatasetAvailability {
        if projected {
            DatasetAvailability::Available
        } else {
            DatasetAvailability::from_source_declarations(self.forge, |name| {
                name == RECOVERY.type_name
            })
        }
    }
}

fn project<'source>(
    owner: &Owner<'source>,
    projection: &CatalogProjection<'_, 'source>,
    coverage: &mut CatalogRecordCoverage,
    cancel: Option<&CancelToken>,
) -> Result<ItemRecovery<'source>, CatalogError> {
    let admission = RecordObservation::project(projection.original(), &owner.record)?;
    let projected = recovery::project_policy(&owner.tree, projection, &admission, cancel)?;
    if projection.original().collects_evidence()
        && projected
            .notes
            .iter()
            .any(|note| note.description().issue.blocks_projection())
    {
        coverage.incomplete_fields.push(owner.record.index());
    }
    let RecoveryProjection {
        economy,
        overrides,
        policy,
        ..
    } = projected;
    Ok(ItemRecovery {
        economy,
        overrides,
        policy,
    })
}
