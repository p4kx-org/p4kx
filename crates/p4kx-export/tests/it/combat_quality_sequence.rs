// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::Deserialize;
use serde_json::{Value, json};

use super::combat_quality_loadout;
use super::combat_quality_parity::{self, TestResult};
use super::combat_quality_vectors::Tolerance;

const VECTORS: &str = include_str!("../../../../docs/examples/catalog-combat-quality-v3.json");
const SECONDS_PER_MINUTE: f64 = 60.0;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Fixture {
    #[serde(rename = "fixtureVersion")]
    version: u32,
    formula_version: u32,
    catalog_schema_version: u32,
    inherits: String,
    measured_cases: Vec<Value>,
    metric: String,
    unit: String,
    assumption: String,
    tolerance: Tolerance,
    sequences: Vec<Sequence>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sequence {
    id: String,
    mode: Mode,
    steps: Vec<Step>,
    expected: Value,
}

#[derive(Deserialize)]
enum Mode {
    Automatically,
    Individually,
    Looping,
    #[serde(other)]
    Unknown,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    alpha: Option<f64>,
    #[serde(rename = "fireRate")]
    _child_rate: f64,
    delay: Option<f32>,
    unit: Unit,
    repetitions: i32,
}

#[derive(Deserialize)]
enum Unit {
    #[serde(rename = "RPM")]
    Rpm,
    Seconds,
    #[serde(other)]
    Unknown,
}

impl Sequence {
    fn nominal_dps(&self) -> Option<f64> {
        if matches!(self.mode, Mode::Unknown) || self.steps.is_empty() {
            return None;
        }
        let mut damage = 0.0;
        let mut time = 0.0;
        for step in &self.steps {
            let count = f64::from(step.repetitions);
            let delay = f64::from(step.delay?);
            let alpha = step.alpha?;
            if count <= 0.0 || delay <= 0.0 || alpha < 0.0 || !delay.is_finite() {
                return None;
            }
            let interval = match step.unit {
                Unit::Rpm => SECONDS_PER_MINUTE / delay,
                Unit::Seconds => delay,
                Unit::Unknown => return None,
            };
            let step_damage = count * alpha;
            let step_time = count * interval;
            damage += step_damage;
            time += step_time;
        }
        let value = damage / time;
        value.is_finite().then_some(value)
    }
}

#[test]
fn shared_sequence_vectors_extend_version_two() -> TestResult {
    let fixture: Fixture = serde_json::from_str(VECTORS)?;
    assert_eq!(
        (
            fixture.version,
            fixture.formula_version,
            fixture.catalog_schema_version
        ),
        (1, 3, 3)
    );
    assert_eq!(fixture.inherits, "catalog-combat-quality-v2.json");
    combat_quality_loadout::check_inherited_cases()?;
    assert!(fixture.measured_cases.is_empty(), "synthetic cases only");
    assert_eq!(fixture.metric, "sequenceNominalDps");
    assert_eq!(fixture.unit, "damagePointsPerSecond");
    assert!(
        !fixture.assumption.is_empty(),
        "estimates require an assumption"
    );
    assert!(!fixture.sequences.is_empty(), "missing sequence cases");
    for sequence in fixture.sequences {
        let actual = sequence.nominal_dps().map_or_else(
            || json!({"status": "unavailable"}),
            |value| json!({"status": "estimated", "value": value}),
        );
        combat_quality_parity::compare(
            &actual,
            &sequence.expected,
            &fixture.tolerance,
            &sequence.id,
        )?;
    }
    Ok(())
}
