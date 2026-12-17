// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use crate::loadout_xml::{MissingAttribute, Node, Scope};
use crate::vehicle::{ITEM_SUBTYPES_ATTRIBUTE, ITEM_TYPE_ATTRIBUTE, PORT_OBSERVED_ATTRIBUTES};
use crate::{ValueOrigin, VehicleAttributeEvidence};

use super::AttributeOrigins;

pub(crate) const PAINT_PORT_ATTRIBUTES: [&str; 2] = ["portTags", "requiredTags"];

pub(super) fn original_sites(
    node: Node<'_, '_>,
    scope: &Scope<'_, '_>,
    attributes: &[(String, String)],
) -> AttributeOrigins {
    let mut origins = AttributeOrigins::default();
    let selection = scope.observes_vehicle_totals()
        || scope.observes_vehicle_port_attributes()
        || scope.observes_vehicle_paint_ports();
    if selection {
        retain_element(&mut origins, node, scope, attributes);
    }
    retain(
        &mut origins,
        node,
        scope,
        attributes,
        "id",
        absence_scope(selection),
    );
    let port = node.name().eq_ignore_ascii_case("ItemPort");
    retain_port_attributes(&mut origins, node, scope, attributes, port);
    retain(
        &mut origins,
        node,
        scope,
        attributes,
        "flags",
        absence_scope(port),
    );
    let is_part = node.name().eq_ignore_ascii_case("Part");
    if selection {
        retain(
            &mut origins,
            node,
            scope,
            attributes,
            "skipPart",
            absence_scope(is_part),
        );
    }
    retain_measurement_attributes(&mut origins, node, scope, attributes, is_part);
    if scope.observes_vehicle_totals() && may_supply_running_gear(node, scope, attributes) {
        // Gear labels are open-ended, and a donor can address a differently named element by id.
        for (name, _) in attributes {
            if origins.evidence(name).is_none() {
                retain(
                    &mut origins,
                    node,
                    scope,
                    attributes,
                    name,
                    MissingAttribute::Omit,
                );
            }
        }
    }
    origins
}

fn retain_element(
    origins: &mut AttributeOrigins,
    node: Node<'_, '_>,
    scope: &Scope<'_, '_>,
    attributes: &[(String, String)],
) {
    origins.set_element(scope.vehicle_element_site(node));
    retain(
        origins,
        node,
        scope,
        attributes,
        "name",
        MissingAttribute::Element,
    );
    if scope.observes_vehicle_totals() && node.name().eq_ignore_ascii_case("Vehicle") {
        for name in ["itemPortTags", "requiredItemTags"] {
            retain(
                origins,
                node,
                scope,
                attributes,
                name,
                MissingAttribute::Element,
            );
        }
    }
}

fn may_supply_running_gear(
    node: Node<'_, '_>,
    scope: &Scope<'_, '_>,
    attributes: &[(String, String)],
) -> bool {
    ["SubPartWheel", "PhysicsParams", "WheeledLegacy", "Gears"]
        .into_iter()
        .any(|name| node.name().eq_ignore_ascii_case(name))
        || is_patch_donor(scope, attributes)
}

fn is_patch_donor(scope: &Scope<'_, '_>, attributes: &[(String, String)]) -> bool {
    scope.is_vehicle_patch()
        && attributes
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("id") && !value.is_empty())
}

fn retain_measurement_attributes(
    origins: &mut AttributeOrigins,
    node: Node<'_, '_>,
    scope: &Scope<'_, '_>,
    attributes: &[(String, String)],
    is_part: bool,
) {
    let part_absence = absence_scope(is_part);
    if scope.observes_vehicle_totals() {
        for (name, missing) in [
            ("class", MissingAttribute::Omit),
            ("mass", part_absence),
            ("damageMax", part_absence),
        ] {
            retain(origins, node, scope, attributes, name, missing);
        }
    }
    if scope.observes_vehicle_thresholds() {
        for (name, missing) in [
            ("detachRatio", part_absence),
            ("damageRatioMin", MissingAttribute::Omit),
        ] {
            retain(origins, node, scope, attributes, name, missing);
        }
    }
}

fn retain_port_attributes(
    origins: &mut AttributeOrigins,
    node: Node<'_, '_>,
    scope: &Scope<'_, '_>,
    attributes: &[(String, String)],
    port: bool,
) {
    let all = scope.observes_vehicle_port_attributes();
    if !all && !scope.observes_vehicle_paint_ports() {
        return;
    }
    let patch_donor = is_patch_donor(scope, attributes);
    let item_type = node.name().eq_ignore_ascii_case("Type");
    if item_type || patch_donor {
        let missing = absence_scope(item_type);
        retain(
            origins,
            node,
            scope,
            attributes,
            ITEM_TYPE_ATTRIBUTE,
            missing,
        );
        if all {
            retain(
                origins,
                node,
                scope,
                attributes,
                ITEM_SUBTYPES_ATTRIBUTE,
                missing,
            );
        }
    }
    if port || patch_donor {
        let observed = if all {
            PORT_OBSERVED_ATTRIBUTES.as_slice()
        } else {
            PAINT_PORT_ATTRIBUTES.as_slice()
        };
        for &name in observed {
            retain(origins, node, scope, attributes, name, absence_scope(port));
        }
    }
}

const fn absence_scope(observe: bool) -> MissingAttribute {
    if observe {
        MissingAttribute::Element
    } else {
        MissingAttribute::Omit
    }
}

fn retain(
    origins: &mut AttributeOrigins,
    node: Node<'_, '_>,
    scope: &Scope<'_, '_>,
    attributes: &[(String, String)],
    name: &str,
    missing: MissingAttribute,
) {
    let Some(site) = scope.vehicle_site(node, name, missing) else {
        return;
    };
    origins.assign(
        name,
        ValueOrigin::Base,
        Some(Arc::new(VehicleAttributeEvidence::new(site, Vec::new()))),
    );
    for (ordinal, (raw_name, _)) in attributes
        .iter()
        .enumerate()
        .filter(|(_, (raw_name, _))| raw_name.eq_ignore_ascii_case(name))
        .skip(1)
    {
        let proof = scope
            .vehicle_site_at(node, ordinal, raw_name)
            .map(|site| Arc::new(VehicleAttributeEvidence::new(site, Vec::new())));
        origins.retain_donor(raw_name, ordinal, proof);
    }
}
