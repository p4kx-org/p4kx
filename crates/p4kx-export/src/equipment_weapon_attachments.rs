// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Default attachments for scoped weapon source queries.

use p4kx_assembly::{Attachment, EntityNode, PortNode, Target};
use p4kx_extraction::{DataForge, SourceValue, SourcedValue};

use super::super::loadout_query::read::WeaponLoadouts;
use crate::build::catalog_queries::unlocalized_record_query::plan::Plan;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection};
use crate::catalog_query_session;
use crate::catalog_v3::catalog_ammo_bindings::AmmoBinding;
use crate::catalog_v3::catalog_ammo_bindings::weapon_attachments::{
    Container, FullReport, UnplacedReason,
};
use crate::catalog_v3::catalog_item_components;
use crate::contract_loadout::{AuthoredTarget, EntityKind, LoadoutPort};
use crate::guid_text::CatalogGuid;
use crate::loadout::Wanted;
use crate::loadout::alignment::direct::DirectAlignment;
use crate::loadout::alignment::{AlignmentMode, LoadoutAlignment};
use crate::record_observation::RecordObservation;
use crate::{CatalogError, ExportAccountingError, Kind};

pub(super) fn project<'source>(
    forge: &'source DataForge<'source>,
    query: &WeaponLoadouts<'_>,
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
    catalog_query_session::checkpoint(query.cancel())?;
    let registry = CatalogTextRegistry::default();
    let loadout =
        CatalogProjection::new(projection.legacy_texts(), projection.original(), &registry)
            .for_kind(Kind::Loadouts);
    let mut alignment = DirectAlignment::new(&loadout, query.cancel());
    if !projection.original().collects_evidence() {
        return project_values(forge, query, projection, &mut alignment, want, bindings);
    }
    let mut coverage = CatalogRecordCoverage::default();
    let (rows, dependencies) =
        query.resolve_checked(projection.original(), want, &mut coverage, &mut alignment)?;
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

fn project_values<'source>(
    forge: &'source DataForge<'source>,
    query: &WeaponLoadouts<'_>,
    projection: &CatalogProjection<'_, 'source>,
    alignment: &mut DirectAlignment<'_>,
    want: Wanted,
    bindings: &mut [AmmoBinding<'_>],
) -> Result<(), CatalogError> {
    let node = query.resolve_values(want)?;
    let resolved = node.as_ref().is_ok_and(resolved_tree);
    for binding in bindings {
        let AmmoBinding::WeaponMagazineSlots { value } = binding else {
            continue;
        };
        let mut report = FullReport::for_mode(projection.origins().uses.evidence_mode());
        if let Ok(root) = &node {
            for port in root.ports() {
                catalog_query_session::checkpoint(query.cancel())?;
                if matches!(port.attachment(), Attachment::Empty) {
                    continue;
                }
                let values = port_values(port, projection, alignment)?;
                report.collect(value, &values, |record, _| {
                    container(forge, query, projection, record)
                })?;
            }
        }
        report.check_coverage(resolved);
        value.attachments = report;
    }
    Ok(())
}

fn resolved_tree(node: &EntityNode) -> bool {
    node.issues().is_empty() && node.ports().iter().all(resolved_port)
}

fn resolved_port(port: &PortNode) -> bool {
    match port.attachment() {
        Attachment::Empty => port.nested().iter().all(resolved_port),
        Attachment::Entity(child) => !child.is_expanded() || resolved_tree(child),
        Attachment::Unresolved(_) => false,
    }
}

fn port_values(
    port: &PortNode,
    projection: &CatalogProjection<'_, '_>,
    alignment: &mut DirectAlignment<'_>,
) -> Result<LoadoutPort, CatalogError> {
    let uses = &projection.origins().uses;
    let mut row =
        LoadoutPort::named(uses.value(SourceValue::Present(port.name().to_owned()), &[], false));
    row.source_constraints =
        LoadoutAlignment::read(port, alignment, AlignmentMode::Values(uses))?.alignment;
    row.authored_target =
        AuthoredTarget::read(port.attachment(), Some(projection.original().forge()), None);
    let (guid, name) = match port.attachment() {
        Attachment::Entity(child) => (Some(child.guid()), child.retained_attachment_class()),
        Attachment::Unresolved(item) => {
            row.unresolved = Some(item.error().kind());
            match item.target() {
                Target::Reference(guid) => (Some(*guid), None),
                Target::ClassName(name) => (None, Some(name.as_str())),
                Target::Unreadable => (None, None),
            }
        }
        Attachment::Empty => (None, None),
    };
    if let Some(guid) = guid {
        row.item_guid = uses.value(SourceValue::Present(CatalogGuid(guid)), &[], false);
    }
    if let Some(name) = name {
        row.item_class_name = uses.value(SourceValue::Present(name.to_owned()), &[], false);
    }
    Ok(row)
}

fn container<'source>(
    forge: &'source DataForge<'source>,
    query: &WeaponLoadouts<'_>,
    projection: &CatalogProjection<'_, 'source>,
    record: u32,
) -> Result<Container<SourcedValue<u32>>, CatalogError> {
    let mut result = Container::Unplaced(UnplacedReason::OutsideScope);
    let coverage = Plan::visit_items::<CatalogError>(
        forge,
        None,
        CatalogRecordSelection::RecordIndex(record),
        query.cancel(),
        None,
        |target, _| {
            let admission = RecordObservation::project(projection.original(), &target.record)?;
            // Read only the target's own component slots, even for recursive loadouts.
            let source = catalog_item_components::read_weapon_source(
                &target.tree,
                projection,
                &admission,
                query.cancel(),
            )?;
            // An unreadable slot can hide a second container and change the route.
            let readable = if projection.original().collects_evidence() {
                source.selection_complete
            } else {
                catalog_item_components::component_selection_complete(&target.tree)
            };
            result = match source.value.as_slice() {
                _ if !readable => Container::Unplaced(UnplacedReason::Unreadable),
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
