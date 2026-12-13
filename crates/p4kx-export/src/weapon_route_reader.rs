// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{FieldOrigin, SourceValue};

use super::{
    ActionSlots, AmmoBinding, LinkedAmmunitionReader, LinkedMagazineRead, MagazineChoice,
    OriginalFlowFields, OwnRoute, OwnerDeclaration, ProjectionRoutes, Selection,
    WeaponMagazineSlots, WeaponProjectileAmmoSelection, candidates, magazine_for, select,
};
use crate::catalog_v3::catalog_weapon_actions::{
    ActionScope, FireSlot, ProjectileAction, ProjectileSelector, WeaponActions,
};
use crate::export_ledger::ExportLedger;
use crate::item_stats::MagazineRead;
use crate::{CatalogError, ExportAccountingError};

pub(crate) fn read<'source>(
    fields: &OriginalFlowFields<'_, '_, 'source>,
    reader: &LinkedAmmunitionReader<'_, 'source>,
    weapons: &[WeaponActions<'source>],
    bindings: &[AmmoBinding<'source>],
    observed: Option<MagazineRead<'_, 'source>>,
    ledger: &mut ExportLedger,
    scope: ActionScope,
) -> Result<ProjectionRoutes, CatalogError> {
    let mut output = ProjectionRoutes::default();
    if weapons.is_empty() {
        return Ok(output);
    }
    let route = OwnRoute::read(fields, reader.projection.original(), weapons, bindings)?;
    let linked = observed.and_then(|observed| LinkedMagazineRead::capture(observed.into_parts().1));
    for weapon in weapons {
        let start = output.selections.len();
        let magazine = magazine_for(weapon, bindings)?;
        let actions = weapon
            .fire_actions()
            .value()
            .map(|slots| ActionSlots::read(fields, weapon, slots))
            .transpose()?;
        let mut context = SelectionContext {
            route: &route,
            weapon,
            magazine,
            linked,
            actions,
            choice: None,
            scope,
        };
        weapon.visit_fire_slots(scope, |entry| {
            fields.check_cancel()?;
            if let Some(selected) = context.read_slot(fields, reader, entry, ledger)? {
                output.selections.push(selected);
            }
            Ok(())
        })?;
        if start == output.selections.len() && scope == ActionScope::WithChildren {
            let choice = magazine_choice(
                &mut context.choice,
                reader,
                fields,
                &route,
                magazine,
                linked,
                ledger,
            )?;
            output.declarations.push(OwnerDeclaration::read(
                fields, weapon, &route, magazine, choice,
            )?);
        }
    }
    Ok(output)
}

struct SelectionContext<'read, 'source> {
    route: &'read OwnRoute<'read, 'source>,
    weapon: &'read WeaponActions<'source>,
    magazine: &'read WeaponMagazineSlots<'source>,
    linked: Option<LinkedMagazineRead<'read, 'source>>,
    actions: Option<ActionSlots>,
    choice: Option<MagazineChoice<'source>>,
    scope: ActionScope,
}

impl<'source> SelectionContext<'_, 'source> {
    fn read_slot(
        &mut self,
        fields: &OriginalFlowFields<'_, '_, 'source>,
        reader: &LinkedAmmunitionReader<'_, 'source>,
        entry: FireSlot<'_>,
        ledger: &mut ExportLedger,
    ) -> Result<Option<WeaponProjectileAmmoSelection>, CatalogError> {
        let route = self.route;
        let magazine = self.magazine;
        let slot = entry.target;
        let Some(&index) = slot.value() else {
            return Ok(None);
        };
        let original = self
            .weapon
            .action(index)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let Some(ref projectile) = original.selector else {
            return Ok(None);
        };
        let actions = self
            .actions
            .as_ref()
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let mut origins = projectile_origins(actions, self.weapon, entry, &original, projectile);
        let selection = match actions {
            ActionSlots::Repeated(_) => Selection::AmbiguousAction,
            ActionSlots::Incomplete(_) => Selection::IncompleteActions,
            ActionSlots::Complete(_) => {
                let choice = magazine_choice(
                    &mut self.choice,
                    reader,
                    fields,
                    route,
                    magazine,
                    self.linked,
                    ledger,
                )?;
                select(
                    fields,
                    route,
                    magazine,
                    choice,
                    &original,
                    projectile.label,
                    &mut origins,
                )?
            }
        };
        let candidates = if self.scope == ActionScope::WithChildren
            && matches!(selection, Selection::OtherMagazineRoute)
        {
            candidates::read(
                fields, reader, route, magazine, projectile, &origins, ledger,
            )?
        } else {
            None
        };
        Ok(Some(WeaponProjectileAmmoSelection::new(
            self.weapon.owner().clone(),
            original.source_ordinal.clone(),
            fields
                .sources()
                .value_with_origins(SourceValue::Present(selection), &origins)?,
            candidates,
        )))
    }
}

fn projectile_origins<'origin>(
    actions: &'origin ActionSlots,
    weapon: &'origin WeaponActions<'_>,
    slot: FireSlot<'origin>,
    action: &ProjectileAction<'origin, '_>,
    projectile: &ProjectileSelector<'origin, '_>,
) -> Vec<&'origin FieldOrigin> {
    let mut origins = vec![
        actions.origin(),
        weapon.fire_actions().origin(),
        slot.target.origin(),
        action.source_ordinal.origin(),
        projectile.launcher_origin,
        projectile.label.origin(),
    ];
    if slot.root.value() != slot.target.value() {
        origins.push(slot.root.origin());
    }
    origins
}

fn magazine_choice<'choice, 'source>(
    choice: &'choice mut Option<MagazineChoice<'source>>,
    reader: &LinkedAmmunitionReader<'_, 'source>,
    fields: &OriginalFlowFields<'_, '_, 'source>,
    route: &OwnRoute<'_, 'source>,
    magazine: &WeaponMagazineSlots<'source>,
    linked: Option<LinkedMagazineRead<'_, 'source>>,
    ledger: &mut ExportLedger,
) -> Result<&'choice MagazineChoice<'source>, CatalogError> {
    if choice.is_none() {
        *choice = Some(MagazineChoice::read(
            reader, fields, route, magazine, linked, ledger,
        )?);
    }
    choice
        .as_ref()
        .ok_or_else(|| ExportAccountingError::ConflictingSourceDatum.into())
}
