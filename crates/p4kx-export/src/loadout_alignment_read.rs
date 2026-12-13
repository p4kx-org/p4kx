// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_assembly::{ENTITY_TYPE, LoadoutRecordReader};
use p4kx_extraction::{CancelToken, DataForgeError, Record, RecordTree, TreeBuilder};

use super::coordinates::OwnerProjection;
use super::{AlignmentDependencyState, AlignmentRole, ConfigurationOwners, Prepared, Rows};
use crate::catalog_projection::CatalogProjection;
use crate::catalog_v3::catalog_entity_configurations;
use crate::catalog_v3::catalog_facility::GatewayProbe;
use crate::catalog_v3::catalog_item_alignment::{
    AlignmentOptions, AttachmentDefinitionLink, ComponentOwnerCoordinate, PortDefinitionLink,
    PortOwnerCoordinate,
};
use crate::entity_selection::{self, Selected};
use crate::record_observation::RecordObservation;
use crate::scan::{CRAFTER_FIELD, CRAFTER_STRUCT};
use crate::{CatalogError, ExportAccountingError, Kind};

pub(super) struct DemandReader<'source> {
    projection: &'source CatalogProjection<'source, 'source>,
    pub(super) cancel: Option<&'source CancelToken>,
    trees: TreeBuilder<'source>,
    gateways: std::cell::OnceCell<GatewayProbe<'source>>,
    options: Option<AlignmentOptions<'source>>,
    shared_options: Option<&'source AlignmentOptions<'source>>,
    records: Option<&'source dyn LoadoutRecordReader>,
}

impl<'source> DemandReader<'source> {
    pub(super) fn new(
        projection: &'source CatalogProjection<'source, 'source>,
        cancel: Option<&'source CancelToken>,
    ) -> Self {
        Self {
            projection,
            cancel,
            trees: TreeBuilder::new(),
            gateways: std::cell::OnceCell::new(),
            options: None,
            shared_options: None,
            records: None,
        }
    }

    pub(super) fn with_shared_inputs(
        mut self,
        options: &'source AlignmentOptions<'source>,
        records: &'source dyn LoadoutRecordReader,
    ) -> Self {
        self.shared_options = Some(options);
        self.records = Some(records);
        self
    }

    pub(super) fn read(
        &mut self,
        index: u32,
        role: AlignmentRole,
    ) -> Result<Prepared<'source>, CatalogError> {
        let (record, tree) = match self.read_owner(index, ConfigurationOwners::Entities)? {
            Ok(owner) => owner,
            Err(state) => return Ok(Prepared::unavailable(state)),
        };
        let projection = self.projection;
        let admission = RecordObservation::capture(projection.original(), &record)?;
        let cancel = self.cancel;
        let options = self.alignment_options()?;
        match role {
            AlignmentRole::Port => catalog_entity_configurations::read_item_ports_scoped(
                tree.as_ref(),
                projection,
                &admission,
                options,
                cancel,
            )
            .map(|read| Prepared::read(read, Rows::Ports)),
            AlignmentRole::Attachment => {
                catalog_entity_configurations::read_attachment_constraints(
                    tree.as_ref(),
                    projection,
                    &admission,
                    options,
                    cancel,
                )
                .map(|read| Prepared::read(read, Rows::Attachments))
            }
        }
    }

    pub(super) fn read_attachment_owners(
        &mut self,
        index: u32,
    ) -> Result<OwnerProjection<ComponentOwnerCoordinate>, CatalogError> {
        self.read_owner_projection(
            index,
            catalog_entity_configurations::read_attachment_owner_coordinates,
        )
    }

    pub(super) fn read_port_owners(
        &mut self,
        index: u32,
    ) -> Result<OwnerProjection<PortOwnerCoordinate>, CatalogError> {
        self.read_owner_projection(
            index,
            catalog_entity_configurations::read_port_owner_coordinates,
        )
    }

    fn read_owner_projection<T>(
        &mut self,
        index: u32,
        read: impl FnOnce(
            &RecordTree<'source>,
            &CatalogProjection<'_, 'source>,
            &RecordObservation<'_, 'source>,
            &AlignmentOptions<'_>,
            Option<&CancelToken>,
        ) -> Result<
            crate::catalog_read::scoped_source_read::ScopedSourceRead<Vec<T>>,
            CatalogError,
        >,
    ) -> Result<OwnerProjection<T>, CatalogError> {
        let (record, tree) = match self.read_owner(index, ConfigurationOwners::Entities)? {
            Ok(owner) => owner,
            Err(state) => {
                return Ok(OwnerProjection {
                    state,
                    owners: None,
                });
            }
        };
        let projection = self.projection;
        let admission = RecordObservation::capture(projection.original(), &record)?;
        let cancel = self.cancel;
        let read = read(
            tree.as_ref(),
            projection,
            &admission,
            self.alignment_options()?,
            cancel,
        )?;
        Ok(OwnerProjection {
            state: AlignmentDependencyState::from_scoped_read(&read),
            owners: Some(read.value),
        })
    }

    pub(super) fn bind_attachment_owner(
        &self,
        index: u32,
        coordinate: ComponentOwnerCoordinate,
    ) -> Result<AttachmentDefinitionLink, CatalogError> {
        let input = self.projection.original();
        let record = input
            .forge()
            .record(index)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let context = input.origins().record(index).with_cancel(self.cancel);
        Ok(AttachmentDefinitionLink::Projected {
            owner: coordinate.bind(&context, record.guid())?,
        })
    }

    pub(super) fn bind_port_owner(
        &self,
        index: u32,
        coordinate: PortOwnerCoordinate,
    ) -> Result<PortDefinitionLink, CatalogError> {
        let input = self.projection.original();
        let record = input
            .forge()
            .record(index)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let context = input.origins().record(index).with_cancel(self.cancel);
        coordinate.bind(&context, record.guid())
    }

    fn alignment_options(&mut self) -> Result<&AlignmentOptions<'source>, CatalogError> {
        if let Some(options) = self.shared_options {
            return Ok(options);
        }
        if self.options.is_none() {
            self.options = Some(AlignmentOptions::read(
                self.projection.original().forge(),
                self.cancel,
            )?);
        }
        self.options
            .as_ref()
            .ok_or_else(|| ExportAccountingError::ConflictingSourceDatum.into())
    }

    pub(super) fn read_configuration<T>(
        &mut self,
        index: u32,
        scope: ConfigurationOwners,
        read: impl FnOnce(
            &RecordTree<'source>,
            &CatalogProjection<'_, 'source>,
            &RecordObservation<'_, 'source>,
            Option<&CancelToken>,
        ) -> Result<T, CatalogError>,
    ) -> Result<Result<T, AlignmentDependencyState>, CatalogError> {
        let (record, tree) = match self.read_owner(index, scope)? {
            Ok(owner) => owner,
            Err(state) => return Ok(Err(state)),
        };
        let admission = RecordObservation::capture(self.projection.original(), &record)?;
        read(tree.as_ref(), self.projection, &admission, self.cancel).map(Ok)
    }

    fn read_owner(
        &mut self,
        index: u32,
        scope: ConfigurationOwners,
    ) -> Result<Result<(Record<'source>, ReadTree<'source>), AlignmentDependencyState>, CatalogError>
    {
        let Some(record) = self.projection.original().forge().record(index) else {
            return Ok(Err(AlignmentDependencyState::MissingRecord));
        };
        let admitted = self.admitted(&record).and_then(|regular| {
            if regular || matches!(scope, ConfigurationOwners::Entities) {
                return Ok(regular);
            }
            self.gateways
                .get_or_init(|| GatewayProbe::new(self.projection.original().forge()))
                .matches(&record, &mut self.trees)
        });
        match admitted {
            Ok(true) => {}
            Ok(false) => return Ok(Err(AlignmentDependencyState::NotAdmitted)),
            Err(DataForgeError::ObservationStopped) => return Err(CatalogError::Cancelled),
            Err(_) => return Ok(Err(AlignmentDependencyState::UnreadableHeader)),
        }
        match self.read_tree(&record) {
            Ok(tree) => Ok(Ok((record, tree))),
            Err(DataForgeError::ObservationStopped) => Err(CatalogError::Cancelled),
            Err(_) => Ok(Err(AlignmentDependencyState::UnreadableBody)),
        }
    }

    fn read_tree(&mut self, record: &Record<'source>) -> Result<ReadTree<'source>, DataForgeError> {
        if let Some(cache) = self.records
            && let Some(tree) = cache.read(record)?
        {
            return Ok(ReadTree::Shared(tree));
        }
        self.trees.build(record).map(ReadTree::Owned)
    }

    fn admitted(&mut self, record: &Record<'source>) -> Result<bool, DataForgeError> {
        if record.type_name()? != ENTITY_TYPE {
            return Ok(false);
        }
        match entity_selection::select(record, None)? {
            Some(Selected::Entity(Kind::Crafters)) => {
                let forge = self.projection.original().forge();
                forge
                    .pointer_probe(CRAFTER_FIELD, CRAFTER_STRUCT)
                    .as_ref()
                    .map_or(Ok(false), |probe| self.trees.holds(probe, record))
            }
            Some(Selected::Entity(_)) => Ok(true),
            Some(Selected::Leftover(_)) | None => Ok(false),
        }
    }
}

enum ReadTree<'source> {
    Owned(RecordTree<'source>),
    Shared(Arc<RecordTree<'source>>),
}

impl<'source> AsRef<RecordTree<'source>> for ReadTree<'source> {
    fn as_ref(&self) -> &RecordTree<'source> {
        match self {
            Self::Owned(tree) => tree,
            Self::Shared(tree) => tree.as_ref(),
        }
    }
}
