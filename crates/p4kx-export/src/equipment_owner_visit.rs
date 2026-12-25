// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::OnceCell;

use p4kx_extraction::{Archive, CancelToken, EvidenceMode, Language, LocalizationNote, SourceUses};

use super::batch::{self, Batch};
use super::read::{self, Query};
use super::rows::{Family, Projector, ReadOptions};
use super::snapshot::EquipmentSnapshot;
use crate::build::catalog_queries::unlocalized_record_query::plan::{Owner, Plan};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::record_selection::RecordVisit;
use crate::catalog_queries::{
    CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability, ParsedCatalogQueries,
};
use crate::catalog_query_session::checkpoint;
use crate::catalog_table::CatalogTable;
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};
use crate::texts::{TextSources, Texts};
use crate::{CatalogError, ExportAccountingError, Kind};

#[path = "equipment_owner_values.rs"]
mod values;

pub use values::EquipmentValueSummary;

/// Outcome of visiting a selected physical equipment family.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[must_use]
pub struct EquipmentVisitSummary {
    availability: DatasetAvailability,
    owner_count: usize,
    row_count: usize,
    coverage: CatalogRecordCoverage,
    missing_record_indices: Vec<u32>,
}

impl EquipmentVisitSummary {
    pub(in super::super) fn with_incomplete_fields(mut self, mut indices: Vec<u32>) -> Self {
        if !indices.is_empty() {
            indices.append(&mut self.coverage.incomplete_fields);
            indices.sort_unstable();
            indices.dedup();
            self.coverage.incomplete_fields = indices;
        }
        self
    }

    /// Returns the availability of the authored family.
    #[must_use]
    pub const fn availability(&self) -> DatasetAvailability {
        self.availability
    }

    /// Returns the number of readable owner candidates visited, including empty snapshots.
    #[must_use]
    pub const fn owner_count(&self) -> usize {
        self.owner_count
    }

    /// Returns the number of rows across callback snapshots.
    #[must_use]
    pub const fn row_count(&self) -> usize {
        self.row_count
    }

    /// Borrows the requested batch indices absent from the original DataForge.
    #[must_use]
    pub fn missing_record_indices(&self) -> &[u32] {
        &self.missing_record_indices
    }

    /// Borrows the selection-wide Record read and projection coverage.
    #[must_use]
    pub const fn coverage(&self) -> &CatalogRecordCoverage {
        &self.coverage
    }
}

#[derive(Clone, Copy)]
pub(super) enum EntityScope<'selection> {
    All,
    Items(Option<&'selection [u32]>),
    ItemComponents(&'static [&'static str]),
    Kinds(&'static [Kind]),
    Components(&'static [&'static str]),
}

impl EntityScope<'_> {
    fn visit<'archive, E: From<CatalogError>>(
        self,
        query: &Query<'archive>,
        missing_record_indices: &mut Vec<u32>,
        visit: impl FnMut(Owner<'archive>, &mut CatalogRecordCoverage) -> Result<(), E>,
    ) -> Result<CatalogRecordCoverage, E> {
        match self {
            Self::All => {
                Plan::visit_entities(query.forge, query.selection, None, query.cancel, visit)
            }
            Self::Items(indices) => {
                let selection = indices.map_or_else(
                    || query.selection.into(),
                    |indices| RecordVisit::Indices {
                        indices: indices.into(),
                        missing: missing_record_indices,
                    },
                );
                Plan::visit_items(query.forge, None, selection, query.cancel, None, visit)
            }
            Self::ItemComponents(types) => Plan::visit_items(
                query.forge,
                Some(types),
                query.selection,
                query.cancel,
                None,
                visit,
            ),
            Self::Kinds(kinds) => Plan::visit_entities(
                query.forge,
                query.selection,
                Some(kinds),
                query.cancel,
                visit,
            ),
            Self::Components(types) => Plan::visit_entity_components(
                query.forge,
                types,
                query.selection,
                query.cancel,
                visit,
            ),
        }
    }
}

impl ParsedCatalogQueries<'_> {
    pub(super) fn visit_equipment_owners<P: Projector, E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        scope: EntityScope<'_>,
        cancel: Option<&CancelToken>,
        mut visit: impl for<'source> FnMut(
            u32,
            EquipmentSnapshot<'source, P::Row<'source>>,
        ) -> Result<(), E>,
    ) -> Result<EquipmentVisitSummary, E> {
        self.visit_equipment_rows::<P, E>(
            EvidenceMode::Checked,
            selection,
            scope,
            cancel,
            |index, owner| {
                let (archive, uses) = (owner.archive, owner.uses);
                visit(index, owner.into_batch().checked(archive, uses, cancel)?)
            },
        )
    }

    pub(super) fn visit_equipment_rows<P: Projector, E: From<CatalogError>>(
        &self,
        mode: EvidenceMode,
        selection: CatalogRecordSelection,
        scope: EntityScope<'_>,
        cancel: Option<&CancelToken>,
        visit: impl for<'source> FnMut(u32, OwnerRows<'_, 'source, P::Row<'source>>) -> Result<(), E>,
    ) -> Result<EquipmentVisitSummary, E> {
        self.project_fallible(cancel, |archive, entry, forge| {
            Query {
                archive,
                entry,
                forge,
                selection,
                languages: self.languages(),
                cancel,
            }
            .visit_equipment_owners::<P, E>(mode, scope, visit)
        })
    }
}

impl Query<'_> {
    fn visit_equipment_owners<P: Projector, E: From<CatalogError>>(
        self,
        mode: EvidenceMode,
        scope: EntityScope<'_>,
        mut inspect: impl for<'source> FnMut(
            u32,
            OwnerRows<'_, 'source, P::Row<'source>>,
        ) -> Result<(), E>,
    ) -> Result<EquipmentVisitSummary, E> {
        let family = P::FAMILY;
        let mut owner_count = 0_usize;
        let mut row_count = 0_usize;
        let mut missing_record_indices = Vec::new();
        let (declared_availability, coverage) = self.visit_localized::<E>(
            family,
            scope,
            &mut missing_record_indices,
            |owner, inputs, aggregate| {
                let index = owner.record.index();
                self.visit_equipment_owner::<P, E>(mode, owner, inputs, |result| {
                    owner_count = owner_count.checked_add(1).ok_or_else(counter_overflow)?;
                    row_count = row_count
                        .checked_add(result.rows.len())
                        .ok_or_else(counter_overflow)?;
                    aggregate
                        .incomplete_fields
                        .extend_from_slice(&result.coverage.incomplete_fields);
                    inspect(index, result)
                })
            },
        )?;
        Ok(EquipmentVisitSummary {
            availability: observed_availability(declared_availability, row_count),
            owner_count,
            row_count,
            coverage,
            missing_record_indices,
        })
    }

    pub(super) fn visit_localized<E: From<CatalogError>>(
        &self,
        family: Family,
        scope: EntityScope<'_>,
        missing: &mut Vec<u32>,
        mut visit: impl FnMut(
            Owner<'_>,
            &OwnerInputs<'_, '_>,
            &mut CatalogRecordCoverage,
        ) -> Result<(), E>,
    ) -> Result<(DatasetAvailability, CatalogRecordCoverage), E> {
        let declared_availability = family.availability(self.forge, 0);
        let languages = self.requested(family);
        let source_cache = OnceCell::new();
        let text_cache = OnceCell::new();
        let options = self.read_options(family, None)?;
        let coverage = scope.visit::<E>(self, missing, |owner, aggregate| {
            checkpoint(self.cancel)?;
            let sources = if let Some(sources) = source_cache.get() {
                sources
            } else {
                let sources = self.entry.localization(self.archive, languages)?;
                source_cache.get_or_init(|| sources)
            };
            checkpoint(self.cancel)?;
            let texts = if let Some(texts) = text_cache.get() {
                texts
            } else {
                let texts = sources.parse()?;
                text_cache.get_or_init(|| texts)
            };
            let inputs = OwnerInputs {
                sources: sources.sources(),
                texts,
                options: &options,
                languages,
                declared_availability,
            };
            visit(owner, &inputs, aggregate)?;
            checkpoint(self.cancel)?;
            Ok(())
        })?;
        Ok((declared_availability, coverage))
    }

    pub(super) fn visit_equipment_owner<P: Projector, E: From<CatalogError>>(
        &self,
        mode: EvidenceMode,
        owner: Owner<'_>,
        inputs: &OwnerInputs<'_, '_>,
        inspect: impl for<'source> FnOnce(OwnerRows<'_, 'source, P::Row<'source>>) -> Result<(), E>,
    ) -> Result<(), E> {
        let OwnerInputs {
            sources,
            texts,
            options,
            languages,
            declared_availability,
        } = *inputs;
        let origins = batch::origins(mode, self.archive, self.entry, sources)?;
        let input = OriginalCatalogInput::new(self.forge, &origins);
        let registry = CatalogTextRegistry::default();
        let family = P::FAMILY;
        let projection = CatalogProjection::new(texts, &input, &registry).for_kind(family.kind());
        let mut coverage = CatalogRecordCoverage::default();
        let mut rows = read::project_owner::<P>(
            self.forge,
            &owner,
            &projection,
            options,
            &mut coverage,
            self.cancel,
        )?;
        drop(owner);
        P::finish(&input, &mut rows, &mut coverage, self.cancel)?;
        let names = projection.finish_rows()?;
        checkpoint(self.cancel)?;
        inspect(OwnerRows {
            archive: self.archive,
            availability: observed_availability(declared_availability, rows.len()),
            rows,
            public_names: names.public_names,
            game_texts: names.game_texts,
            languages,
            sources,
            localization_notes: texts.notes(),
            uses: &origins.uses,
            coverage,
        })
    }
}

pub(super) struct OwnerRows<'scope, 'source, Row> {
    pub(super) rows: Vec<Row>,
    pub(super) public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    pub(super) languages: &'scope [Language],
    game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    archive: &'scope Archive,
    availability: DatasetAvailability,
    sources: &'scope TextSources,
    localization_notes: &'scope [LocalizationNote],
    uses: &'scope SourceUses,
    coverage: CatalogRecordCoverage,
}

impl<'source, Row> OwnerRows<'_, 'source, Row> {
    pub(super) fn validate_inventory(
        &self,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        self.uses.finish_with(|| checkpoint(cancel))?;
        checkpoint(cancel)
    }

    fn into_batch(self) -> Batch<'source, Row> {
        Batch {
            table: CatalogTable {
                availability: self.availability,
                rows: self.rows,
            },
            public_names: self.public_names,
            game_texts: self.game_texts,
            requested_languages: self.languages.to_vec(),
            available_languages: self
                .languages
                .iter()
                .copied()
                .filter(|language| self.sources.entry(*language).is_some())
                .collect(),
            localization_notes: self.localization_notes.to_vec(),
            coverage: self.coverage,
            dependencies: (),
        }
    }
}

pub(super) struct OwnerInputs<'scope, 'source> {
    pub(super) sources: &'scope TextSources,
    pub(super) texts: &'scope Texts<'source>,
    options: &'scope ReadOptions<'source>,
    languages: &'scope [Language],
    declared_availability: DatasetAvailability,
}

pub(super) const fn observed_availability(
    declared: DatasetAvailability,
    rows: usize,
) -> DatasetAvailability {
    if rows == 0 {
        declared
    } else {
        DatasetAvailability::Available
    }
}

pub(super) fn counter_overflow() -> CatalogError {
    ExportAccountingError::CounterOverflow.into()
}
