// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Effective wheel settings and movement declarations in document order.

use schemars::JsonSchema;
use serde::Serialize;

use super::VehicleImplementation;

/// A parsed numeric attribute or the spelling that failed conversion.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
#[non_exhaustive]
pub enum RunningGearNumber<T> {
    /// A finite value.
    Value(T),
    /// A present attribute that did not yield a usable number.
    Invalid {
        /// The original spelling.
        invalid: String,
    },
}

/// The settings of an effective vehicle with wheel parts.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct RunningGear {
    /// The selected modification name, when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modification: Option<String>,
    /// Wheel parts in depth-first order.
    pub wheels: Vec<RunningWheel>,
    /// Movement declarations in depth-first order.
    pub movement: Vec<MovementModel>,
}

/// One effective wheel part, even when its settings are missing or repeated.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct RunningWheel {
    /// Zero-based sibling indices from the effective top-level parts.
    pub part_path: Vec<usize>,
    /// The optional authored part name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part_name: Option<String>,
    /// All direct wheel settings in child order.
    pub settings: Vec<WheelSettings>,
}

/// Numeric declarations on one `SubPartWheel` element.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct WheelSettings {
    /// The optional target identifier on the settings element.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The stated axle index.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub axle: Option<RunningGearNumber<i32>>,
    /// Signed damping, including negative values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damping: Option<RunningGearNumber<f64>>,
    /// Spring stiffness.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stiffness: Option<RunningGearNumber<f64>>,
    /// Stiffness weight.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stiffness_weight: Option<RunningGearNumber<f64>>,
    /// Suspension length.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub susp_length: Option<RunningGearNumber<f64>>,
    /// Maximum length.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub len_max: Option<RunningGearNumber<f64>>,
    /// Minimum friction.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_friction: Option<RunningGearNumber<f64>>,
    /// Maximum friction.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_friction: Option<RunningGearNumber<f64>>,
    /// Slip friction modifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slip_friction_mod: Option<RunningGearNumber<f64>>,
    /// Rim radius.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rim_radius: Option<RunningGearNumber<f64>>,
    /// Torque scale.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub torque_scale: Option<RunningGearNumber<f64>>,
}

/// A direct movement model, including one with no recognized settings.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct MovementModel {
    /// Zero-based XML child indices from the effective vehicle root.
    pub path: [usize; 2],
    /// The authored movement element name.
    pub model: String,
    /// Recognized blocks in depth-first order.
    pub settings: Vec<MovementSetting>,
}

/// A movement declaration addressed relative to its model.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[non_exhaustive]
pub enum MovementSetting {
    /// One physics block.
    Physics {
        /// Zero-based XML child indices from this model.
        path: Vec<usize>,
        /// The selected physics settings.
        settings: Box<MovementPhysics>,
    },
    /// Damping and suspension on a `WheeledLegacy` block.
    Legacy {
        /// Zero-based XML child indices from this model.
        path: Vec<usize>,
        /// The declared suspension settings.
        settings: Box<LegacySuspension>,
    },
    /// One gear block, including an empty one.
    Gears {
        /// Zero-based XML child indices from this model.
        path: Vec<usize>,
        /// The optional target identifier.
        #[serde(skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        /// The declared attributes other than `id`, in document order.
        ratios: Vec<GearRatio>,
    },
}

/// A named gear attribute without inferred defaults.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct GearRatio {
    /// Original attribute name.
    pub name: String,
    /// The declared ratio.
    pub ratio: RunningGearNumber<f64>,
}

/// Suspension attributes of one `WheeledLegacy` block.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct LegacySuspension {
    /// The optional target identifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Damping of the movement model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damping: Option<RunningGearNumber<f64>>,
    /// Stabilizer setting.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stabilizer: Option<RunningGearNumber<f64>>,
    /// Lower suspension damping declaration.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub susp_damping_min: Option<RunningGearNumber<f64>>,
    /// Upper suspension damping declaration.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub susp_damping_max: Option<RunningGearNumber<f64>>,
    /// Speed associated with the maximum suspension damping.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub susp_damping_max_speed: Option<RunningGearNumber<f64>>,
}

/// Effective movement physics coefficients.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct MovementPhysics {
    /// The optional target identifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Longitudinal friction coefficient.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub k_longitudinal_friction: Option<RunningGearNumber<f64>>,
    /// Lateral friction coefficient.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub k_lateral_friction: Option<RunningGearNumber<f64>>,
    /// Brake torque.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brake_torque: Option<RunningGearNumber<f64>>,
    /// The authored wheel speed parameter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w_wheels_max: Option<RunningGearNumber<f64>>,
    /// Gravity strength.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gravity_strength: Option<RunningGearNumber<f64>>,
    /// Freefall gravity strength.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gravity_freefall_strength: Option<RunningGearNumber<f64>>,
}

impl VehicleImplementation {
    /// Borrows the settings of the effective wheel parts and their movement blocks.
    #[must_use]
    pub fn running_gear(&self) -> Option<&RunningGear> {
        self.running_gear.as_deref()
    }
}
