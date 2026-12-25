// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, DataForgeError, SourceValue};

use super::super::{Scope, complete, variants};
use super::{SelectedShips, ShipQueryProjector};
use crate::build::catalog_queries::unlocalized_record_query::plan::Owner;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::ship_index::ShipIndexRow;
use crate::catalog_v3::authored_fields::ship_source_read::index;
use crate::export_diagnostic::ExportSourceRole;
use crate::export_ledger::ExportLedger;
use crate::record_header_field::RecordHeaderField;
use crate::record_observation::RecordObservation;
use crate::ship::{ShipSource, source_projection};
use crate::source_header::RecordNaming;
use crate::variant_use_sets::VariantSourceUseSets;
use crate::{CatalogError, CatalogReadFailure, ExportAccountingError, Kind};

pub(super) trait Profile: Copy {
    type Row<'source>;

    fn read<'source>(
        self,
        context: &ShipQueryProjector<'_, 'source>,
        owner: &Owner<'source>,
        admission: &RecordObservation<'_, 'source>,
        ledger: &mut ExportLedger,
    ) -> Result<Option<Self::Row<'source>>, CatalogError>;

    fn complete(self, row: &Self::Row<'_>) -> bool;

    fn project_variants<'source>(
        self,
        _selected: &mut SelectedShips<Self::Row<'source>>,
        _archive: &'source Archive,
        _input: &'source OriginalCatalogInput<'source, 'source>,
        _cancel: Option<&CancelToken>,
    ) -> Result<VariantSourceUseSets, CatalogError> {
        Ok(VariantSourceUseSets::default())
    }
}

impl Profile for Scope {
    type Row<'source> = ShipSource<'source>;

    fn read<'source>(
        self,
        context: &ShipQueryProjector<'_, 'source>,
        owner: &Owner<'source>,
        admission: &RecordObservation<'_, 'source>,
        ledger: &mut ExportLedger,
    ) -> Result<Option<ShipSource<'source>>, CatalogError> {
        let projected = source_projection::read(
            context.pool,
            context.projection,
            context.input,
            admission,
            &owner.tree,
            ledger,
            context.cancel,
        )?;
        if let Err(failure) = projected.read {
            return failed(&failure);
        }
        let aggregates = projected
            .aggregates
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        let playability = projected.source.playability_proof.decide(
            &owner.tree,
            projected.source.vehicle,
            context.playability,
            context.input,
        )?;
        let row = ShipSource::from_read(projected.source, aggregates, playability)?;
        Ok(Some(row))
    }

    fn complete(self, row: &ShipSource<'_>) -> bool {
        complete::complete(row, self)
    }

    fn project_variants<'source>(
        self,
        selected: &mut SelectedShips<ShipSource<'source>>,
        archive: &'source Archive,
        input: &'source OriginalCatalogInput<'source, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<VariantSourceUseSets, CatalogError> {
        match self {
            Self::Sources => Ok(VariantSourceUseSets::default()),
            Self::Canonical | Self::Reduced => variants::project(
                archive,
                input,
                &mut selected.rows,
                &mut selected.coverage,
                cancel,
            ),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Index;

impl Profile for Index {
    type Row<'source> = ShipIndexRow<'source>;

    fn read<'source>(
        self,
        context: &ShipQueryProjector<'_, 'source>,
        owner: &Owner<'source>,
        admission: &RecordObservation<'_, 'source>,
        ledger: &mut ExportLedger,
    ) -> Result<Option<ShipIndexRow<'source>>, CatalogError> {
        let fields = index::read(
            &owner.tree,
            context.projection,
            admission,
            context.playability,
            context.cancel,
        )?;
        let resolved = context.pool.read_index_cargo(
            &fields.details.aggregate,
            admission.record(),
            &owner.tree,
            ledger,
            context.input,
            context.cancel,
        )?;
        let cargo = match resolved {
            Ok(cargo) => cargo,
            Err(failure) => return failed(&failure),
        };
        crate::source_projection_notes::record(
            Kind::Ships,
            ExportSourceRole::Selected,
            admission,
            &owner.tree,
            fields.details.notes,
            ledger,
        )?;
        let naming = RecordNaming::read(&owner.tree, context.input.origins())?;
        let record_index = context
            .input
            .record_context(admission.record())?
            .header_selector(
                RecordHeaderField::RecordIndex,
                SourceValue::Present(owner.record.index()),
            )?;
        Ok(Some(ShipIndexRow {
            record_index,
            guid: naming.guid.map(|guid| guid.0),
            class_name: naming.class_name,
            name: fields.name,
            manufacturer_guid: fields.manufacturer_guid,
            attachment_tags: fields.attachment_tags,
            playability: fields.details.playability,
            cargo_scu: cargo.scu().clone(),
            cargo_by_use: cargo.by_use().clone(),
            cargo_scu_complete: cargo.scu_complete(),
            cargo_grids_with_issue: cargo.grids_with_issue().clone(),
        }))
    }

    fn complete(self, row: &ShipIndexRow<'_>) -> bool {
        complete::index(row)
    }
}

fn failed<Row>(failure: &CatalogReadFailure<'_>) -> Result<Option<Row>, CatalogError> {
    if matches!(
        failure.canonical_error(),
        Some(DataForgeError::ObservationStopped)
    ) {
        return Err(CatalogError::Cancelled);
    }
    Ok(None)
}
