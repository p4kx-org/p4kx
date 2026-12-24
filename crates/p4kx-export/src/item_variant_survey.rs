// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};

use p4kx_extraction::{
    CancelToken, DataForgeError, Record, RecordTree, SourceUseRef, SourceUseRole, TreeBuilder,
};

use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins;
use crate::catalog_query_session::checkpoint;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_v3::catalog_item_components::read_item_purchase_rank;
use crate::entity_selection::Selected;
use crate::guid_text::CatalogGuid;
use crate::item::Item;
use crate::item_stats;
use crate::item_variant::{self, Comparison, ComponentKeyRead, ItemComponentKey, ItemKey};
use crate::playability_rules::PurchaseRank;
use crate::record_fields;
use crate::record_header_field::RecordHeaderInput;
use crate::variant_decision::VariantDecision;
use crate::variant_evidence::VariantEvidence;
use crate::variant_use_sets::VariantSourceUseSets;
use crate::variants::{VariantBases, VariantMember, VariantRank};
use crate::{CatalogError, ExportAccountingError, Kind, Playability};

#[path = "item_variant_survey_inputs.rs"]
mod inputs;

#[path = "item_variant_survey_finish.rs"]
mod finishing;
use self::finishing::{ComparisonInputs, GroupComparison};

#[path = "item_variant_health.rs"]
mod health;
pub(crate) use self::health::project_for_catalog;

/// The physical rows requested by the caller and the component keys needed for them.
#[derive(Default)]
pub(crate) struct Selection<'source> {
    owners: HashSet<u32>,
    components: HashSet<ItemComponentKey<'source>>,
}

impl<'source> Selection<'source> {
    pub(crate) fn include(&mut self, index: u32, key: Option<ItemComponentKey<'source>>) {
        self.owners.insert(index);
        self.components.extend(key);
    }

    pub(crate) fn prepare(
        self,
        input: &OriginalCatalogInput<'source, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<PreparedVariants, CatalogError> {
        read(input, self, cancel).map(PreparedVariants)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.owners.is_empty()
    }
}

pub(crate) struct PreparedVariants(HashMap<u32, VariantRead>);

impl PreparedVariants {
    pub(crate) fn sets(&self) -> Result<VariantSourceUseSets, CatalogError> {
        VariantSourceUseSets::from_decisions(self.0.values().map(|variant| &variant.decision))
    }

    pub(crate) fn apply(&mut self, item: &mut Item<'_>) -> Result<(), CatalogError> {
        let read = self
            .0
            .remove(&index(item)?)
            .ok_or(ExportAccountingError::MissingFieldInspection)?;
        item.variant_of = read
            .decision
            .with_failed_source_uses(read.failed_source_uses);
        Ok(())
    }
}

/// Applies unfiltered variant decisions to the selected physical Items.
pub(crate) fn project<'source>(
    input: &OriginalCatalogInput<'source, 'source>,
    items: &mut [Item<'source>],
    cancel: Option<&CancelToken>,
) -> Result<(), CatalogError> {
    let mut selection = Selection::default();
    for item in items.iter() {
        checkpoint(cancel)?;
        selection.include(index(item)?, item.variant_components);
    }
    let mut variants = selection.prepare(input, cancel)?;
    for item in items {
        checkpoint(cancel)?;
        variants.apply(item)?;
    }
    Ok(())
}

fn index(item: &Item<'_>) -> Result<u32, CatalogError> {
    Ok(item
        .source
        .source()
        .record_index()
        .value()
        .copied()
        .ok_or(ExportAccountingError::MissingFieldInspection)?)
}

struct VariantRead {
    decision: VariantDecision,
    failed_source_uses: Vec<SourceUseRef>,
}

struct Cohort<'source> {
    selection: Selection<'source>,
    variants: HashMap<u32, VariantRead>,
    bases: VariantBases<'source, ItemKey<'source>>,
    group_origins: HashMap<ItemKey<'source>, GroupComparison>,
    failed_stats: HashMap<ItemComponentKey<'source>, ComparisonInputs>,
    census_evidence: ComparisonInputs,
    uncertain_types: HashMap<&'source str, ComparisonInputs>,
    requested_types: HashSet<&'source str>,
}

/// Reads the canonical unfiltered Item candidates required by the requested owners.
fn read<'source>(
    input: &OriginalCatalogInput<'source, 'source>,
    selection: Selection<'source>,
    cancel: Option<&CancelToken>,
) -> Result<HashMap<u32, VariantRead>, CatalogError> {
    if selection.owners.is_empty() {
        return Ok(HashMap::new());
    }
    let requested_types = selection
        .components
        .iter()
        .copied()
        .map(ItemComponentKey::kind)
        .collect();
    let mut state = Cohort {
        variants: HashMap::with_capacity(selection.owners.len()),
        selection,
        bases: VariantBases::new(),
        group_origins: HashMap::new(),
        failed_stats: HashMap::new(),
        census_evidence: ComparisonInputs::default(),
        uncertain_types: HashMap::new(),
        requested_types,
    };
    let uses = &input.origins().uses;
    let mut trees = TreeBuilder::new();
    if state.selection.components.is_empty() {
        let mut owners: Vec<_> = state.selection.owners.iter().copied().collect();
        owners.sort_unstable();
        for (offset, index) in owners.into_iter().enumerate() {
            checkpoint(cancel)?;
            let record = input
                .forge()
                .record(index)
                .ok_or(ExportAccountingError::MissingPhysicalReferenceTarget { index })?;
            state.observe(input, &record, &mut trees, cancel)?;
            catalog_origins::compact_record_use_batch(uses, offset + 1, cancel)?;
        }
        return state.finish(input, None, cancel);
    }
    let mut inspected_headers = 0;
    for record in input.forge().records() {
        checkpoint(cancel)?;
        state.observe(input, &record, &mut trees, cancel)?;
        inspected_headers += 1;
        catalog_origins::compact_record_use_batch(uses, inspected_headers, cancel)?;
    }
    state.finish(input, Some(inspected_headers), cancel)
}

impl<'source> Cohort<'source> {
    fn observe(
        &mut self,
        input: &OriginalCatalogInput<'source, 'source>,
        record: &Record<'source>,
        trees: &mut TreeBuilder<'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        let header = inputs::admission(input, record);
        let selected = self.selection.owners.contains(&record.index());
        match header.selection {
            Ok(Some(Selected::Entity(Kind::Items))) => {}
            Err(_) => {
                let failed = inputs::observe_header(input, record, header.uses, false)?;
                self.retain_local(input, record, selected, &failed)?;
                return self.census_evidence.push(failed);
            }
            Ok(None)
                if header
                    .uses
                    .iter()
                    .any(|(_, role)| *role == SourceUseRole::Attempted) =>
            {
                let exclusion = inputs::observe_header(input, record, header.uses, true)?;
                if let Comparison::Checked(exclusion) = exclusion {
                    self.census_evidence.push(Comparison::Checked(
                        VariantEvidence::from_origin(exclusion.origin),
                    ))?;
                }
                return Ok(());
            }
            _ => return Ok(()),
        }
        let tree = match trees.build(record) {
            Ok(tree) => tree,
            Err(DataForgeError::ObservationStopped) => return Err(CatalogError::Cancelled),
            Err(_) => {
                let failed = inputs::failed_body(input, record, header.uses)?;
                self.retain_local(input, record, selected, &failed)?;
                return self.census_evidence.push(failed);
            }
        };
        let candidate = CandidateRead {
            record,
            tree: &tree,
            admission: header.uses,
        };
        match item_variant::read_component_key(&tree) {
            ComponentKeyRead::Comparable(key)
                if selected || self.selection.components.contains(&key) =>
            {
                self.compare(input, candidate, trees, key, cancel)
            }
            ComponentKeyRead::Comparable(_) => Ok(()),
            ComponentKeyRead::Ineligible | ComponentKeyRead::UnresolvedLinks if !selected => Ok(()),
            status => self.observe_incomplete_key(input, candidate, status, cancel),
        }
    }

    fn observe_incomplete_key(
        &mut self,
        input: &OriginalCatalogInput<'source, 'source>,
        candidate: CandidateRead<'_, 'source>,
        status: ComponentKeyRead<'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        let CandidateRead {
            record,
            tree,
            admission,
        } = candidate;
        let selected = self.selection.owners.contains(&record.index());
        let known_type = item_variant::known_item_type(tree);
        if !selected && known_type.is_some_and(|kind| !self.requested_types.contains(kind)) {
            return Ok(());
        }
        let scope = input.record_scope(record, tree)?;
        let originals = OriginalFlowFields::read(&scope, cancel)?;
        let components = item_variant::capture_component_key(tree, &originals, status)?;
        let header = inputs::observe_header(input, record, admission, true)?;
        let known = Comparison::join(&input.origins().uses, [&header, &components])?;
        self.retain_local(input, record, selected, &known)?;
        if matches!(status, ComponentKeyRead::Unavailable) {
            let affected = known_type.map_or(&mut self.census_evidence, |kind| {
                self.uncertain_types.entry(kind).or_default()
            });
            affected.push(known)?;
        }
        Ok(())
    }

    fn compare(
        &mut self,
        input: &OriginalCatalogInput<'source, 'source>,
        candidate: CandidateRead<'_, 'source>,
        trees: &mut TreeBuilder<'source>,
        component_key: ItemComponentKey<'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        let CandidateRead {
            record,
            tree,
            admission,
        } = candidate;
        let selected = self.selection.owners.contains(&record.index());
        let scope = input.record_scope(record, tree)?;
        let originals = OriginalFlowFields::read(&scope, cancel)?;
        let components = item_variant::capture_component_key(
            tree,
            &originals,
            ComponentKeyRead::Comparable(component_key),
        )?;
        let header = inputs::observe_header(input, record, admission, true)?;
        let stats = item_stats::read_scoped(input, record, tree, &originals, trees, cancel)?;
        let uses = &input.origins().uses;
        let operands = Comparison::join(uses, [&components, &stats.comparison, &header])?;
        if !operands.readable() {
            self.retain_local(input, record, selected, &operands)?;
            return self
                .failed_stats
                .entry(component_key)
                .or_default()
                .push(operands);
        }
        let Some(key) = component_key.with_stats(stats.stats.as_ref()) else {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        };
        let rank = read_item_purchase_rank(input, tree, &originals)?;
        let comparison = operands.with_rank(uses, &rank)?;
        let member = VariantMember {
            guid: CatalogGuid(record.guid()),
            record_index: record.index(),
        };
        if comparison.readable()
            && let Some(purchase) = rank.value()
        {
            self.bases.observe(
                key,
                VariantRank {
                    member,
                    class_name: record_fields::class_name(tree),
                    playability: (*purchase == PurchaseRank::Player).then_some(Playability::Player),
                },
            );
        }
        self.group_origins
            .entry(key)
            .or_insert_with(|| GroupComparison::new(record.index()))
            .observe(member, selected, comparison)
    }

    fn retain_local(
        &mut self,
        input: &OriginalCatalogInput<'_, '_>,
        record: &Record<'source>,
        selected: bool,
        evidence: &Comparison,
    ) -> Result<(), CatalogError> {
        if selected {
            self.variants
                .insert(record.index(), finishing::local_variant(input, evidence)?);
        }
        Ok(())
    }
}

struct CandidateRead<'read, 'source> {
    record: &'read Record<'source>,
    tree: &'read RecordTree<'source>,
    admission: Vec<(RecordHeaderInput, SourceUseRole)>,
}
