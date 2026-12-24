// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use p4kx_assembly::ArchiveFiles;
use p4kx_extraction::{
    Archive, CancelToken, DataForgeError, Record, SourceValue, SourcedValue, TreeBuilder,
};

use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins;
use crate::catalog_query_session::checkpoint;
use crate::catalog_v3::authored_fields::ship_source_read::DefinitionMembership;
use crate::digest::Digest;
use crate::variant_decision::VariantDecision;
use crate::variant_target::{self, VariantTarget};
use crate::variant_use_sets::VariantSourceUseSet;
use crate::variants::comparison::{Comparison, ComparisonInputs};
use crate::variants::{ShipDefinitionKey, VariantBases, VariantMember};
use crate::{CatalogError, ExportAccountingError};

#[path = "ship_variant_survey_candidate.rs"]
mod candidate;
#[path = "ship_variant_catalog.rs"]
mod output;
use self::candidate::{Candidate, Membership, Ranking};
pub(crate) use self::output::project_for_catalog;

#[derive(Default)]
struct Survey<'source> {
    requested: HashSet<u32>,
    keys: HashSet<ShipDefinitionKey>,
    local: HashMap<u32, Comparison>,
    cohorts: HashMap<ShipDefinitionKey, Definition<'source>>,
    unknown: ComparisonInputs,
}

struct Definition<'source> {
    first: u32,
    structural: ComparisonInputs,
    ranks: HashMap<Digest, Group>,
    bases: VariantBases<'source, Digest>,
}

#[derive(Default)]
struct Group {
    ranks: ComparisonInputs,
    selected: Vec<VariantMember>,
}

#[derive(Default)]
pub(crate) struct Results {
    pub(crate) decisions: HashMap<u32, VariantDecision>,
}

/// Chooses the exact physical bases for requested Ship owners from the unfiltered Build.
pub(crate) fn read<'row, 'source>(
    archive: &'source Archive,
    input: &'source OriginalCatalogInput<'source, 'source>,
    rows: impl IntoIterator<Item = Result<(u32, &'row SourcedValue<&'row str>), CatalogError>>,
    cancel: Option<&CancelToken>,
) -> Result<Results, CatalogError> {
    let mut survey = Survey::default();
    let uses = &input.origins().uses;
    for row in rows {
        checkpoint(cancel)?;
        let (index, definition) = row?;
        match DefinitionMembership::of(definition) {
            DefinitionMembership::Comparable(key) => {
                survey.keys.insert(key);
                survey.requested.insert(index);
            }
            membership => {
                let excluded = matches!(membership, DefinitionMembership::Excluded);
                let comparison = Comparison::from_field(uses, definition.origin(), excluded)?;
                survey.local.insert(index, comparison);
            }
        }
    }
    if survey.requested.is_empty() {
        return survey.finish(input, None, cancel);
    }
    let files = ArchiveFiles::new(archive).with_verified_entries();
    let mut trees = TreeBuilder::new();
    let mut census = 0;
    for record in input.forge().records() {
        checkpoint(cancel)?;
        survey.observe(input, &files, &record, &mut trees, cancel)?;
        census += 1;
        catalog_origins::compact_record_use_batch(uses, census, cancel)?;
    }
    survey.finish(
        input,
        Some(&candidate::definition_census(input, census)?),
        cancel,
    )
}

impl<'source> Survey<'source> {
    fn observe(
        &mut self,
        input: &'source OriginalCatalogInput<'source, 'source>,
        files: &ArchiveFiles<'source>,
        record: &Record<'source>,
        trees: &mut TreeBuilder<'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        let index = record.index();
        let requested = self.requested.remove(&index);
        let header = match candidate::admission(input, record)? {
            Candidate::Other if requested => {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            }
            Candidate::Other => return Ok(()),
            Candidate::Unknown(evidence) => return self.record_unknown(index, requested, evidence),
            Candidate::Admitted(header) => header,
        };
        let tree = match trees.build(record) {
            Ok(tree) => tree,
            Err(DataForgeError::ObservationStopped) => return Err(CatalogError::Cancelled),
            Err(_) => {
                let evidence = candidate::unreadable_body(input, record, &header)?;
                return self.record_unknown(index, requested, evidence);
            }
        };
        let sources = &input.origins().uses;
        match candidate::read(input, files, record, &tree, &self.keys, cancel)? {
            Membership::Unknown(definition) => {
                let evidence = Comparison::join(sources, [&header, &definition])?;
                self.record_unknown(index, requested, evidence)
            }
            Membership::Unrelated if requested => {
                Err(ExportAccountingError::ConflictingSourceDatum.into())
            }
            Membership::Unrelated => Ok(()),
            Membership::Reached {
                definition,
                structural,
                rank,
            } => {
                let evidence = Comparison::join(sources, [&header, &structural])?;
                if requested && rank.is_none() {
                    self.local.insert(index, evidence.clone());
                }
                self.cohorts
                    .entry(definition)
                    .or_insert_with(|| Definition::new(index))
                    .observe(index, rank, requested, evidence)
            }
        }
    }

    fn record_unknown(
        &mut self,
        index: u32,
        requested: bool,
        evidence: Comparison,
    ) -> Result<(), CatalogError> {
        if requested {
            self.local.insert(index, evidence.clone());
        }
        self.unknown.push(evidence)
    }

    fn finish(
        self,
        input: &OriginalCatalogInput<'_, '_>,
        census: Option<&Comparison>,
        cancel: Option<&CancelToken>,
    ) -> Result<Results, CatalogError> {
        if !self.requested.is_empty() {
            return Err(ExportAccountingError::MissingFieldInspection.into());
        }
        let sources = &input.origins().uses;
        let all = Comparison::join(sources, self.unknown.operands().iter().chain(census))?;
        let mut results = Results::default();
        for (index, evidence) in self.local {
            checkpoint(cancel)?;
            results
                .decisions
                .insert(index, bind(input, &evidence, None, None)?);
        }
        for cohort in self.cohorts.into_values() {
            checkpoint(cancel)?;
            cohort.finish(input, &all, &mut results, cancel)?;
        }
        Ok(results)
    }
}

impl<'source> Definition<'source> {
    fn new(first: u32) -> Self {
        Self {
            first,
            structural: ComparisonInputs::default(),
            ranks: HashMap::new(),
            bases: VariantBases::new(),
        }
    }

    fn observe(
        &mut self,
        index: u32,
        rank: Option<Ranking<'source>>,
        requested: bool,
        evidence: Comparison,
    ) -> Result<(), CatalogError> {
        self.first = self.first.min(index);
        self.structural.push(evidence)?;
        if let Some(rank) = rank {
            if rank.evidence.readable() {
                self.bases.observe(rank.digest, rank.rank);
            }
            let group = self.ranks.entry(rank.digest).or_default();
            group.ranks.push(rank.evidence)?;
            if requested {
                group.selected.push(rank.rank.member);
            }
        }
        Ok(())
    }

    fn finish(
        self,
        input: &OriginalCatalogInput<'_, '_>,
        all: &Comparison,
        results: &mut Results,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        let sources = &input.origins().uses;
        let shared = Comparison::join(sources, self.structural.operands().iter().chain([all]))?;
        let basis = match &shared {
            Comparison::Checked(proof) => Some(Arc::new(VariantSourceUseSet::new(
                self.first,
                proof.origin.clone(),
            ))),
            Comparison::Readable | Comparison::Unreadable => None,
        };
        for (digest, group) in self.ranks {
            checkpoint(cancel)?;
            if group.selected.is_empty() {
                continue;
            }
            let proof = Comparison::join(sources, group.ranks.operands().iter().chain([&shared]))?;
            for member in group.selected {
                checkpoint(cancel)?;
                let choice = self.bases.base_for(&digest, member.guid);
                let decision = bind(input, &proof, choice, basis.as_ref())?;
                results.decisions.insert(member.record_index, decision);
            }
        }
        Ok(())
    }
}

fn bind(
    input: &OriginalCatalogInput<'_, '_>,
    proof: &Comparison,
    choice: Option<VariantMember>,
    basis: Option<&Arc<VariantSourceUseSet>>,
) -> Result<VariantDecision, CatalogError> {
    let Comparison::Checked(proof) = proof else {
        let state = match choice {
            _ if !proof.readable() => SourceValue::Unreadable,
            Some(member) => SourceValue::Present(VariantTarget::read(input, member)?),
            None => SourceValue::Absent,
        };
        return Ok(VariantDecision::local(input.origins().uses.value(
            state,
            &[],
            false,
        )));
    };
    let expanded = variant_target::bind(input, choice, &proof.origin)?;
    let decision = if let Some(basis) = basis {
        VariantDecision::shared(expanded, basis)
    } else {
        VariantDecision::local(expanded)
    };
    Ok(decision.with_failed_source_uses(proof.failed_source_uses.clone()))
}
