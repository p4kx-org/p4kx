// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{StructValue, Value as Original};
use serde_json::Value;

use crate::real_archive_item_components::cell;

use super::fields::{self, Fields, Mapping, Shape};
use super::{Family, TestResult};

const DEGRADATION: &[Mapping] = &[(
    "StopDegradingIfDestroyed",
    "stopDegradingIfDestroyed",
    Shape::Boolean,
)];
const DISTORTION: &[Mapping] = &[
    ("DecayDelay", "decayDelay", Shape::Single),
    ("DecayRate", "decayRate", Shape::Single),
    ("Maximum", "maximum", Shape::Single),
    ("WarningRatio", "warningRatio", Shape::Single),
    ("RecoveryRatio", "recoveryRatio", Shape::Single),
    (
        "PowerRatioAtMaxDistortion",
        "powerRatioAtMaxDistortion",
        Shape::Single,
    ),
    (
        "PowerChangeOnlyAtMaxDistortion",
        "powerChangeOnlyAtMaxDistortion",
        Shape::Boolean,
    ),
];
const COMMON: &[Mapping] = &[
    (
        "InitialAccumulationRatio",
        "initialAccumulationRatio",
        Shape::Single,
    ),
    (
        "AccumulateWhenUnstreamed",
        "accumulateWhenUnstreamed",
        Shape::Boolean,
    ),
    (
        "AccumulateOnlyAfterTractorBeam",
        "accumulateOnlyAfterTractorBeam",
        Shape::Boolean,
    ),
    (
        "AccumulateOnlyWhenAttached",
        "accumulateOnlyWhenAttached",
        Shape::Boolean,
    ),
    (
        "StopAccumulationWhenAttached",
        "stopAccumulationWhenAttached",
        Shape::Boolean,
    ),
    (
        "AccumulationEventThreshold",
        "accumulationEventThreshold",
        Shape::Single,
    ),
    ("PortTags", "portTags", Shape::Text),
    ("RequiredPortTags", "requiredPortTags", Shape::Text),
];
const WEAR: &[Mapping] = &[
    ("MaxLifetimeHours", "maxLifetimeHours", Shape::Single),
    ("UseAsTimer", "useAsTimer", Shape::Boolean),
    ("InitialAgeRatio", "initialAgeRatio", Shape::Single),
    ("InitialUsageRatio", "initialUsageRatio", Shape::Single),
    (
        "AtmosphereMultiplier",
        "atmosphereMultiplier",
        Shape::Single,
    ),
    (
        "DamageConversionRate",
        "damageConversionRate",
        Shape::Single,
    ),
];
pub(super) const ACCUMULATORS: &[&str] = &[
    "SAccumulatorParams",
    "SWearAccumulatorParams",
    "SDirtAccumulatorParams",
    "SWetnessAccumulatorParams",
];
pub(super) const WEAR_OWNED: &[&str] = &[
    "HeatMultipliers",
    "FunctionalityMultiplier",
    "EffectCurve",
    "degradeFromParentParams",
    "DegradationPercentageRTPC",
];

pub(super) fn component(
    fields: &mut Fields,
    source: &StructValue<'_>,
    output: &Value,
    family: Family,
) -> TestResult {
    match family {
        Family::Degradation => {
            fields.members(source, output, DEGRADATION, &["accumulators"])?;
            fields.array(
                source.field("accumulators"),
                cell(output, "accumulators")?,
                accumulator,
            )
        }
        Family::Distortion => fields.members(source, output, DISTORTION, &[]),
    }
}

fn accumulator(fields: &mut Fields, original: &Original<'_>, output: &Value) -> TestResult {
    fields.owned(
        Some(original),
        output,
        ACCUMULATORS,
        |fields, source, output| {
            fields.accumulators += 1;
            let kind = cell(output, "kind")?;
            let (expected, extra): (_, &[Mapping]) = match source.type_name() {
                "SAccumulatorParams" => ("base", &[]),
                "SWearAccumulatorParams" => ("wear", WEAR),
                "SDirtAccumulatorParams" => (
                    "dirt",
                    &[("InitialDirtRatio", "initialDirtRatio", Shape::Single)],
                ),
                "SWetnessAccumulatorParams" => ("wetness", &[]),
                _ => return Err("unrecognized original accumulator type".into()),
            };
            if kind.get("type").and_then(Value::as_str) != Some(expected) {
                return Err(
                    "condition accumulator variant differs from original concrete type".into(),
                );
            }
            let nested = if expected == "wear" { WEAR_OWNED } else { &[] };
            fields::declarations(source, &[COMMON, extra], nested)?;
            fields.selected_members(source, cell(output, "common")?, COMMON)?;
            match expected {
                "wear" => wear(fields, source, cell(kind, "wear")?),
                "dirt" => fields.selected_members(source, kind, extra),
                _ => Ok(()),
            }
        },
    )
}

fn wear(fields: &mut Fields, source: &StructValue<'_>, output: &Value) -> TestResult {
    fields.selected_members(source, output, WEAR)?;
    fields.owned(
        source.field("HeatMultipliers"),
        cell(output, "heatMultipliers")?,
        &["HeatDegradation"],
        heat,
    )?;
    fields.owned(
        source.field("FunctionalityMultiplier"),
        cell(output, "functionalityMultiplier")?,
        &["FunctionalityDegradation"],
        functionality,
    )?;
    fields.owned(
        source.field("EffectCurve"),
        cell(output, "effectCurve")?,
        &["BezierCurve"],
        curve,
    )?;
    fields.owned(
        source.field("degradeFromParentParams"),
        cell(output, "degradeFromParentParams")?,
        &["DegradeFromParentParams"],
        parent,
    )?;
    fields.owned(
        source.field("DegradationPercentageRTPC"),
        cell(output, "degradationPercentageRtpc")?,
        &["AudioRtpc"],
        |fields, source, output| {
            fields.members(source, output, &[("rtpc", "rtpc", Shape::Text)], &[])
        },
    )
}

fn heat(fields: &mut Fields, source: &StructValue<'_>, output: &Value) -> TestResult {
    fields.members(
        source,
        output,
        &[
            (
                "NormalTemperatureMultiplier",
                "normalTemperatureMultiplier",
                Shape::Single,
            ),
            (
                "OverheatTemperatureMultiplier",
                "overheatTemperatureMultiplier",
                Shape::Single,
            ),
        ],
        &[],
    )
}

fn functionality(fields: &mut Fields, source: &StructValue<'_>, output: &Value) -> TestResult {
    fields.members(
        source,
        output,
        &[("UsePowerRatio", "usePowerRatio", Shape::Boolean)],
        &["FunctionalityMultiplyCurve"],
    )?;
    fields.owned(
        source.field("FunctionalityMultiplyCurve"),
        cell(output, "functionalityMultiplyCurve")?,
        &["BezierCurve"],
        curve,
    )
}

fn parent(fields: &mut Fields, source: &StructValue<'_>, output: &Value) -> TestResult {
    fields.members(
        source,
        output,
        &[
            ("degradeOneAtATime", "degradeOneAtATime", Shape::Boolean),
            ("resourceDeltaType", "resourceDeltaType", Shape::Enumeration),
            ("resourceType", "resourceType", Shape::Enumeration),
            (
                "resourceToDegradationRate",
                "resourceToDegradationRate",
                Shape::Single,
            ),
        ],
        &[],
    )
}

fn curve(fields: &mut Fields, source: &StructValue<'_>, output: &Value) -> TestResult {
    fields.members(
        source,
        output,
        &[("useLUT", "useLut", Shape::Boolean)],
        &["points"],
    )?;
    fields.array(
        source.field("points"),
        cell(output, "points")?,
        |fields, original, output| {
            fields.owned(
                Some(original),
                output,
                &["Vec2"],
                |fields, source, output| {
                    fields.curve_points += 1;
                    fields.members(
                        source,
                        output,
                        &[("x", "x", Shape::Single), ("y", "y", Shape::Single)],
                        &[],
                    )
                },
            )
        },
    )
}
