// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Default attachments for scoped weapon source queries.

use p4kx_extraction::DataForge;
use p4kx_extraction::SourcedValue;

use super::super::loadout_query::read::Query;
use crate::CatalogError;
use crate::ExportAccountingError;
use crate::build::catalog_queries::unlocalized_record_query::plan::Plan;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_queries::CatalogRecordCoverage;
use crate::catalog_queries::CatalogRecordSelection;
use crate::catalog_v3::catalog_ammo_bindings::AmmoBinding;
use crate::catalog_v3::catalog_ammo_bindings::weapon_attachments::Container;
use crate::catalog_v3::catalog_ammo_bindings::weapon_attachments::FullReport;
use crate::catalog_v3::catalog_ammo_bindings::weapon_attachments::UnplacedReason;
use crate::catalog_v3::catalog_item_components;
use crate::contract_loadout::EntityKind;
use crate::guid_text::CatalogGuid;
use crate::loadout::Wanted;
use crate::record_observation::RecordObservation;

pub(super) fn project<'source>(
    forge: &'source DataForge<'source>,
    query: &Query<'_>,
    projection: &CatalogProjection<'_, 'source>,
    owner: &RecordObservation<'_, '_>,
    bindings: &mut [AmmoBinding<'_>],
) -> Result<(), CatalogError> {
    if !bindings
        .iter()
        .any(|binding| matches!(binding, AmmoBinding::WeaponMagazineSlots { .. }))
    {
        return Ok(());
    }
    let want = Wanted {
        record_index: owner.record().index(),
        guid: CatalogGuid(owner.record().guid()),
        kind: EntityKind::Item,
    };
    let mut coverage = CatalogRecordCoverage::default();
    let (rows, dependencies) =
        query.resolve(projection.original().origins(), vec![want], &mut coverage)?;
    let complete = dependencies.is_complete()
        && coverage.incomplete_fields.is_empty()
        && coverage.unreadable_bodies.is_empty()
        && coverage.unreadable_headers.is_empty();
    for binding in bindings {
        if let AmmoBinding::WeaponMagazineSlots { value } = binding {
            match rows.as_slice() {
                [] => {}
                [row] => {
                    value.attachments = FullReport::read(value, row, |record, _| {
                        container(forge, query, projection, record)
                    })?;
                }
                _ => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
            }
            value.attachments.check_coverage(complete);
        }
    }
    Ok(())
}

fn container<'source>(
    forge: &'source DataForge<'source>,
    query: &Query<'_>,
    projection: &CatalogProjection<'_, 'source>,
    record: u32,
) -> Result<Container<SourcedValue<u32>>, CatalogError> {
    let mut result = Container::Unplaced(UnplacedReason::OutsideScope);
    let coverage = Plan::visit_items::<CatalogError>(
        forge,
        None,
        CatalogRecordSelection::RecordIndex(record),
        query.cancel,
        None,
        |target, _| {
            let admission = RecordObservation::capture(projection.original(), &target.record)?;
            // Read only the target's own component slots, even for recursive loadouts.
            let source = catalog_item_components::read_weapon_source(
                &target.tree,
                projection,
                &admission,
                query.cancel,
            )?;
            result = match source.value.as_slice() {
                _ if !source.selection_complete => Container::Unplaced(UnplacedReason::Unreadable),
                [] => Container::Absent,
                [row] => Container::from_bindings(&row.ammo_bindings, |slot| {
                    Ok::<_, CatalogError>(Container::from_slots(slot))
                })?,
                _ => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
            };
            Ok(())
        },
    )?;
    if !coverage.unreadable_headers.is_empty() || !coverage.unreadable_bodies.is_empty() {
        return Ok(Container::Unplaced(UnplacedReason::Unreadable));
    }
    Ok(result)
}
