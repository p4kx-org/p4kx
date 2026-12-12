// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_export::catalog_queries::equipment::vehicle_armor::{
    ArmorDamageInfo, ArmorDamageSource, HealthLink, VehicleArmor, VehicleArmorDamage,
    VehicleArmorSnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    SourceArenaOutput, SourceField, SourcePayload, SourceRecordReference, SourceWeakReference,
    SourceWeakTarget,
};
use p4kx_extraction::{Build, DataForgeOrigin, SourceEncryption, SourceValueState, SourcedValue};

use super::equipment_input;
use crate::real_archive_catalog_table_parity::{TestResult, require_marker_inventory};
use crate::real_archive_vehicle_armor::ARMOR;
use crate::real_archive_verification::print_line;

#[test]
#[ignore = "real Archive: configure the installed Build and measure a fresh process"]
fn installed_vehicle_armor_marker_cold_query() -> TestResult {
    equipment_input::with_archive(|archive| {
        let input = equipment_input::dataforge(archive)?;
        let DataForgeOrigin::Archive(origin) = input.origin() else {
            return Err("Vehicle Armor requires the original DataForge Entry".into());
        };
        if !input.origin().matches_archive(archive) || origin.ancestors().len() != 0 {
            return Err("Vehicle Armor requires the root Archive's exact DataForge Entry".into());
        }
        let session = CatalogQuerySession::from_entry(
            archive,
            &input,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?;
        let encrypted = match input.origin().encryption() {
            SourceEncryption::Encrypted => Some(true),
            SourceEncryption::Unencrypted => Some(false),
            _ => None,
        };
        session.with_vehicle_armor(CatalogRecordSelection::All, None, |snapshot| {
            verify(&snapshot, archive.build(), encrypted)
        })?
    })
}

fn verify(
    snapshot: &VehicleArmorSnapshot<'_>,
    build: Option<&Build>,
    encrypted: Option<bool>,
) -> TestResult {
    let coverage = snapshot.coverage();
    if snapshot.build() != build
        || !matches!(snapshot.availability(), DatasetAvailability::Available)
        || snapshot.rows().is_empty()
        || !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !coverage.incomplete_fields.is_empty()
    {
        return Err(format!(
            "Vehicle Armor SDK coverage: rows={} unreadableHeaders={} unreadableBodies={} incompleteFields={}",
            snapshot.rows().len(),
            coverage.unreadable_headers.len(),
            coverage.unreadable_bodies.len(),
            coverage.incomplete_fields.len(),
        ).into());
    }
    require_marker_inventory(snapshot.source_inventory())?;
    let evidence = Markers { encrypted };
    let mut owners = HashSet::with_capacity(snapshot.rows().len());
    for row in snapshot.rows() {
        if !owners.insert(evidence.row(row)?) {
            return Err("Vehicle Armor duplicated a physical Record and Components slot".into());
        }
    }
    print_line(&format!(
        "Vehicle Armor SDK cold: {} physical owner/slot rows with markers",
        owners.len(),
    ));
    Ok(())
}

struct Markers {
    encrypted: Option<bool>,
}

impl Markers {
    fn cell<'value, T>(&self, cell: &'value SourcedValue<T>) -> TestResult<Option<&'value T>> {
        let origin = cell.origin();
        if !origin.source_set_complete()
            || !origin.source_uses_refs().is_empty()
            || !matches!(
                cell.state(),
                SourceValueState::Present | SourceValueState::Absent | SourceValueState::Null
            )
            || (cell.state() != SourceValueState::Absent
                && origin.contains_encrypted_source() != self.encrypted)
        {
            return Err(
                "Vehicle Armor has an incomplete typed field or inconsistent marker".into(),
            );
        }
        Ok(cell.value())
    }

    fn row(&self, row: &VehicleArmor<'_>) -> TestResult<(u32, u32)> {
        let identity = self.owner_identity(row)?;
        if self.cell(row.source_type())? != Some(&ARMOR) {
            return Err("Vehicle Armor row has an unexpected original component type".into());
        }
        self.cell(row.signal_infrared())?;
        self.cell(row.signal_electromagnetic())?;
        self.cell(row.signal_cross_section())?;
        if let Some(damage) = self.cell(row.damage_multiplier())? {
            self.damage(damage)?;
        }
        if let Some(resistance) = self.cell(row.armor_penetration_resistance())? {
            self.cell(resistance.source_type())?;
            self.cell(resistance.base_penetration_reduction())?;
            if let Some(absorption) = self.cell(resistance.penetration_absorption_for_type())? {
                self.damage_info(absorption)?;
            }
            self.arena(resistance.additional_fields())?;
        }
        if let Some(deflection) = self.cell(row.armor_deflection())? {
            self.cell(deflection.source_type())?;
            if let Some(value) = self.cell(deflection.deflection_value())? {
                self.damage_info(value)?;
            }
            if let Some(health) = self.cell(deflection.health_curve())? {
                self.cell(health.source_type())?;
                let curve = health.curve();
                self.cell(&curve.use_lut)?;
                if let Some(points) = self.cell(&curve.points)? {
                    for point in points {
                        if let Some(point) = self.cell(point)? {
                            self.cell(&point.x)?;
                            self.cell(&point.y)?;
                        }
                    }
                }
                self.arena(health.additional_fields())?;
            }
            self.arena(deflection.additional_fields())?;
        }
        self.arena(row.additional_fields())?;
        Ok(identity)
    }

    fn owner_identity(&self, row: &VehicleArmor<'_>) -> TestResult<(u32, u32)> {
        let owner = row.owner();
        let record = *owner
            .record_index()
            .value()
            .ok_or("Vehicle Armor has no physical Record")?;
        let component = *owner
            .component_ordinal()
            .value()
            .ok_or("Vehicle Armor has no physical Components slot")?;
        self.cell(owner.record_index())?;
        self.cell(owner.component_ordinal())?;
        self.cell(owner.guid())?
            .ok_or("Vehicle Armor lacks a physical owner GUID")?;
        Ok((record, component))
    }

    fn damage(&self, damage: &VehicleArmorDamage<'_>) -> TestResult {
        match damage {
            VehicleArmorDamage::Base { source } | VehicleArmorDamage::Unknown { source } => {
                self.damage_source(source)
            }
            VehicleArmorDamage::Info { value } => self.damage_info(value),
            VehicleArmorDamage::Parameters { source, value } => {
                self.damage_source(source)?;
                self.cell(value.damage_total())?;
                match self.cell(value.damage_macro())? {
                    Some(HealthLink::RecordReference { value }) => self.record_reference(value)?,
                    Some(HealthLink::WeakReference { value }) => self.weak_reference(value)?,
                    Some(_) => return Err("Vehicle Armor has an unsupported damage link".into()),
                    None => {}
                }
                Ok(())
            }
            _ => Err("Vehicle Armor has an unsupported damage shape".into()),
        }
    }

    fn damage_source(&self, source: &ArmorDamageSource<'_>) -> TestResult {
        self.cell(source.source_type())?;
        self.arena(source.additional_fields())
    }

    fn damage_info(&self, info: &ArmorDamageInfo<'_>) -> TestResult {
        let channels = info.channels();
        for cell in [
            *channels.physical(),
            *channels.energy(),
            *channels.distortion(),
            *channels.thermal(),
            *channels.biochemical(),
            *channels.stun(),
        ] {
            self.cell(cell)?;
        }
        self.damage_source(info.source())
    }

    fn record_reference(&self, reference: &SourceRecordReference<'_>) -> TestResult {
        self.cell(&reference.guid())?;
        self.cell(reference.target_record_index())?;
        self.cell(reference.record_path())?;
        self.cell(reference.target_type())?;
        Ok(())
    }

    fn weak_reference(&self, reference: &SourceWeakReference<'_>) -> TestResult {
        self.cell(reference.target_record_index())?;
        self.cell(reference.record_guid())?;
        self.cell(reference.record_path())?;
        match reference.target() {
            SourceWeakTarget::Record { source_type } => {
                self.cell(source_type)?;
            }
            SourceWeakTarget::Instance {
                source_type,
                location,
            } => {
                self.cell(source_type)?;
                self.cell(location)?;
            }
            _ => return Err("Vehicle Armor has an unsupported retained pointer target".into()),
        }
        Ok(())
    }

    fn arena(&self, arena: &SourceArenaOutput<'_>) -> TestResult {
        self.fields(arena, arena.roots())?;
        for node in arena.values() {
            match self.cell(node.value())? {
                Some(SourcePayload::Struct {
                    source_type,
                    fields,
                }) => {
                    self.cell(source_type)?;
                    self.fields(arena, fields)?;
                }
                Some(SourcePayload::Array { elements }) => {
                    if elements
                        .iter()
                        .any(|element| arena.value(*element).is_none())
                    {
                        return Err("Vehicle Armor has an unbound retained array element".into());
                    }
                }
                Some(SourcePayload::RecordReference { value }) => self.record_reference(value)?,
                Some(SourcePayload::WeakReference { value }) => self.weak_reference(value)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn fields(&self, arena: &SourceArenaOutput<'_>, fields: &[SourceField<'_>]) -> TestResult {
        for field in fields {
            self.cell(field.name())?;
            self.cell(field.declaration().data_type())?;
            self.cell(field.declaration().is_array())?;
            self.cell(field.declaration().target())?;
            if arena.value(field.value()).is_none() {
                return Err("Vehicle Armor has an unbound retained field".into());
            }
        }
        Ok(())
    }
}
