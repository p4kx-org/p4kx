// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_foundation::read_text_number;

use super::super::number_diagnostic::NumberField;
use super::super::{VehicleNumberDiagnostic, VehicleNumberUse, VehiclePart, VehicleThresholdKind};
use super::{
    PartThreshold, PartialValue, UnreadableValue, VehicleSums, VehicleTotalFieldUse, VehicleTotals,
    field_use,
};

pub(super) fn part_sums(sums: &mut VehicleSums, part: &VehiclePart) {
    if let Some(mass) = NumberField::Mass.value(part) {
        sums.add_mass(mass);
    }
    if let Some(health) = hull_damage(NumberField::DamageMax.value(part))
        && counts_as_hull(part)
    {
        sums.add_health(health);
    }
}

fn hull_damage(value: Option<f64>) -> Option<f64> {
    value.filter(|health| *health > 0.0)
}

pub(super) fn mass<'vehicle>(
    totals: &mut VehicleTotals,
    part: &'vehicle VehiclePart,
    observe: &mut impl FnMut(VehicleTotalFieldUse<'vehicle>),
    diagnostic: &mut impl FnMut(VehicleNumberUse<'vehicle>),
) {
    let mass = number_of(totals, part, NumberField::Mass, diagnostic);
    let origin = mass.map(|_| part.origin_of(NumberField::Mass.name()));
    field_use::observe_mass(part, origin, observe);
    if let Some((mass, origin)) = mass.zip(origin) {
        totals.sums.add_mass(mass);
        totals.mass_origins.add(origin);
        note_partial(totals, part, NumberField::Mass, mass, diagnostic);
    }
}

pub(super) fn hull<'vehicle>(
    totals: &mut VehicleTotals,
    part: &'vehicle VehiclePart,
    observe: &mut impl FnMut(VehicleTotalFieldUse<'vehicle>),
    diagnostic: &mut impl FnMut(VehicleNumberUse<'vehicle>),
    mut use_threshold: impl FnMut(VehicleThresholdKind, usize),
) {
    let detach = number_of(totals, part, NumberField::DetachRatio, diagnostic);
    let health = hull_damage(number_of(totals, part, NumberField::DamageMax, diagnostic));
    let Some(health) = health else {
        field_use::observe_hull(part, false, None, observe);
        return;
    };
    let origin = part.origin_of(NumberField::DamageMax.name());
    let in_hull = counts_as_hull(part);
    field_use::observe_hull(part, true, in_hull.then_some(origin), observe);
    if in_hull {
        totals.sums.add_health(health);
        totals.health_origins.add(origin);
    }
    let mut damage_used = in_hull;
    let threshold = |damage: f64| PartThreshold {
        part: part.name.clone(),
        health,
        damage,
        origin,
    };
    if let Some(ratio) = part.destroy_ratio {
        let damage = ratio * health;
        if damage > 0.0 {
            use_threshold(VehicleThresholdKind::Destruction, totals.destruction.len());
            totals.destruction.push(threshold(damage));
            damage_used = true;
        }
    } else if let Some(ratio) = detach.filter(|ratio| *ratio > 0.0) {
        use_threshold(VehicleThresholdKind::Detach, totals.detach.len());
        totals.detach.push(threshold(ratio * health));
        damage_used = true;
        note_partial(totals, part, NumberField::DetachRatio, ratio, diagnostic);
    }
    if damage_used {
        note_partial(totals, part, NumberField::DamageMax, health, diagnostic);
    }
}

fn note_partial<'vehicle>(
    totals: &mut VehicleTotals,
    part: &'vehicle VehiclePart,
    field: NumberField,
    read: f64,
    diagnostic: &mut impl FnMut(VehicleNumberUse<'vehicle>),
) {
    if let Some(raw) = part.attribute(field.name())
        && read_text_number(raw).is_some_and(|number| number.is_partial())
    {
        totals.partial.push(PartialValue {
            part: part.name.clone(),
            attribute: field.name(),
            raw: raw.to_owned(),
            read,
        });
        diagnostic(VehicleNumberUse::new(
            VehicleNumberDiagnostic::Partial,
            part,
            field,
        ));
    }
}

fn counts_as_hull(part: &VehiclePart) -> bool {
    part.item_port
        .as_ref()
        .is_none_or(|port| !(port.has_flag("uneditable") || port.has_flag("invisible")))
}

fn number_of<'vehicle>(
    totals: &mut VehicleTotals,
    part: &'vehicle VehiclePart,
    field: NumberField,
    diagnostic: &mut impl FnMut(VehicleNumberUse<'vehicle>),
) -> Option<f64> {
    let raw = part
        .attribute(field.name())
        .filter(|raw| !raw.trim().is_empty())?;
    let parsed = field.value(part);
    if parsed.is_none() {
        totals.unreadable.push(UnreadableValue {
            part: part.name.clone(),
            attribute: field.name(),
            raw: raw.to_owned(),
        });
        diagnostic(VehicleNumberUse::new(
            VehicleNumberDiagnostic::Unreadable,
            part,
            field,
        ));
    } else if read_text_number(raw).is_some_and(|number| number.was_cleaned()) {
        let counter = match field {
            NumberField::Mass => &mut totals.cleaned_mass,
            NumberField::DamageMax | NumberField::DetachRatio => &mut totals.cleaned_damage,
        };
        *counter = counter.saturating_add(1);
        diagnostic(VehicleNumberUse::new(
            VehicleNumberDiagnostic::Cleaned,
            part,
            field,
        ));
    }
    parsed
}
