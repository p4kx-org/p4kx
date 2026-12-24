// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{
    CancelToken, CanonicalReadObserver, DataForgeError, EvidenceMode, RecordTree, TreeBuilder,
};

use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::CatalogRecordCoverage;
use crate::catalog_query_session::checkpoint;
use crate::entity_selection::{self, Selected};
use crate::record_observation::RecordObservation;
use crate::resource_group::{self, Groups};
use crate::resource_memberships::{self, GroupGuids, MembershipValues};
use crate::scan_signature::{RADAR_GLOBAL_PARAMS, SignatureSlot};
use crate::{CatalogError, Kind};

/// A `ResourceType`'s reverse membership dependency prepared once on canonical demand.
#[derive(Default)]
pub(in crate::build::catalog_queries) struct Dependencies {
    groups: Option<Groups>,
    membership_values: Option<MembershipValues>,
    signature_slot: Option<SignatureSlot>,
    observer: Option<Arc<dyn CanonicalReadObserver>>,
    pub(in crate::build::catalog_queries) coverage: CatalogRecordCoverage,
}

impl Dependencies {
    pub(in crate::build::catalog_queries) fn new(
        observer: Option<Arc<dyn CanonicalReadObserver>>,
    ) -> Self {
        Self {
            observer,
            ..Self::default()
        }
    }

    pub(super) fn signature_slot(
        &mut self,
        input: &OriginalCatalogInput<'_, '_>,
        cancel: Option<&CancelToken>,
    ) -> Result<&SignatureSlot, CatalogError> {
        if self.signature_slot.is_none() {
            let mut records = Vec::new();
            for record in input.forge().records() {
                checkpoint(cancel)?;
                if record.type_name().ok() == Some(RADAR_GLOBAL_PARAMS) {
                    records.push(record);
                }
            }
            if input.origins().uses.evidence_mode() == EvidenceMode::ValuesOnly {
                checkpoint(cancel)?;
                let slot = SignatureSlot::read_values(&records, input)?;
                return Ok(self.signature_slot.insert(slot));
            }
            let (slot, failures, _, _) = SignatureSlot::read_captured(&records, input, cancel)?;
            self.coverage
                .unreadable_bodies
                .extend(failures.iter().map(|failure| failure.record().index()));
            return Ok(self.signature_slot.insert(slot));
        }
        self.signature_slot
            .as_ref()
            .ok_or_else(|| crate::ExportAccountingError::ConflictingSourceDatum.into())
    }

    pub(super) fn memberships(
        &mut self,
        resource: &RecordTree<'_>,
        input: &OriginalCatalogInput<'_, '_>,
        cancel: Option<&CancelToken>,
    ) -> Result<GroupGuids, CatalogError> {
        let origins = input.origins();
        if origins.uses.evidence_mode() == EvidenceMode::ValuesOnly {
            let memberships = if let Some(values) = &self.membership_values {
                values
            } else {
                let mut values = MembershipValues::default();
                self.survey(input, cancel, Survey::Values(&mut values))?;
                self.membership_values.insert(values)
            };
            return Ok(memberships.project(resource.guid(), &origins.uses));
        }
        let groups = self.groups(input, cancel)?.0;
        resource_memberships::values(
            groups.all_of_resource(&resource.guid()),
            origins,
            resource.record_index(),
        )
    }

    pub(in crate::build::catalog_queries) fn groups(
        &mut self,
        input: &OriginalCatalogInput<'_, '_>,
        cancel: Option<&CancelToken>,
    ) -> Result<(&Groups, &CatalogRecordCoverage), CatalogError> {
        if self.groups.is_none() {
            let mut groups = Groups::default();
            let survey = if input.collects_evidence() {
                Survey::Checked(&mut groups)
            } else {
                Survey::FirstMemberships(&mut groups)
            };
            self.survey(input, cancel, survey)?;
            self.groups = Some(groups);
        }
        let groups = self
            .groups
            .as_ref()
            .ok_or(crate::ExportAccountingError::ConflictingSourceDatum)?;
        Ok((groups, &self.coverage))
    }

    fn survey(
        &mut self,
        input: &OriginalCatalogInput<'_, '_>,
        cancel: Option<&CancelToken>,
        mut survey: Survey<'_>,
    ) -> Result<(), CatalogError> {
        let mut trees = TreeBuilder::new();
        trees.set_read_observer(self.observer.clone());
        for record in input.forge().records() {
            checkpoint(cancel)?;
            match entity_selection::select(&record, None) {
                Ok(Some(Selected::Entity(Kind::ResourceGroups))) => {}
                Ok(Some(Selected::Leftover(Kind::ResourceGroups))) => {
                    if matches!(survey, Survey::Checked(_)) {
                        self.coverage.skipped_leftovers += 1;
                    }
                    continue;
                }
                Ok(_) => continue,
                Err(_) => {
                    if let Survey::Checked(groups) = &mut survey {
                        self.coverage.unreadable_headers.push(record.index());
                        groups.mark_incomplete();
                    }
                    continue;
                }
            }
            let record = match survey {
                Survey::Checked(_) => RecordObservation::capture(input, &record)?.record(),
                Survey::Values(_) | Survey::FirstMemberships(_) => &record,
            };
            let tree = match trees.build(record) {
                Ok(tree) => tree,
                Err(DataForgeError::ObservationStopped) => return Err(CatalogError::Cancelled),
                Err(_) => {
                    if let Survey::Checked(groups) = &mut survey {
                        self.coverage.unreadable_bodies.push(record.index());
                        groups.mark_incomplete();
                    }
                    continue;
                }
            };
            input.record_scope(record, &tree)?;
            match &mut survey {
                Survey::Values(values) => values.add(&tree, cancel)?,
                Survey::FirstMemberships(groups) => {
                    groups.add_first_memberships(&tree, input.origins(), cancel)?;
                }
                Survey::Checked(groups) => {
                    let listing = resource_group::listing(&tree, input.origins(), cancel)?;
                    if !listing.resources_complete() {
                        self.coverage.incomplete_fields.push(record.index());
                    }
                    groups.add(listing, cancel)?;
                }
            }
        }
        Ok(())
    }
}

enum Survey<'groups> {
    Checked(&'groups mut Groups),
    FirstMemberships(&'groups mut Groups),
    Values(&'groups mut MembershipValues),
}
