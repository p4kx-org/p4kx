// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{FieldOrigin, SourcedValue};

use super::{Fleet, Mode, Selection, ShipContext};
use crate::CatalogError;
use crate::catalog_read::original::OriginalFlowFields;
use crate::guid_text::CatalogGuid;
use crate::loadout::ledger::{Capture, PaintSurveyMode, PaintVehicleRead};
use crate::paint::{PaintLink, PaintOwner, link_origin};
use crate::paint_port::{RecordPaintInputs, RecordPaintPort, SelectedPort, VehicleFacts, record};

struct ShipPortRead<'site, 'scope, 'read, 'source> {
    fields: &'site OriginalFlowFields<'scope, 'read, 'source>,
    capture: &'site Arc<Capture<'source>>,
    has_vehicle: bool,
    owner: PaintOwner,
}

impl Fleet {
    pub(super) fn project_ports<'source>(
        &mut self,
        context: &ShipContext<'_, '_, 'source>,
        capture: &Arc<Capture<'source>>,
        fields: &OriginalFlowFields<'_, '_, 'source>,
        guid: FieldOrigin,
        has_vehicle: bool,
    ) -> Result<bool, CatalogError> {
        let record = fields.scope().record();
        let ship = ShipPortRead {
            fields,
            capture,
            has_vehicle,
            owner: PaintOwner {
                record_index: record.index(),
                guid: CatalogGuid(record.guid()),
            },
        };
        match context.mode {
            Mode::Observed => self.observe_ports(context, &ship, guid),
            Mode::Selected(selection) => self.select_port(context, &ship, &guid, selection),
        }
    }

    fn observe_ports<'source>(
        &mut self,
        context: &ShipContext<'_, '_, 'source>,
        ship: &ShipPortRead<'_, '_, '_, 'source>,
        guid_origin: FieldOrigin,
    ) -> Result<bool, CatalogError> {
        let mut record = RecordPaintInputs::default();
        record::observe(
            ship.fields,
            &mut record::Observer {
                port: &mut |ordinal, value, origin| {
                    record.ports.push(RecordPaintPort {
                        ordinal,
                        value,
                        origin,
                    });
                    Ok(())
                },
                ship_tags: &mut |tags| {
                    record.tags = Some(tags);
                    Ok(())
                },
            },
        )?;
        let vehicle = self.read_vehicle(context, ship, PaintSurveyMode::Observed)?;
        if record.ports.is_empty() && vehicle.ports.ports.is_empty() {
            return Ok(false);
        }
        self.vehicles.push(VehicleFacts {
            source_record_index: Some(ship.owner.record_index),
            ship: ship.owner.guid,
            guid_origin,
            record,
            implementation: vehicle.ports,
        });
        Ok(true)
    }

    fn select_port<'source>(
        &mut self,
        context: &ShipContext<'_, '_, 'source>,
        ship: &ShipPortRead<'_, '_, '_, 'source>,
        guid: &FieldOrigin,
        selection: Selection<'_, '_, 'source>,
    ) -> Result<bool, CatalogError> {
        let tags = record::lowered_tags(ship.fields.scope().tree());
        let mut choose = |port: &_| {
            selection
                .requirements
                .match_port(port, &tags, selection.index)
        };
        let record = record::first_match(ship.fields, &mut choose)?;
        let mode = if record.is_some() {
            PaintSurveyMode::Coverage
        } else {
            PaintSurveyMode::Selected(&mut choose)
        };
        let vehicle = self.read_vehicle(context, ship, mode)?;
        let Some(SelectedPort { matched, origin }) = record.or(vehicle.winner) else {
            return Ok(false);
        };
        let fallback = if matched.uses_vehicle_tags() {
            record::observe_ship_tags(ship.fields)?
        } else {
            None
        };
        let origin = link_origin(
            selection.tags,
            selection.paint,
            guid,
            &origin,
            fallback.as_ref().map(SourcedValue::origin),
            &matched,
        )?;
        self.links.push(PaintLink {
            owner: ship.owner,
            origin,
        });
        Ok(true)
    }

    fn read_vehicle<'tree, 'source>(
        &mut self,
        context: &ShipContext<'_, '_, 'source>,
        ship: &ShipPortRead<'_, '_, '_, 'source>,
        mode: PaintSurveyMode<'_, 'tree>,
    ) -> Result<PaintVehicleRead<'tree>, CatalogError> {
        if !ship.has_vehicle {
            return Ok(PaintVehicleRead::default());
        }
        let scope = ship.fields.scope();
        let mut vehicle = context.vehicle(
            scope.record(),
            scope.tree(),
            ship.capture,
            &mut self.dependencies,
            mode,
        )?;
        self.origins.extend(vehicle.origin.take());
        Ok(vehicle)
    }
}
