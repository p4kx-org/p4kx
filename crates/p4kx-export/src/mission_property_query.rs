// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Scoped reads of original Template and Broker property and flow declarations.

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForge, DataForgeEntry, EvidenceStatus, Record, RecordTree,
    SourceInventory,
};

use super::mission_definitions;
use super::unlocalized_record_query::plan::Owner;
use super::{
    CatalogLanguageSelection, CatalogRecordCoverage, CatalogRecordSelection, ValueSelection,
    ValuesOnly,
};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_query_session::{self, CatalogQuerySession, ParsedCatalogQueries};
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_table::DatasetAvailability;
use crate::catalog_template_modules::template_prepared_owner::{PreparedOwner, SelectedOwner};
use crate::mission_flow_owner::FlowOwnerKind;
use crate::template_configuration::DeclarationOutput;

#[path = "mission_property_visit.rs"]
mod visit;
pub use visit::{
    MissionPropertyOwnerSnapshot, MissionPropertyOwnerValues, MissionPropertyValueSummary,
    MissionPropertyVisitSummary, visit_mission_properties, visit_mission_properties_from,
};

const OWNER_KINDS: [FlowOwnerKind; 2] = [
    FlowOwnerKind::ContractTemplate,
    FlowOwnerKind::MissionBrokerEntry,
];

pub use crate::mission_flow_owner::{MissionFlowOwnerRef, PhysicalFlowOwner};
pub use crate::source_value_catalog::{SourceField, SourceNode, SourcePayload, SourceValueRef};
pub use crate::template_configuration::{
    FlowSelection, MissionFlowConfiguration, MissionPropertyConfiguration, PropertySelection,
};
pub use crate::template_source::{
    OriginalFieldPosition, TemplateSource, TemplateSourceRoot, TemplateSourceValue,
};
pub use crate::template_source_refs::{DeclarationBinding, SourceFieldRef};

/// The original owner family of a mission property declaration.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum MissionPropertyOwnerFamily {
    /// Original `ContractTemplate` Records.
    ContractTemplates,
    /// Original `MissionBrokerEntry` Records.
    MissionBrokerEntries,
}

impl MissionPropertyOwnerFamily {
    const fn kind(self) -> FlowOwnerKind {
        match self {
            Self::ContractTemplates => FlowOwnerKind::ContractTemplate,
            Self::MissionBrokerEntries => FlowOwnerKind::MissionBrokerEntry,
        }
    }
}

/// The owner family and physical Record selection of a mission property query.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct MissionPropertySelection {
    /// The original configuration owner family.
    pub family: MissionPropertyOwnerFamily,
    /// The selected Records within the family.
    pub records: CatalogRecordSelection,
}

impl MissionPropertySelection {
    /// Selects physical Records within one original owner family.
    #[must_use]
    pub const fn new(family: MissionPropertyOwnerFamily, records: CatalogRecordSelection) -> Self {
        Self { family, records }
    }
}

/// The original source arena referenced by an owner's property and flow rows.
#[derive(Debug)]
#[non_exhaustive]
pub struct MissionPropertySource<'source> {
    /// The exact original Record that owns the arena.
    pub owner: MissionFlowOwnerRef,
    /// The canonical original source arena of the definition.
    pub arena: TemplateSource<'source>,
}

/// Canonical property and flow rows and their original source closure.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct MissionPropertySnapshot<'source> {
    /// The installed Archive Build, when available.
    pub build: Option<Build>,
    /// Availability of the original configuration source families.
    pub availability: DatasetAvailability,
    /// Selected rows in canonical owner GUID and physical declaration order.
    pub rows: Vec<MissionPropertyConfiguration>,
    /// Selected flow rows in canonical owner GUID and physical declaration order.
    pub flows: Vec<MissionFlowConfiguration>,
    /// The selected owners' canonical source arenas in matching order.
    pub sources: Vec<MissionPropertySource<'source>>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Selected Record and field coverage.
    pub coverage: CatalogRecordCoverage,
}

/// Supplies canonical mission property and flow declarations with each owner's original arena.
/// Publish consumer-owned changes after this function returns successfully.
///
/// # Errors
/// Returns input, source evidence, Archive change or cancellation errors.
pub fn with_mission_properties<T>(
    archive: &Archive,
    selection: MissionPropertySelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(MissionPropertySnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .with_mission_properties(selection, cancel, inspect)
}

/// Supplies mission property declarations using a decoded Entry of the same Archive.
///
/// # Errors
/// Returns query errors or an origin mismatch for a foreign Entry.
pub fn with_mission_properties_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: MissionPropertySelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(MissionPropertySnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .with_mission_properties(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies canonical mission properties through the retained Archive session.
    ///
    /// # Errors
    /// Returns the errors of [`with_mission_properties`].
    pub fn with_mission_properties<T>(
        &self,
        selection: MissionPropertySelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MissionPropertySnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_mission_properties(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies canonical mission properties through the parsed DataForge view.
    ///
    /// # Errors
    /// Returns the errors of [`with_mission_properties`].
    pub fn with_mission_properties<T>(
        &self,
        selection: MissionPropertySelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MissionPropertySnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            let origins = entry.records(archive)?;
            let input = OriginalCatalogInput::new(forge, &origins);
            let batch = read(&input, selection, cancel)?;
            let snapshot = MissionPropertySnapshot {
                build: archive.build().cloned(),
                availability: availability(forge),
                rows: batch.rows,
                flows: batch.flows,
                sources: batch.sources,
                source_inventory: origins
                    .uses
                    .finish_with(|| catalog_query_session::checkpoint(cancel))?,
                coverage: batch.coverage,
            };
            Ok(inspect(snapshot))
        })
    }
}

/// Authored property and flow declarations with their owner-local source arenas.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct MissionPropertyValues<'source> {
    /// The installed Archive Build, when available.
    pub build: Option<Build>,
    /// Availability of the configuration sources.
    pub availability: DatasetAvailability,
    /// Properties in owner GUID and declaration order.
    pub rows: Vec<MissionPropertyConfiguration>,
    /// Flows in owner GUID and declaration order.
    pub flows: Vec<MissionFlowConfiguration>,
    /// Original source arenas in the same owner order.
    pub sources: Vec<MissionPropertySource<'source>>,
    /// Physical selection failures and exclusions.
    pub selection: ValueSelection,
    /// Field origins and dependencies remain unassessed.
    pub evidence: EvidenceStatus,
}

impl ValuesOnly<'_, '_> {
    /// Supplies mission declarations and their original arenas without field evidence.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_mission_properties<T>(
        &self,
        selection: MissionPropertySelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MissionPropertyValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let origins = entry.record_values(archive)?;
            let input = OriginalCatalogInput::new(forge, &origins);
            let batch = read(&input, selection, cancel)?;
            let values = MissionPropertyValues {
                build: archive.build().cloned(),
                availability: availability(forge),
                rows: batch.rows,
                flows: batch.flows,
                sources: batch.sources,
                selection: ValueSelection::physical(batch.coverage),
                evidence: EvidenceStatus::Unassessed,
            };
            catalog_query_session::checkpoint(cancel)?;
            Ok(inspect(values))
        })
    }
}

struct PropertyBatch<'source> {
    rows: Vec<MissionPropertyConfiguration>,
    flows: Vec<MissionFlowConfiguration>,
    sources: Vec<MissionPropertySource<'source>>,
    coverage: CatalogRecordCoverage,
}

fn read<'source>(
    input: &OriginalCatalogInput<'source, 'source>,
    selection: MissionPropertySelection,
    cancel: Option<&CancelToken>,
) -> Result<PropertyBatch<'source>, CatalogError> {
    let forge = input.forge();
    let family = selection.family.kind();
    let plan =
        mission_definitions::owner_plan(forge, family.catalog_kind(), selection.records, cancel)?;
    let mut rows = Vec::new();
    let mut flows = Vec::new();
    let (sources, coverage) = plan.project(cancel, |Owner { record, tree }, coverage| {
        let scoped = read_owner(input, family, &record, &tree, cancel)?;
        if input.collects_evidence() && !scoped.complete {
            coverage.incomplete_fields.push(record.index());
        }
        rows.extend(scoped.rows);
        flows.extend(scoped.flows);
        Ok(scoped.source)
    })?;
    Ok(PropertyBatch {
        rows,
        flows,
        sources,
        coverage,
    })
}

fn availability(forge: &DataForge<'_>) -> DatasetAvailability {
    DatasetAvailability::from_source_declarations(forge, |name| {
        OWNER_KINDS
            .iter()
            .any(|family| family.catalog_kind().records().type_name == name)
    })
}

struct OwnerRows<'source> {
    rows: Vec<MissionPropertyConfiguration>,
    flows: Vec<MissionFlowConfiguration>,
    source: MissionPropertySource<'source>,
    complete: bool,
}

fn read_owner<'source>(
    input: &OriginalCatalogInput<'_, 'source>,
    family: FlowOwnerKind,
    record: &Record<'source>,
    tree: &RecordTree<'source>,
    cancel: Option<&CancelToken>,
) -> Result<OwnerRows<'source>, CatalogError> {
    let scope = input.record_scope(record, tree)?;
    let fields = OriginalFlowFields::read(&scope, cancel)?;
    let SelectedOwner {
        declarations: (rows, flows),
        source: arena,
        complete,
    } = PreparedOwner::project(&fields, family, |prepared| {
        let (rows, _) = crate::template_property_configuration_read::project(
            &prepared.members,
            &prepared.plan.objectives,
            family,
            DeclarationOutput::Rows,
        )?;
        let (flows, _) = crate::template_flow_configuration_read::project(
            &prepared.members,
            &prepared.plan,
            family,
            DeclarationOutput::Rows,
        )?;
        Ok((rows, flows))
    })?;
    Ok(OwnerRows {
        rows,
        flows,
        source: MissionPropertySource {
            owner: MissionFlowOwnerRef::read(&fields, family)?,
            arena,
        },
        complete,
    })
}
