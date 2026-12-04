// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Reads the effective XML after patch selection and element overrides.

use p4kx_extraction::SourceUseRole;

use super::aggregate_evidence::VehicleEvidenceCapture;
use super::running_gear::{
    GearRatio, LegacySuspension, MovementModel, MovementPhysics, MovementSetting, RunningGear,
    RunningGearNumber, RunningWheel, WheelSettings,
};
use super::{
    VehicleAggregateEvidence, VehicleAggregateIssue, VehicleAttributeEvidence,
    VehicleImplementation,
};
use crate::markup::Element;

#[derive(Debug, Clone)]
pub(super) struct Evidence {
    selectors: VehicleAggregateEvidence,
    values: VehicleAggregateEvidence,
    labels: VehicleAggregateEvidence,
}

impl VehicleImplementation {
    /// Borrows the wheel-specific contributions beyond the shared rolling-part selectors.
    #[must_use]
    pub fn running_gear_evidence(&self) -> Option<[(SourceUseRole, &VehicleAggregateEvidence); 3]> {
        let evidence = self.declarations.running_gear.as_ref()?;
        Some([
            (SourceUseRole::Selector, &evidence.selectors),
            (SourceUseRole::Payload, &evidence.labels),
            (SourceUseRole::Conversion, &evidence.values),
        ])
    }
}

struct Capture {
    selectors: VehicleEvidenceCapture,
    values: VehicleEvidenceCapture,
    labels: VehicleEvidenceCapture,
}

pub(super) struct Reader {
    wheels: Vec<RunningWheel>,
    capture: Option<Capture>,
}

impl Reader {
    pub(super) fn new(observe: bool) -> Self {
        Self {
            wheels: Vec::new(),
            capture: observe.then(|| Capture {
                selectors: VehicleEvidenceCapture::new(),
                values: VehicleEvidenceCapture::new(),
                labels: VehicleEvidenceCapture::new(),
            }),
        }
    }

    pub(super) fn selectors(&mut self) -> Option<&mut VehicleEvidenceCapture> {
        Some(&mut self.capture.as_mut()?.selectors)
    }

    fn observe(&mut self, node: &Element, field: &str) {
        if let Some(selectors) = self.selectors() {
            selectors.element(node, field);
        }
    }

    fn attribute<'a>(&mut self, node: &'a Element, name: &str) -> Option<&'a str> {
        let value = node.attribute(name);
        if let Some(capture) = &mut self.capture {
            if value.is_none() {
                capture.selectors.field(node, name);
            } else {
                let target = if matches!(name, "id" | "name") {
                    &mut capture.labels
                } else {
                    &mut capture.values
                };
                assignment(
                    target,
                    &mut capture.selectors,
                    node.origins.evidence(name).map(AsRef::as_ref),
                );
            }
        }
        value
    }

    pub(super) fn wheel(&mut self, part: &Element, path: &[usize]) {
        self.observe(part, "$children");
        let part_name = self.attribute(part, "name").map(str::to_owned);
        let mut settings = Vec::new();
        for node in &part.children {
            self.observe(node, "$name");
            if node.name.eq_ignore_ascii_case("SubPartWheel") {
                settings.push(self.wheel_settings(node));
            }
        }
        self.wheels.push(RunningWheel {
            part_path: path.to_vec(),
            part_name,
            settings,
        });
    }

    fn wheel_settings(&mut self, node: &Element) -> WheelSettings {
        WheelSettings {
            id: self.attribute(node, "id").map(str::to_owned),
            axle: self.attribute(node, "axle").map(integer),
            damping: self.attribute(node, "damping").map(number),
            stiffness: self.attribute(node, "stiffness").map(number),
            stiffness_weight: self.attribute(node, "stiffnessWeight").map(number),
            susp_length: self.attribute(node, "suspLength").map(number),
            len_max: self.attribute(node, "lenMax").map(number),
            min_friction: self.attribute(node, "minFriction").map(number),
            max_friction: self.attribute(node, "maxFriction").map(number),
            slip_friction_mod: self.attribute(node, "slipFrictionMod").map(number),
            rim_radius: self.attribute(node, "rimRadius").map(number),
            torque_scale: self.attribute(node, "torqueScale").map(number),
        }
    }

    fn physics(&mut self, node: &Element) -> MovementPhysics {
        MovementPhysics {
            id: self.attribute(node, "id").map(str::to_owned),
            k_longitudinal_friction: self.attribute(node, "kLongitudinalFriction").map(number),
            k_lateral_friction: self.attribute(node, "kLateralFriction").map(number),
            brake_torque: self.attribute(node, "brakeTorque").map(number),
            w_wheels_max: self.attribute(node, "wWheelsMax").map(number),
            gravity_strength: self.attribute(node, "gravityStrength").map(number),
            gravity_freefall_strength: self.attribute(node, "gravityFreefallStrength").map(number),
        }
    }

    fn movement(
        &mut self,
        node: &Element,
        path: &mut Vec<usize>,
        output: &mut Vec<MovementSetting>,
    ) {
        self.observe(node, "$name");
        if node.name.eq_ignore_ascii_case("PhysicsParams") {
            output.push(MovementSetting::Physics {
                path: path.clone(),
                settings: Box::new(self.physics(node)),
            });
        } else if node.name.eq_ignore_ascii_case("WheeledLegacy") {
            output.push(MovementSetting::Legacy {
                path: path.clone(),
                settings: Box::new(LegacySuspension {
                    id: self.attribute(node, "id").map(str::to_owned),
                    damping: self.attribute(node, "damping").map(number),
                    stabilizer: self.attribute(node, "stabilizer").map(number),
                    susp_damping_min: self.attribute(node, "suspDampingMin").map(number),
                    susp_damping_max: self.attribute(node, "suspDampingMax").map(number),
                    susp_damping_max_speed: self.attribute(node, "suspDampingMaxSpeed").map(number),
                }),
            });
        } else if node.name.eq_ignore_ascii_case("Gears") {
            self.observe(node, "$attributes");
            let mut ratios = Vec::new();
            for (ordinal, (name, raw)) in node.attributes.iter().enumerate() {
                if !name.eq_ignore_ascii_case("id") {
                    if let Some(capture) = &mut self.capture {
                        assignment(
                            &mut capture.values,
                            &mut capture.selectors,
                            node.origins
                                .donor_evidence(name, ordinal)
                                .map(AsRef::as_ref),
                        );
                    }
                    ratios.push(GearRatio {
                        name: name.clone(),
                        ratio: number(raw),
                    });
                }
            }
            output.push(MovementSetting::Gears {
                path: path.clone(),
                id: self.attribute(node, "id").map(str::to_owned),
                ratios,
            });
        }
        self.observe(node, "$children");
        for (index, child) in node.children.iter().enumerate() {
            path.push(index);
            self.movement(child, path, output);
            path.pop();
        }
    }

    pub(super) fn finish(
        mut self,
        root: &Element,
        modification: Option<&str>,
    ) -> (Box<RunningGear>, Option<Box<Evidence>>) {
        let mut movement = Vec::new();
        self.observe(root, "$children");
        for (index, node) in root.children.iter().enumerate() {
            self.observe(node, "$name");
            if node.name.eq_ignore_ascii_case("MovementParams") {
                self.observe(node, "$children");
                for (child_index, model) in node.children.iter().enumerate() {
                    let mut settings = Vec::new();
                    self.movement(model, &mut Vec::new(), &mut settings);
                    movement.push(MovementModel {
                        path: [index, child_index],
                        model: model.name.clone(),
                        settings,
                    });
                }
            }
        }
        let evidence = self.capture.map(|capture| {
            Box::new(Evidence {
                selectors: capture.selectors.finish(),
                values: capture.values.finish(),
                labels: capture.labels.finish(),
            })
        });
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

fn assignment(
    values: &mut VehicleEvidenceCapture,
    selectors: &mut VehicleEvidenceCapture,
    evidence: Option<&VehicleAttributeEvidence>,
) {
    let Some(evidence) = evidence else {
        values.issue(VehicleAggregateIssue::OriginalEvidenceUnavailable);
        return;
    };
    values.selection(Some(evidence.original().clone()));
    for site in evidence.selectors() {
        selectors.selection(Some(site.clone()));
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
