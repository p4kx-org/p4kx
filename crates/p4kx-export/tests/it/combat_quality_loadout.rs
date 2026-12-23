// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};

use super::combat_quality_parity::{self, TestResult};
use super::combat_quality_part::{ChannelTotal, Channels};
use super::combat_quality_ship::{ChannelSum, ValueSum};

const VECTORS: &str = include_str!("../../../../docs/examples/catalog-combat-quality-v2.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Fixture {
    #[serde(rename = "fixtureVersion")]
    version: u32,
    formula_version: u32,
    catalog_schema_version: u32,
    inherits: String,
    measured_cases: Vec<Value>,
    groups: Vec<Group>,
    missiles: Vec<Missiles>,
    bursts: Vec<Burst>,
    cargo: Vec<Cargo>,
    flows: Vec<Flow>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Group {
    slot: String,
    crew_size: Option<u32>,
    pdc: bool,
    allow_vehicle_pilot: Option<bool>,
    turret_base: bool,
    holds_mounts: bool,
    #[serde(rename = "override")]
    assigned: Option<String>,
    expected: String,
}

impl Group {
    fn preset(&self) -> &str {
        if self.pdc {
            &self.slot
        } else if self.crew_size == Some(1) {
            "pilot"
        } else {
            match self.allow_vehicle_pilot {
                Some(false) => &self.slot,
                None if self.turret_base || self.holds_mounts => &self.slot,
                Some(true) | None => "pilot",
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Missiles {
    mounts: Vec<Option<Channels>>,
    expected: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Burst {
    alpha: Channels,
    shot_count: Option<u8>,
    expected: Value,
}

impl Burst {
    fn damage(&self) -> Option<ChannelTotal> {
        let shots = self.shot_count.filter(|count| *count > 0)?;
        let mut damage = self.alpha.clone();
        for channel in damage.values_mut() {
            *channel *= f64::from(shots);
        }
        ChannelTotal::total(damage)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cargo {
    slot: String,
    grids: Vec<Grid>,
    modules: Vec<Module>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Grid {
    mining_only: bool,
    scu: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Module {
    part: String,
    scu: Option<f64>,
    expected: Value,
}

#[derive(Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "camelCase")]
enum Resource {
    Power,
    Cooling,
}

#[derive(Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "camelCase")]
enum Direction {
    Generated,
    Drawn,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Flow {
    resource: Resource,
    direction: Direction,
    unit: String,
    inputs: Vec<Option<f64>>,
    expected: Value,
}

fn check_flows(flows: &[Flow]) {
    let mut groups = BTreeMap::new();
    for flow in flows {
        let key = (&flow.resource, &flow.direction, &flow.unit);
        let totals = groups.entry(key).or_insert_with(ValueSum::<f64>::default);
        for amount in &flow.inputs {
            totals.add(*amount, |left, right| *left += *right);
        }
    }
    for flow in flows {
        let key = (&flow.resource, &flow.direction, &flow.unit);
        let result = groups.remove(&key).map(ValueSum::finish);
        assert_eq!(json!(result), flow.expected, "{}", flow.unit);
    }
}

fn check_cargo(scenario: &Cargo) {
    for module in &scenario.modules {
        let mut total = ValueSum::<f64>::default();
        for grid in &scenario.grids {
            if !grid.mining_only {
                total.add(grid.scu, |left, right| *left += *right);
            }
        }
        total.add(module.scu, |left, right| *left += *right);
        assert_eq!(
            json!(total.finish()),
            module.expected,
            "{} at {}",
            module.part,
            scenario.slot
        );
    }
}

#[test]
fn shared_loadout_vectors_extend_the_complete_version_one_suite() -> TestResult {
    check_inherited_cases()
}

pub(super) fn check_inherited_cases() -> TestResult {
    let fixture: Fixture = serde_json::from_str(VECTORS)?;
    assert_eq!(
        (
            fixture.version,
            fixture.formula_version,
            fixture.catalog_schema_version
        ),
        (1, 2, 3),
        "loadout fixture, formula and catalog versions"
    );
    assert_eq!(
        fixture.inherits, "catalog-combat-quality-v1.json",
        "parent fixture"
    );
    combat_quality_parity::check_inherited_cases()?;
    assert!(
        fixture.measured_cases.is_empty(),
        "synthetic loadout cases only"
    );
    for group in fixture.groups {
        let actual = group.assigned.as_deref().unwrap_or_else(|| group.preset());
        assert_eq!(actual, group.expected, "{}", group.slot);
    }
    for case in fixture.missiles {
        let mut sum = ChannelSum::default();
        for mount in case.mounts {
            sum.add(mount.and_then(ChannelTotal::total).as_ref());
        }
        assert_eq!(
            json!(sum.finish()),
            case.expected,
            "installed missile damage"
        );
    }
    for burst in fixture.bursts {
        assert_eq!(json!(burst.damage()), burst.expected, "single burst damage");
    }
    for scenario in &fixture.cargo {
        check_cargo(scenario);
    }
    check_flows(&fixture.flows);
    Ok(())
}
