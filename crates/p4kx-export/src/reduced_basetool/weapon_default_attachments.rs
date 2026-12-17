// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Physical default attachments for declarations without an action binding.

use p4kx_extraction::{CancelToken, SourceValueState, SourcedValue};
use serde::Serialize;

use super::{PATH, Targets};
use crate::catalog_queries::ParsedCatalogQueries;
use crate::catalog_queries::equipment::{AmmoBinding, LoadoutOwnerSelection, WeaponMagazineSlots};
use crate::catalog_v3::catalog_ammo_bindings::weapon_attachments::Container;
use crate::catalog_v3::catalog_ammo_bindings::weapon_attachments::Report;
use crate::catalog_v3::catalog_ammo_bindings::weapon_attachments::UnplacedReason;
use crate::guid_text::CatalogGuid;
use crate::reduced_basetool::cell::{self, Cell};
use crate::reduced_basetool::component::ComponentKey;
use crate::reduced_basetool::record_targets::RecordTargets;
use crate::reduced_basetool::{ReducedError, ammo_definitions, completeness, item_definitions};
use crate::source_value_catalog::SourceRecordReference;

#[derive(Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub(super) enum Alternatives<'read> {
    Competing {
        reason: Reason,
        direct_ammo_record_index: Cell<&'read u32>,
        linked_ammo_record_index: Cell<&'read u32>,
        magazine_record_index: Cell<&'read u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ammo_record_index: Option<Cell<&'read u32>>,
    },
    Declaration(Declaration),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Reason {
    AgreeingAlternatives,
    ConflictingAlternatives,
    AttachmentMagazine,
    ConditionalMagazine,
    CompetingDeclarations,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Declaration {
    reason: Reason,
    should_ignore_primary_ammo_container: Cell<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    direct_ammo_record_index: Option<Cell<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    magazine_record_index: Option<Cell<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    linked_ammo_record_index: Option<Cell<u32>>,
    secondary_magazines: Cell<Vec<Cell<Secondary>>>,
    #[serde(flatten)]
    defaults: Defaults,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Secondary {
    #[serde(skip_serializing_if = "Option::is_none")]
    magazine_record_index: Option<Cell<u32>>,
    condition_state: SourceValueState,
}

type Defaults = Report<Cell<String>, Cell<CatalogGuid>, Cell<u32>>;

impl Declaration {
    pub(super) fn read(
        parsed: &ParsedCatalogQueries<'_>,
        key: ComponentKey,
        bindings: &[AmmoBinding<'_>],
        targets: &Targets<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, ReducedError> {
        let slots = original_slots(bindings, key)?;
        let ignored = completeness::cell(PATH, slots.ignore_primary_magazine())?.map(|v| *v);
        let reason = if ignored.value == Some(true) {
            Reason::AttachmentMagazine
        } else if slots
            .secondary_magazines()
            .value()
            .is_some_and(|s| !s.is_empty())
        {
            Reason::ConditionalMagazine
        } else {
            Reason::CompetingDeclarations
        };
        let magazine = reference(
            slots.primary_magazine(),
            item_definitions::PATH,
            targets.items,
        )?;
        let declared = magazine.as_ref().and_then(|cell| cell.value);
        let linked = match declared {
            Some(target) if target != key.record => {
                read_container(parsed, target, targets, cancel)?.index()
            }
            _ => None,
        };
        let secondary_magazines = completeness::list(PATH, slots.secondary_magazines(), |slot| {
            Ok(Secondary {
                magazine_record_index: reference(
                    slot.magazine(),
                    item_definitions::PATH,
                    targets.items,
                )?,
                condition_state: slot.condition().state(),
            })
        })?;
        let defaults = defaults(parsed, key, slots, targets, cancel)?;
        Ok(Self {
            reason,
            should_ignore_primary_ammo_container: ignored,
            direct_ammo_record_index: container(bindings, targets)?.index(),
            magazine_record_index: magazine,
            linked_ammo_record_index: linked,
            secondary_magazines,
            defaults,
        })
    }
}

fn original_slots<'read, 'source>(
    bindings: &'read [AmmoBinding<'source>],
    key: ComponentKey,
) -> Result<&'read WeaponMagazineSlots<'source>, ReducedError> {
    let mut found = None;
    for binding in bindings {
        if let AmmoBinding::WeaponMagazineSlots { value } = binding
            && ComponentKey::read(value.owner(), PATH)? == key
        {
            if found.is_some() {
                return Err(ReducedError::IncompleteScope(PATH));
            }
            found = Some(value.as_ref());
        }
    }
    found.ok_or(ReducedError::IncompleteScope(PATH))
}

fn reference(
    slot: &SourcedValue<Box<SourceRecordReference<'_>>>,
    table: &'static str,
    targets: &RecordTargets,
) -> Result<Option<Cell<u32>>, ReducedError> {
    let cell = completeness::cell(PATH, slot)?;
    let Some(link) = cell.value else {
        return Ok(None);
    };
    let Some(index) = link.resolved_index() else {
        return Ok(None);
    };
    let guid = super::required(&link.guid)?
        .value
        .ok_or(ReducedError::IncompleteScope(PATH))?;
    targets.verify(table, index, guid.get())?;
    let mut result = super::required(link.target_record_index())?.map(|v| *v);
    result.contains_encrypted_source = cell::merge_encryption(
        result.contains_encrypted_source,
        cell.contains_encrypted_source,
    );
    Ok(Some(result))
}

fn container(
    bindings: &[AmmoBinding<'_>],
    targets: &Targets<'_>,
) -> Result<Container<Cell<u32>>, ReducedError> {
    Container::from_bindings(bindings, |slot| {
        let index = reference(
            slot.primary_ammo(),
            ammo_definitions::PATH,
            targets.ammunition,
        )?;
        Ok(index.map_or(
            Container::Unplaced(UnplacedReason::UnresolvedAmmo),
            Container::Unique,
        ))
    })
}

fn read_container(
    parsed: &ParsedCatalogQueries<'_>,
    index: u32,
    targets: &Targets<'_>,
    cancel: Option<&CancelToken>,
) -> Result<Container<Cell<u32>>, ReducedError> {
    parsed.with_weapon_sources(index, cancel, |snapshot| {
        completeness::inventory(PATH, snapshot.availability(), snapshot.coverage())?;
        match snapshot.rows() {
            [] => Ok(Container::Absent),
            [source] => container(&source.ammo_bindings, targets),
            _ => Err(ReducedError::IncompleteScope(PATH)),
        }
    })?
}

fn defaults(
    parsed: &ParsedCatalogQueries<'_>,
    key: ComponentKey,
    slots: &WeaponMagazineSlots<'_>,
    targets: &Targets<'_>,
    cancel: Option<&CancelToken>,
) -> Result<Defaults, ReducedError> {
    let mut defaults = Defaults::default();
    let mut complete = true;
    let summary = parsed.visit_loadout_owners(
        LoadoutOwnerSelection::RecordIndices(&[key.record]),
        cancel,
        |owner| -> Result<(), ReducedError> {
            if owner.record_index != key.record || owner.entity_guid != key.guid.get() {
                return Err(ReducedError::IncompleteScope(PATH));
            }
            complete = owner.dependencies.is_complete();
            let Some(row) = &owner.row else { return Ok(()) };
            complete &= row.port_inventory_complete;
            for port in row.ports() {
                defaults.collect(slots, port, |index, identity| {
                    completeness::value(PATH, port.name())?;
                    let target = super::required(identity.target_guid())?
                        .value
                        .ok_or(ReducedError::IncompleteScope(PATH))?;
                    super::required(identity.target_record_index())?;
                    targets
                        .items
                        .verify(item_definitions::PATH, index, target.get())?;
                    read_container(parsed, index, targets, cancel)
                })?;
            }
            Ok(())
        },
    )?;
    completeness::inventory(PATH, summary.availability, &summary.coverage)?;
    defaults.check_coverage(
        complete
            && summary.dependencies_complete
            && summary.missing_record_indices.is_empty()
            && summary.coverage.incomplete_fields.is_empty(),
    );
    Ok(defaults)
}
