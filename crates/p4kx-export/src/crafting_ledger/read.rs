// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, DataForge, Filter, Record, TreeBuilder};

use crate::blueprint_rule_inputs::BlueprintRules;
use crate::catalog_read_failure::CatalogReadFailure;
use crate::crafting_scan;
use crate::crafting_warning::CraftingWarning;
use crate::export_diagnostic::ExportSourceRole;
use crate::export_ledger::{ExportLedger, SourceDisposition};
use crate::record_observation::RecordObservation;
use crate::{CatalogError, CatalogProgress, Kind};

use super::fault::Fault;
use super::projection::Piece;
use super::resource_scope::ResourceLinkScope;
use super::selection::{self, Action, ReadPolicy, Selection};
use super::{ReadCrafting, ReadMode};
use crate::catalog_v3::gameplay_property_catalog::GameplayPropertyInput;
use crate::catalog_v3::industry_modules::dismantle_process_definition::PreparedDismantleProcess;
use crate::quality_catalog::Step;

pub(super) struct Tracked<'f> {
    pub(super) piece: Option<Piece<'f>>,
    pub(super) blueprint_rules: BlueprintRules,
    pub(super) global: Option<crate::catalog_v3::crafting_global::PreparedCraftingGlobal<'f>>,
    pub(super) dismantle: Option<Box<PreparedDismantleProcess<'f>>>,
    pub(super) ledger: ExportLedger,
    pub(super) quality: Step<'f>,
    pub(super) gameplay: Option<GameplayPropertyInput<'f>>,
}

fn candidate<'f>(
    admission: &RecordObservation<'_, 'f>,
    error: &p4kx_extraction::DataForgeError,
    filter: Option<&Filter>,
) -> Result<Tracked<'f>, CatalogError> {
    let record = admission.record();
    let source = admission.source(
        selection::candidate_kind(record),
        ExportSourceRole::SelectionCandidate,
        SourceDisposition::ReadFailed,
    )?;
    let mut ledger = ExportLedger::default();
    ledger.observe(source);
    Ok(Tracked {
        piece: (!selection::outside(record, filter))
            .then(|| Piece::Failed(CatalogReadFailure::of(record, error))),
        ledger,
        quality: Step::default(),
        gameplay: None,
        blueprint_rules: BlueprintRules::failed_header(record),
        global: None,
        dismantle: None,
    })
}
pub(super) fn failure<'f>(
    selected: Selection,
    admission: &RecordObservation<'_, 'f>,
    fault: Fault<'_>,
    mut ledger: ExportLedger,
    filter: Option<&Filter>,
) -> Result<Tracked<'f>, CatalogError> {
    let record = admission.record();
    let mut source = selected
        .observation(admission, fault.disposition())?
        .diagnosed(fault.diagnosis());
    if selected.policy == ReadPolicy::SkipAfter {
        ledger.observe(selected.observation(admission, SourceDisposition::SkippedBeforeRead)?);
        source.role = ExportSourceRole::Dependency;
        ledger.reassign_inspection_role(
            selected.action.kind(),
            record.index(),
            selected.role,
            ExportSourceRole::Dependency,
        );
    }
    ledger.observe(source);
    Ok(Tracked {
        piece: fault
            .compatibility_failure(record, filter)
            .then(|| Piece::Failed(CatalogReadFailure::of(record, fault.error()))),
        ledger,
        quality: Step::default(),
        gameplay: None,
        blueprint_rules: BlueprintRules::default(),
        global: None,
        dismantle: None,
    })
}

fn one<'f>(
    trees: &mut TreeBuilder<'f>,
    record: &Record<'f>,
    filter: Option<&Filter>,
    cancel: Option<&CancelToken>,
    scope: ResourceLinkScope,
    mode: ReadMode<'_, 'f>,
) -> Result<Option<Tracked<'f>>, CatalogError> {
    if !scope.includes(record, filter) {
        return Ok(None);
    }
    let (selected, inventory) = mode.select(record, filter)?;
    let mut tracked = match selected {
        Ok(Some(selected)) => selected_record(trees, record, filter, cancel, mode, selected)?,
        Ok(None) if mode.origins().is_some() => Tracked {
            piece: None,
            ledger: ExportLedger::default(),
            quality: Step::default(),
            gameplay: None,
            blueprint_rules: BlueprintRules::default(),
            global: None,
            dismantle: None,
        },
        Ok(None) => return Ok(None),
        Err(error) => {
            let admission = mode.admission(record)?;
            let mut tracked = candidate(&admission, &error, filter)?;
            tracked.quality = mode.failed(record, None)?;
            tracked
        }
    };
    tracked.quality.inventory.append(&inventory)?;
    Ok(Some(tracked))
}

fn selected_record<'f>(
    trees: &mut TreeBuilder<'f>,
    record: &Record<'f>,
    filter: Option<&Filter>,
    cancel: Option<&CancelToken>,
    mode: ReadMode<'_, 'f>,
    selected: Selection,
) -> Result<Tracked<'f>, CatalogError> {
    let admission = mode.admission(record)?;
    let tree = match selected.build(trees, record) {
        Ok(Some(tree)) => tree,
        Ok(None) => {
            let mut ledger = ExportLedger::default();
            ledger.observe(selected.observation(&admission, SourceDisposition::SkippedBeforeRead)?);
            return Ok(Tracked {
                piece: Some(Piece::Skipped),
                ledger,
                quality: Step::default(),
                gameplay: None,
                blueprint_rules: BlueprintRules::default(),
                global: None,
                dismantle: None,
            });
        }
        Err(error) => {
            let mut tracked = failure(
                selected,
                &admission,
                Fault::Read(&error),
                ExportLedger::default(),
                filter,
            )?;
            tracked.quality = mode.failed(record, Some(selected.action))?;
            if mode.input().is_some() {
                match selected.action {
                    Action::Globals => {
                        tracked.blueprint_rules.defaults.unavailable = true;
                        tracked.blueprint_rules.item_exclusions.unavailable = true;
                    }
                    Action::Dismantle => tracked.blueprint_rules.process_unavailable = true,
                    _ => {}
                }
            }
            return Ok(tracked);
        }
    };
    super::project::tree(&admission, &tree, selected, mode, cancel, filter)
}

fn inventories(ledger: &mut ExportLedger) {
    for kind in [
        Kind::Blueprints,
        Kind::GameplayProperties,
        Kind::QualityDistributions,
        Kind::QualityQuantizations,
        Kind::BlueprintPools,
        Kind::DismantleProcesses,
    ] {
        ledger.inventory(kind);
    }
}

pub(crate) fn read<'f>(
    forge: &'f DataForge<'f>,
    filter: Option<&Filter>,
    cancel: Option<&CancelToken>,
    progress: Option<&(dyn Fn(CatalogProgress) + Sync)>,
) -> Result<ReadCrafting<'f>, CatalogError> {
    let records: Vec<_> = forge.records().collect();
    read_scoped(
        &records,
        filter,
        cancel,
        progress,
        ResourceLinkScope::AllResources,
        ReadMode::Interpreted,
    )
}

pub(crate) fn read_catalog<'f>(
    forge: &'f DataForge<'f>,
    filter: Option<&Filter>,
    cancel: Option<&CancelToken>,
    progress: Option<&(dyn Fn(CatalogProgress) + Sync)>,
    mode: ReadMode<'_, 'f>,
) -> Result<ReadCrafting<'f>, CatalogError> {
    let records: Vec<_> = forge.records().collect();
    let scope = ResourceLinkScope::catalog(&records, filter, cancel)?;
    read_scoped(&records, filter, cancel, progress, scope, mode)
}

pub(super) fn collect<'source, T: Send, F>(
    records: &[Record<'source>],
    cancel: Option<&CancelToken>,
    read: F,
) -> Result<Vec<T>, CatalogError>
where
    F: Fn(&mut TreeBuilder<'source>, &Record<'source>) -> Result<Option<T>, CatalogError> + Sync,
{
    use rayon::iter::{IntoParallelRefIterator, ParallelIterator};

    records
        .par_iter()
        .map_init(TreeBuilder::new, |trees, record| {
            crate::catalog_query_session::checkpoint(cancel)?;
            read(trees, record)
        })
        .filter_map(Result::transpose)
        .collect()
}

fn read_scoped<'f>(
    records: &[Record<'f>],
    filter: Option<&Filter>,
    cancel: Option<&CancelToken>,
    progress: Option<&(dyn Fn(CatalogProgress) + Sync)>,
    scope: ResourceLinkScope,
    mode: ReadMode<'_, 'f>,
) -> Result<ReadCrafting<'f>, CatalogError> {
    let tracked = collect(records, cancel, |trees, record| {
        one(trees, record, filter, cancel, scope, mode)
    })?;
    let mut result = super::assemble::assemble(tracked, mode.origins(), cancel)?;
    inventories(&mut result.ledger);
    finish(result, records, cancel, progress, mode)
}

pub(super) fn finish<'source>(
    mut result: ReadCrafting<'source>,
    records: &[Record<'source>],
    cancel: Option<&CancelToken>,
    progress: Option<&(dyn Fn(CatalogProgress) + Sync)>,
    mode: ReadMode<'_, 'source>,
) -> Result<ReadCrafting<'source>, CatalogError> {
    let search_rewards = if mode.input().is_some() {
        !result.pools.is_empty()
    } else {
        !result.data.pools.is_empty()
    };
    #[cfg(test)]
    let search_rewards = search_rewards && mode.searches_reward_sources();
    if search_rewards {
        let found = if let Some(input) = mode.input() {
            let wanted = result.pools.iter().map(|pool| pool.physical_guid).collect();
            crafting_scan::reward_sources_for(records, &wanted, input, cancel, progress)?
        } else {
            crafting_scan::reward_sources(records, &result.data.pools, cancel, progress)?
        };
        result.data.reward_sources = found.sources;
        result.reward_declarations = found.declarations;
        result.reward_numbers = found.numbers;
        result.ledger.merge(found.ledger);
        if found.unreadable > 0 {
            result
                .data
                .warnings
                .push(CraftingWarning::UnreadableRewardRecords(found.unreadable));
        }
    }
    let selected = result
        .blueprints
        .iter()
        .map(|row| row.unknown_range_types.as_slice());
    let interpreted = result
        .data
        .blueprints
        .iter()
        .map(|row| row.unknown_range_types.as_slice());
    if let Some(warning) = crate::crafting::unknown_ranges_warning(interpreted.chain(selected)) {
        result.data.warnings.push(warning);
    }
    let processes = result.data.live_dismantle().count();
    if processes > 1 {
        result
            .data
            .warnings
            .push(CraftingWarning::AmbiguousDismantle(processes));
    }
    Ok(result)
}
