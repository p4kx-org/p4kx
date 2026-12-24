// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForge, DataForgeEntry, EvidenceStatus, Record,
    SourceInventory, SourceUses, TreeBuilder,
};

use super::{
    MissionFlowConfiguration, MissionPropertyConfiguration, MissionPropertySource, OWNER_KINDS,
    OwnerRows,
};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_queries::unlocalized_record_query::plan;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    ParsedCatalogQueries, ValueSelection, ValuesOnly,
};
use crate::catalog_query_session;
use crate::catalog_table::DatasetAvailability;
use crate::guid_text::CatalogGuid;
use crate::mission_flow_owner::FlowOwnerKind;
use crate::record_read::{RecordAdmission, classify};

/// One physical mission owner's original arena, property rows and flow rows.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct MissionPropertyOwnerSnapshot<'source> {
    /// Property rows in the owner's canonical declaration order.
    pub rows: Vec<MissionPropertyConfiguration>,
    /// Flow rows in the owner's canonical declaration order.
    pub flows: Vec<MissionFlowConfiguration>,
    /// The physical owner and the original arena referenced by both tables.
    pub source: MissionPropertySource<'source>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Whether the original fields and required flow interpretation meet Normal projection rules.
    pub fields_complete: bool,
}

/// The terminal coverage of both original mission configuration tables.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct MissionPropertyVisitSummary {
    /// The installed Archive Build, when available.
    pub build: Option<Build>,
    /// Availability shared by both original configuration tables.
    pub availability: DatasetAvailability,
    /// The number of readable physical owners supplied.
    pub owner_count: usize,
    /// The number of property rows supplied.
    pub property_count: usize,
    /// The number of flow rows supplied.
    pub flow_count: usize,
    /// Original owner admission and read coverage.
    pub coverage: CatalogRecordCoverage,
}

/// Visits Template owners then Broker owners in canonical GUID order, preserving physical ties.
/// Stage consumer changes until the visit succeeds and its coverage meets the caller's requirements.
///
/// # Errors
///
/// Returns input, Archive-change, cancellation or visitor errors.
pub fn visit_mission_properties<E: From<CatalogError>>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    visit: impl for<'source> FnMut(&MissionPropertyOwnerSnapshot<'source>) -> Result<(), E>,
) -> Result<MissionPropertyVisitSummary, E> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .visit_mission_properties(selection, cancel, visit)
}

/// Visits original mission owners from a previously decoded Entry of the same Archive.
///
/// # Errors
///
/// Returns query or visitor errors, including a mismatch for a foreign Entry.
pub fn visit_mission_properties_from<E: From<CatalogError>>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    visit: impl for<'source> FnMut(&MissionPropertyOwnerSnapshot<'source>) -> Result<(), E>,
) -> Result<MissionPropertyVisitSummary, E> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .visit_mission_properties(selection, cancel, visit)
}

impl CatalogQuerySession<'_> {
    /// Visits the selected original mission configuration owners in this session.
    ///
    /// # Errors
    ///
    /// Returns query or visitor errors.
    pub fn visit_mission_properties<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        visit: impl for<'source> FnMut(&MissionPropertyOwnerSnapshot<'source>) -> Result<(), E>,
    ) -> Result<MissionPropertyVisitSummary, E> {
        self.parsed(cancel)?
            .visit_mission_properties(selection, cancel, visit)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Visits selected original mission configuration owners in the parsed DataForge.
    ///
    /// # Errors
    /// Returns query or visitor errors.
    pub fn visit_mission_properties<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        mut visit: impl for<'source> FnMut(&MissionPropertyOwnerSnapshot<'source>) -> Result<(), E>,
    ) -> Result<MissionPropertyVisitSummary, E> {
        self.project_fallible(cancel, |archive, entry, forge| {
            visit_owners(
                archive,
                forge,
                selection,
                cancel,
                || entry.records(archive),
                |scoped, uses| {
                    let snapshot = MissionPropertyOwnerSnapshot {
                        rows: scoped.rows,
                        flows: scoped.flows,
                        source: scoped.source,
                        source_inventory: uses
                            .finish_with(|| catalog_query_session::checkpoint(cancel))?,
                        fields_complete: scoped.complete,
                    };
                    catalog_query_session::checkpoint(cancel)?;
                    visit(&snapshot)
                },
            )
        })
    }
}

/// The property and flow declarations of a single physical owner.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct MissionPropertyOwnerValues<'source> {
    /// Property rows in declaration order.
    pub rows: Vec<MissionPropertyConfiguration>,
    /// Flow rows in declaration order.
    pub flows: Vec<MissionFlowConfiguration>,
    /// Owner identity and arena referenced by both sets of rows.
    pub source: MissionPropertySource<'source>,
    /// Field origins and dependencies remain unassessed.
    pub evidence: EvidenceStatus,
}

/// Physical selection and counts for a values-only property visit.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct MissionPropertyValueSummary {
    /// The installed Archive Build, when available.
    pub build: Option<Build>,
    /// Availability of the configuration sources.
    pub availability: DatasetAvailability,
    /// Number of readable owners supplied.
    pub owner_count: usize,
    /// Number of property rows supplied.
    pub property_count: usize,
    /// Number of flow rows supplied.
    pub flow_count: usize,
    /// Physical selection failures and exclusions.
    pub selection: ValueSelection,
    /// Field origins and dependencies remain unassessed.
    pub evidence: EvidenceStatus,
}

impl ValuesOnly<'_, '_> {
    /// Visits one original property and flow owner at a time without field evidence.
    ///
    /// # Errors
    /// Returns input, Archive-change, cancellation or visitor errors.
    pub fn visit_mission_properties<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        mut visit: impl for<'source> FnMut(&MissionPropertyOwnerValues<'source>) -> Result<(), E>,
    ) -> Result<MissionPropertyValueSummary, E> {
        self.parsed
            .project_fallible(cancel, |archive, entry, forge| {
                let summary = visit_owners(
                    archive,
                    forge,
                    selection,
                    cancel,
                    || entry.record_values(archive),
                    |scoped, _| {
                        catalog_query_session::checkpoint(cancel)?;
                        visit(&MissionPropertyOwnerValues {
                            rows: scoped.rows,
                            flows: scoped.flows,
                            source: scoped.source,
                            evidence: EvidenceStatus::Unassessed,
                        })
                    },
                )?;
                Ok(MissionPropertyValueSummary {
                    build: summary.build,
                    availability: summary.availability,
                    owner_count: summary.owner_count,
                    property_count: summary.property_count,
                    flow_count: summary.flow_count,
                    selection: ValueSelection::physical(summary.coverage),
                    evidence: EvidenceStatus::Unassessed,
                })
            })
    }
}

fn visit_owners<'source, E: From<CatalogError>>(
    archive: &Archive,
    forge: &'source DataForge<'source>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    open: impl Fn() -> Result<CatalogOrigins, CatalogError>,
    mut visit: impl FnMut(OwnerRows<'source>, &SourceUses) -> Result<(), E>,
) -> Result<MissionPropertyVisitSummary, E> {
    let mut summary = MissionPropertyVisitSummary {
        build: archive.build().cloned(),
        availability: super::availability(forge),
        owner_count: 0,
        property_count: 0,
        flow_count: 0,
        coverage: CatalogRecordCoverage::default(),
    };
    let records = select_owners(forge, selection, cancel, &mut summary.coverage)?;
    let mut trees = TreeBuilder::new();
    for OwnerHeader { family, record, .. } in records {
        catalog_query_session::checkpoint(cancel)?;
        let Some(owner) = plan::read_owner(&mut trees, &record, &mut summary.coverage)? else {
            continue;
        };
        let origins = open()?;
        let input = OriginalCatalogInput::new(forge, &origins);
        let scoped = super::read_owner(&input, family, &owner.record, &owner.tree, cancel)?;
        if input.collects_evidence() && !scoped.complete {
            summary.coverage.incomplete_fields.push(record.index());
        }
        let properties = scoped.rows.len();
        let flows = scoped.flows.len();
        visit(scoped, &origins.uses)?;
        summary.owner_count += 1;
        summary.property_count += properties;
        summary.flow_count += flows;
    }
    Ok(summary)
}

struct OwnerHeader<'source> {
    family_index: usize,
    family: FlowOwnerKind,
    record: Record<'source>,
}

fn select_owners<'source>(
    forge: &'source DataForge<'source>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    coverage: &mut CatalogRecordCoverage,
) -> Result<Vec<OwnerHeader<'source>>, CatalogError> {
    let mut records = Vec::new();
    selection.for_each(forge, cancel, |record| {
        if let Some(header) = selected_header(record, coverage) {
            records.push(header);
        }
        Ok(())
    })?;
    records.sort_by_cached_key(|header| {
        (
            header.family_index,
            CatalogGuid(header.record.guid()).text(),
        )
    });
    Ok(records)
}

fn selected_header<'source>(
    record: &Record<'source>,
    coverage: &mut CatalogRecordCoverage,
) -> Option<OwnerHeader<'source>> {
    if record.record_path().is_ok_and(|path| {
        !OWNER_KINDS
            .iter()
            .any(|family| family.catalog_kind().records().matches_path(path))
    }) {
        return None;
    }
    let Ok(source_type) = record.type_name() else {
        coverage.unreadable_headers.push(record.index());
        return None;
    };
    let (family_index, family) = OWNER_KINDS
        .into_iter()
        .enumerate()
        .find(|(_, family)| family.catalog_kind().records().type_name == source_type)?;
    match classify(record, family.catalog_kind()) {
        Ok(RecordAdmission::Selected) => {
            return Some(OwnerHeader {
                family_index,
                family,
                record: *record,
            });
        }
        Ok(RecordAdmission::Leftover) => coverage.skipped_leftovers += 1,
        Ok(RecordAdmission::Other) => {}
        Err(_) => coverage.unreadable_headers.push(record.index()),
    }
    None
}
