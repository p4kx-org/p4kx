// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, DataForge, Record};

use super::{CatalogRecordCoverage, CatalogRecordSelection};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::unlocalized_record_query::plan::{
    self as record_plan, OrderedOwnerPlan, Owner, Plan,
};
use crate::catalog_query_session;
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::catalog_table::CatalogTable;
use crate::catalog_template_modules::mission_owner_definition::{self, MissionOwnerDefinition};
use crate::guid_text::{self, CatalogGuid};
use crate::mission_flow_owner::FlowOwnerKind;
use crate::record_read::{self, RecordAdmission};
use crate::{CatalogError, Kind};

pub(in crate::build::catalog_queries) fn plan<'source>(
    forge: &'source DataForge<'source>,
    kind: Kind,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
) -> Result<OrderedOwnerPlan<'source>, CatalogError> {
    OrderedOwnerPlan::select(forge, selection, cancel, |record, coverage| {
        admits(record, kind, selection, coverage)
    })
}

pub(in crate::build::catalog_queries) fn read_owners<'source>(
    forge: &'source DataForge<'source>,
    kind: Kind,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
) -> Result<Plan<'source>, CatalogError> {
    let mut plan = Plan::read_with(forge, selection, cancel, None, |record, _, coverage| {
        Ok(admits(record, kind, selection, coverage))
    })?;
    guid_text::sort_by_guid(&mut plan.owners, |owner| CatalogGuid(owner.record.guid()));
    Ok(plan)
}

pub(in crate::build::catalog_queries) fn admits(
    record: &Record<'_>,
    kind: Kind,
    selection: CatalogRecordSelection,
    coverage: &mut CatalogRecordCoverage,
) -> bool {
    if matches!(selection, CatalogRecordSelection::RecordIndex(_)) {
        return record_plan::rule_allows(record, kind.records(), coverage);
    }
    match record_read::classify(record, kind) {
        Ok(RecordAdmission::Selected) => true,
        Ok(RecordAdmission::Leftover) => {
            coverage.skipped_leftovers += 1;
            false
        }
        Ok(RecordAdmission::Other) => false,
        Err(_) => {
            coverage.unreadable_headers.push(record.index());
            false
        }
    }
}

pub(super) fn read<'source, Row: From<MissionOwnerDefinition<'source>>>(
    forge: &DataForge<'_>,
    plan: OrderedOwnerPlan<'source>,
    input: &OriginalCatalogInput<'_, 'source>,
    family: FlowOwnerKind,
    cancel: Option<&CancelToken>,
) -> Result<(CatalogTable<Row>, CatalogRecordCoverage), CatalogError> {
    let (rows, coverage) = plan.project(cancel, |owner, coverage| {
        let read = read_owner(input, owner, coverage, family, cancel)?;
        if input.collects_evidence() {
            input
                .origins()
                .uses
                .compact_record_uses(|| catalog_query_session::checkpoint(cancel))?;
        }
        Ok(Row::from(read.value))
    })?;
    let original = family.catalog_kind().records().type_name;
    Ok((CatalogTable::new(forge, &[original], rows), coverage))
}

pub(super) fn read_owner<'source>(
    input: &OriginalCatalogInput<'_, 'source>,
    Owner { record, tree }: Owner<'source>,
    coverage: &mut CatalogRecordCoverage,
    family: FlowOwnerKind,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<MissionOwnerDefinition<'source>>, CatalogError> {
    let read = mission_owner_definition::read_selected(input, &record, &tree, family, cancel)?;
    if input.collects_evidence() && !read.selection_complete {
        coverage.incomplete_fields.push(record.index());
    }
    Ok(read)
}
