// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Reads the effective XML after patch selection and element overrides.

use super::aggregate_evidence::VehicleEvidenceCapture;
use super::running_gear::{
    GearRatio, LegacySuspension, MovementModel, MovementPhysics, MovementSetting, RunningGear,
    RunningGearNumber, RunningWheel, WheelSettings,
};
use super::running_gear_evidence::{Capture, Evidence, Role, Trace};
use crate::VehicleAttributeEvidence;
use crate::markup::Element;

pub(super) struct Reader {
    wheels: Vec<RunningWheel>,
    capture: Option<Capture>,
}

impl Reader {
    pub(super) fn new(prefix: Option<&VehicleEvidenceCapture>) -> Self {
        Self {
            wheels: Vec::new(),
            capture: prefix.map(Capture::from_prefix),
        }
    }

    pub(super) fn selectors(&mut self) -> Option<&mut VehicleEvidenceCapture> {
        Some(&mut self.capture.as_mut()?.wheels)
    }

    pub(super) fn wheel(&mut self, part: &Element, path: &[usize]) {
        let mut wheel = self
            .capture
            .as_mut()
            .map_or_default(|capture| capture.wheel(self.wheels.len()));
        wheel.child("partPath").indices(path.len());
        let part_name = label(&mut wheel, part, "name", "partName");
        let mut settings = Vec::new();
        let mut trace = wheel.child("settings");
        trace.select(part, "$children");
        for node in &part.children {
            trace.select(node, "$name");
            if node.name.eq_ignore_ascii_case("SubPartWheel") {
                settings.push(wheel_settings(trace.child(settings.len()), node));
            }
        }
        trace.shape();
        self.wheels.push(RunningWheel {
            part_path: path.to_vec(),
            part_name,
            settings,
        });
    }

    pub(super) fn finish(
        mut self,
        root: &Element,
        modification: Option<&str>,
    ) -> (Box<RunningGear>, Option<Box<Evidence>>) {
        let mut movement = Vec::new();
        let mut trace = Trace::movement(self.capture.as_mut());
        trace.select(root, "$children");
        for (index, node) in root.children.iter().enumerate() {
            trace.select(node, "$name");
            if node.name.eq_ignore_ascii_case("MovementParams") {
                trace.select(node, "$children");
                for (child_index, model) in node.children.iter().enumerate() {
                    let mut model_trace = trace.child(movement.len());
                    let path = [index, child_index];
                    model_trace.child("path").indices(path.len());
                    model_trace.child("model").element(model, Role::Payload);
                    let mut settings = Vec::new();
                    let mut blocks = model_trace.child("settings");
                    read_movement(&mut blocks, model, &mut Vec::new(), &mut settings);
                    blocks.shape();
                    movement.push(MovementModel {
                        path,
                        model: model.name.clone(),
                        settings,
                    });
                }
            }
        }
        trace.shape();
        let evidence = self
            .capture
            .map(|capture| Box::new(capture.finish(modification.is_some())));
        (
            Box::new(RunningGear {
                modification: modification.map(str::to_owned),
                wheels: self.wheels,
                movement,
            }),
            evidence,
        )
    }
}

fn wheel_settings(mut trace: Trace<'_>, node: &Element) -> WheelSettings {
    let start = trace.count();
    let value = WheelSettings {
        id: label(&mut trace, node, "id", "id"),
        axle: numeric(&mut trace, node, "axle", integer),
        damping: numeric(&mut trace, node, "damping", number),
        stiffness: numeric(&mut trace, node, "stiffness", number),
        stiffness_weight: numeric(&mut trace, node, "stiffnessWeight", number),
        susp_length: numeric(&mut trace, node, "suspLength", number),
        len_max: numeric(&mut trace, node, "lenMax", number),
        min_friction: numeric(&mut trace, node, "minFriction", number),
        max_friction: numeric(&mut trace, node, "maxFriction", number),
        slip_friction_mod: numeric(&mut trace, node, "slipFrictionMod", number),
        rim_radius: numeric(&mut trace, node, "rimRadius", number),
        torque_scale: numeric(&mut trace, node, "torqueScale", number),
    };
    trace.finish_object(node, start);
    value
}

fn physics(mut trace: Trace<'_>, node: &Element) -> MovementPhysics {
    let start = trace.count();
    let value = MovementPhysics {
        id: label(&mut trace, node, "id", "id"),
        k_longitudinal_friction: numeric(&mut trace, node, "kLongitudinalFriction", number),
        k_lateral_friction: numeric(&mut trace, node, "kLateralFriction", number),
        brake_torque: numeric(&mut trace, node, "brakeTorque", number),
        w_wheels_max: numeric(&mut trace, node, "wWheelsMax", number),
        gravity_strength: numeric(&mut trace, node, "gravityStrength", number),
        gravity_freefall_strength: numeric(&mut trace, node, "gravityFreefallStrength", number),
    };
    trace.finish_object(node, start);
    value
}

fn legacy(mut trace: Trace<'_>, node: &Element) -> LegacySuspension {
    let start = trace.count();
    let value = LegacySuspension {
        id: label(&mut trace, node, "id", "id"),
        damping: numeric(&mut trace, node, "damping", number),
        stabilizer: numeric(&mut trace, node, "stabilizer", number),
        susp_damping_min: numeric(&mut trace, node, "suspDampingMin", number),
        susp_damping_max: numeric(&mut trace, node, "suspDampingMax", number),
        susp_damping_max_speed: numeric(&mut trace, node, "suspDampingMaxSpeed", number),
    };
    trace.finish_object(node, start);
    value
}

fn read_movement(
    trace: &mut Trace<'_>,
    node: &Element,
    path: &mut Vec<usize>,
    output: &mut Vec<MovementSetting>,
) {
    trace.select(node, "$name");
    if ["PhysicsParams", "WheeledLegacy", "Gears"]
        .iter()
        .any(|name| node.name.eq_ignore_ascii_case(name))
    {
        let mut block = trace.child(output.len());
        block.child("kind").element(node, Role::Conversion);
        block.child("path").indices(path.len());
        let path = path.clone();
        output.push(if node.name.eq_ignore_ascii_case("PhysicsParams") {
            MovementSetting::Physics {
                path,
                settings: Box::new(physics(block.child("settings"), node)),
            }
        } else if node.name.eq_ignore_ascii_case("WheeledLegacy") {
            MovementSetting::Legacy {
                path,
                settings: Box::new(legacy(block.child("settings"), node)),
            }
        } else {
            MovementSetting::Gears {
                path,
                id: label(&mut block, node, "id", "id"),
                ratios: ratios(block.child("ratios"), node),
            }
        });
    }
    trace.select(node, "$children");
    for (index, child) in node.children.iter().enumerate() {
        path.push(index);
        read_movement(trace, child, path, output);
        path.pop();
    }
}

fn ratios(mut trace: Trace<'_>, node: &Element) -> Vec<GearRatio> {
    trace.select(node, "$attributes");
    let mut ratios = Vec::new();
    for (ordinal, (name, raw)) in node.attributes.iter().enumerate() {
        if !name.eq_ignore_ascii_case("id") {
            let evidence = node
                .origins
                .donor_evidence(name, ordinal)
                .map(AsRef::as_ref);
            let label = node
                .origins
                .attribute_name_evidence(name, ordinal)
                .map(AsRef::as_ref);
            trace.select_name(label);
            let mut entry = trace.child(ratios.len());
            entry.child("name").assignment(label, Role::Payload);
            let ratio = number(raw);
            record_number(entry.child("ratio"), evidence, &ratio);
            ratios.push(GearRatio {
                name: name.clone(),
                ratio,
            });
        }
    }
    trace.shape();
    ratios
}

fn label(trace: &mut Trace<'_>, node: &Element, name: &str, key: &str) -> Option<String> {
    let Some(raw) = node.attribute(name) else {
        trace.missing(node, name);
        return None;
    };
    trace.child(key).assignment(
        node.origins.evidence(name).map(AsRef::as_ref),
        Role::Payload,
    );
    Some(raw.to_owned())
}

fn numeric<T>(
    trace: &mut Trace<'_>,
    node: &Element,
    name: &str,
    parse: fn(&str) -> RunningGearNumber<T>,
) -> Option<RunningGearNumber<T>> {
    let Some(raw) = node.attribute(name) else {
        trace.missing(node, name);
        return None;
    };
    let value = parse(raw);
    record_number(
        trace.child(name),
        node.origins.evidence(name).map(AsRef::as_ref),
        &value,
    );
    Some(value)
}

fn record_number<T>(
    mut trace: Trace<'_>,
    evidence: Option<&VehicleAttributeEvidence>,
    value: &RunningGearNumber<T>,
) {
    match value {
        RunningGearNumber::Value(_) => trace.assignment(evidence, Role::Conversion),
        RunningGearNumber::Invalid { .. } => trace
            .child("invalid")
            .assignment(evidence, Role::Conversion),
    }
}

fn number(raw: &str) -> RunningGearNumber<f64> {
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .map_or_else(
            || RunningGearNumber::Invalid {
                invalid: raw.to_owned(),
            },
            RunningGearNumber::Value,
        )
}

fn integer(raw: &str) -> RunningGearNumber<i32> {
    raw.trim().parse().map_or_else(
        |_| RunningGearNumber::Invalid {
            invalid: raw.to_owned(),
        },
        RunningGearNumber::Value,
    )
}
