// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, DataForge, RecordTree};

use super::{
    MissionDefinitionFamily, MissionDefinitionRows, MissionDefinitionSelection, owner_definitions,
};
use crate::CatalogError;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_queries::CatalogRecordCoverage;
use crate::catalog_queries::unlocalized_record_query::plan::{OrderedOwnerPlan, Plan};
use crate::catalog_query_session;
use crate::catalog_table::{CatalogTable, DatasetAvailability};
use crate::catalog_v3::mission_scenario_definition;
use crate::catalog_v3::mission_sources::{item_definition, module_declaration};
use crate::catalog_v3::prepared_definition::PreparedDefinition;
use crate::mission_flow_owner::FlowOwnerKind;
use crate::record_observation::RecordObservation;
use crate::source_fields::FieldError;

pub(super) enum DefinitionPlan<'source> {
    Scenarios(Plan<'source>),
    Modules(Plan<'source>),
    Items(Plan<'source>),
    ContractTemplates(OrderedOwnerPlan<'source>),
    MissionBrokerEntries(OrderedOwnerPlan<'source>),
}

impl<'source> DefinitionPlan<'source> {
    pub(super) fn select(
        forge: &'source DataForge<'source>,
        selection: MissionDefinitionSelection,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        let kind = selection.family.kind();
        let prepared = || Plan::read(forge, kind, selection.records, cancel, None);
        let ordered = || owner_definitions::plan(forge, kind, selection.records, cancel);
        Ok(match selection.family {
            MissionDefinitionFamily::Scenarios => Self::Scenarios(prepared()?),
            MissionDefinitionFamily::Modules => Self::Modules(prepared()?),
            MissionDefinitionFamily::Items => Self::Items(prepared()?),
            MissionDefinitionFamily::ContractTemplates => Self::ContractTemplates(ordered()?),
            MissionDefinitionFamily::MissionBrokerEntries => Self::MissionBrokerEntries(ordered()?),
        })
    }
}

pub(super) struct DefinitionRows<'source> {
    pub(super) availability: DatasetAvailability,
    pub(super) rows: MissionDefinitionRows<'source>,
    pub(super) coverage: CatalogRecordCoverage,
}

pub(super) fn read_rows<'source>(
    plan: DefinitionPlan<'source>,
    forge: &DataForge<'_>,
    projection: &CatalogProjection<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<DefinitionRows<'source>, CatalogError> {
    let result = match plan {
        DefinitionPlan::Scenarios(plan) => {
            let read = mission_scenario_definition::read;
            let (rows, coverage) = prepared(plan, projection, cancel, read)?;
            split(
                (mission_scenario_definition::table(forge, rows), coverage),
                MissionDefinitionRows::Scenarios,
            )
        }
        DefinitionPlan::Modules(plan) => {
            let read = module_declaration::read;
            let (rows, coverage) = prepared(plan, projection, cancel, read)?;
            split(
                (module_declaration::table(forge, rows), coverage),
                MissionDefinitionRows::Modules,
            )
        }
        DefinitionPlan::Items(plan) => {
            let read = item_definition::read;
            let (rows, coverage) = prepared(plan, projection, cancel, read)?;
            split(
                (item_definition::table(forge, rows), coverage),
                MissionDefinitionRows::Items,
            )
        }
        DefinitionPlan::ContractTemplates(plan) => split(
            owner_definitions::read(
                forge,
                plan,
                projection.original(),
                FlowOwnerKind::ContractTemplate,
                cancel,
            )?,
            MissionDefinitionRows::ContractTemplates,
        ),
        DefinitionPlan::MissionBrokerEntries(plan) => split(
            owner_definitions::read(
                forge,
                plan,
                projection.original(),
                FlowOwnerKind::MissionBrokerEntry,
                cancel,
            )?,
            MissionDefinitionRows::MissionBrokerEntries,
        ),
    };
    Ok(result)
}

fn split<'source, Row>(
    (table, coverage): (CatalogTable<Row>, CatalogRecordCoverage),
    select: impl FnOnce(Vec<Row>) -> MissionDefinitionRows<'source>,
) -> DefinitionRows<'source> {
    DefinitionRows {
        availability: table.availability,
        rows: select(table.rows),
        coverage,
    }
}

fn prepared<'source, Row>(
    plan: Plan<'source>,
    projection: &CatalogProjection<'_, 'source>,
    cancel: Option<&CancelToken>,
    mut read: impl FnMut(
        &RecordTree<'source>,
        &CatalogProjection<'_, 'source>,
        &RecordObservation<'_, 'source>,
        Option<&CancelToken>,
    )
        -> Result<(PreparedDefinition<'source, Row>, Vec<FieldError>), CatalogError>,
) -> Result<(Vec<PreparedDefinition<'source, Row>>, CatalogRecordCoverage), CatalogError> {
    let Plan {
        owners,
        mut coverage,
    } = plan;
    let mut rows = Vec::with_capacity(owners.len());
    for owner in owners {
        catalog_query_session::checkpoint(cancel)?;
        let observed = RecordObservation::project(projection.original(), &owner.record)?;
        let (row, notes) = read(&owner.tree, projection, &observed, cancel)?;
        if projection.original().collects_evidence()
            && notes
                .iter()
                .any(|note| note.description().issue.blocks_projection())
        {
            coverage.incomplete_fields.push(owner.record.index());
        }
        rows.push(row);
    }
    Ok((rows, coverage))
}
