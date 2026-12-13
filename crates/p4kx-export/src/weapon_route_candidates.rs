// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{FieldOrigin, SourceValue, SourcedValue};

use super::linked_reader::LinkedMagazine;
use super::selection::CandidateLinks;
use super::{
    LinkedAmmunitionReader, MagazineChoice, OriginalFlowFields, OwnRoute, ProjectileAmmoRole,
    ProjectileSelector, Selection, WeaponMagazineSlots, select_role,
};
use crate::CatalogError;
use crate::catalog_v3::catalog_weapon_actions::WeaponActions;
use crate::catalog_v3::catalog_weapon_magazine_slots::MAGAZINE_TARGET;
use crate::catalog_v3::item_component_owner::ComponentOwner;
use crate::definition_reference::DefinitionStatus;
use crate::export_ledger::ExportLedger;

/// Original default container slot for an owner without a selected launcher.
pub(crate) struct OwnerDeclaration {
    pub(crate) owner: ComponentOwner,
    pub(crate) selection: SourcedValue<Selection>,
}

impl OwnerDeclaration {
    pub(super) fn read<'source>(
        fields: &OriginalFlowFields<'_, '_, 'source>,
        weapon: &WeaponActions<'source>,
        route: &OwnRoute<'_, 'source>,
        magazine: &WeaponMagazineSlots<'source>,
        choice: &MagazineChoice<'source>,
    ) -> Result<Self, CatalogError> {
        let mut origins = vec![weapon.fire_actions().origin()];
        let selected = select_role(
            fields,
            route,
            magazine,
            choice,
            ProjectileAmmoRole::Primary,
            route.origin(),
            &mut origins,
        )?;
        Ok(Self {
            owner: weapon.owner().clone(),
            selection: fields
                .sources()
                .value_with_origins(SourceValue::Present(selected), &origins)?,
        })
    }
}

pub(super) fn read<'source>(
    fields: &OriginalFlowFields<'_, '_, 'source>,
    reader: &LinkedAmmunitionReader<'_, 'source>,
    route: &OwnRoute<'_, 'source>,
    magazine: &WeaponMagazineSlots<'source>,
    selector: &ProjectileSelector<'_, 'source>,
    origins: &[&FieldOrigin],
    ledger: &mut ExportLedger,
) -> Result<Option<Box<CandidateLinks>>, CatalogError> {
    let inputs = magazine.route_inputs();
    if !matches!(route, OwnRoute::Unique { .. }) || !inputs.permits_linked_route() {
        return Ok(None);
    }
    let Some(reference) = inputs.primary().value() else {
        return Ok(None);
    };
    if !matches!(reference.status, DefinitionStatus::Present)
        || reference.target_type.value().copied() != Some(MAGAZINE_TARGET)
    {
        return Ok(None);
    }
    let Some(role) = selector
        .label
        .value()
        .copied()
        .and_then(ProjectileAmmoRole::from_label)
    else {
        return Ok(None);
    };
    let resolve = |choice: &MagazineChoice<'source>| {
        select_role(
            fields,
            route,
            magazine,
            choice,
            role,
            selector.label.origin(),
            &mut origins.to_vec(),
        )
    };
    let Selection::Selected {
        ammo_record_index: direct,
        ..
    } = resolve(&MagazineChoice::Own)?
    else {
        return Ok(None);
    };
    let linked = LinkedMagazine::read(reader, fields, magazine.owner(), None, reference, ledger)?;
    let Selection::SelectedLinkedMagazine {
        ammo_record_index: linked,
        magazine_record_index: magazine,
        ..
    } = resolve(&MagazineChoice::Linked(linked))?
    else {
        return Ok(None);
    };
    Ok(Some(Box::new(CandidateLinks {
        direct,
        linked,
        magazine,
    })))
}
