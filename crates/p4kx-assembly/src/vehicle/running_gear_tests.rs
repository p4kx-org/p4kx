// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_extraction::SourceUseRole;
use serde_json::Value;

use super::support::{self, TestResult};
use crate::{MovementSetting, RunningGearNumber, VehicleImplementation, VehicleXmlSite};

#[test]
fn six_equal_wheels_keep_distinct_paths_and_legacy_damping_has_its_own_scope() -> TestResult {
    let wheel =
        r#"<Part class="SubPartWheel"><SubPartWheel damping="-0.45" stiffness="0"/></Part>"#;
    let xml = format!(
        r#"<Vehicle><Parts>{}</Parts><MovementParams>
        <ArcadeWheeled><FakeGears first="3"/><WheeledLegacy damping="0.11" suspDampingMin="0"/></ArcadeWheeled>
        <AnotherModel/>
        </MovementParams></Vehicle>"#,
        wheel.repeat(6)
    );
    support::with_vehicle(xml.as_bytes(), None, "", true, |vehicle, _| {
        let gear = vehicle.running_gear().ok_or("wheeled vehicle")?;
        assert_eq!(gear.wheels.len(), 6);
        for (index, wheel) in gear.wheels.iter().enumerate() {
            assert_eq!(wheel.part_path, [index]);
            assert_eq!(
                wheel.settings[0].damping,
                Some(RunningGearNumber::Value(-0.45))
            );
        }
        assert_eq!(gear.movement.len(), 2);
        assert_eq!(gear.movement[0].model, "ArcadeWheeled");
        assert_eq!(gear.movement[1].settings, []);
        let [MovementSetting::Legacy { settings, .. }] = gear.movement[0].settings.as_slice()
        else {
            return Err("only the declared legacy suspension is present".into());
        };
        assert_eq!(settings.damping, Some(RunningGearNumber::Value(0.11)));
        assert_eq!(
            settings.susp_damping_min,
            Some(RunningGearNumber::Value(0.0))
        );
        Ok(())
    })
}

const VEHICLE: &[u8] = br#"<Vehicle>
    <Parts><Part name="body"><Parts>
        <Part class="SubPartWheel" skipPart="true"/>
        <Part name="front" class="SubPartWheel"><SubPartWheel id="front" axle="0"
            damping="-1" stiffness="45000" suspLength="0.3" lenMax="0.55"/></Part>
        <Part class="SubPartWheel"><SubPartWheel axle="2bad" damping="NaN"/>
            <SubPartWheel stiffness="0"/></Part>
        <Part class="SubPartWheel"/>
    </Parts></Part></Parts>
    <MovementParams><Wheeled><PhysicsParams kLongitudinalFriction="1.25">
        <Gears id="box" reverse="-2" neutral="0" first="12"/>
    </PhysicsParams></Wheeled></MovementParams>
    <Modifications>
        <Modification name="Observed"><Elems>
            <Elem idRef="front" name="damping" value="-0.9"/>
            <Elem idRef="box" name="first" value="11"/>
        </Elems></Modification>
        <Modification name="Other"><Elems>
            <Elem idRef="front" name="damping" value="99"/>
        </Elems></Modification>
    </Modifications>
</Vehicle>"#;

#[test]
fn selected_overrides_keep_their_sources_and_explicit_gears() -> TestResult {
    support::with_vehicle(VEHICLE, None, "Observed", true, |vehicle, _| {
        let gear = vehicle.running_gear().ok_or("wheeled vehicle")?;
        assert_eq!(gear.modification.as_deref(), Some("Observed"));
        assert_eq!(gear.wheels.len(), 3);
        assert_eq!(gear.wheels[0].part_path, [0, 0]);
        let front = &gear.wheels[0].settings[0];
        assert_eq!(front.damping, Some(RunningGearNumber::Value(-0.9)));
        assert_eq!(front.susp_length, Some(RunningGearNumber::Value(0.3)));
        let [
            MovementSetting::Physics { settings, .. },
            MovementSetting::Gears { path, ratios, .. },
        ] = gear.movement[0].settings.as_slice()
        else {
            return Err("expected physics and gears".into());
        };
        assert_eq!(
            settings.k_longitudinal_friction,
            Some(RunningGearNumber::Value(1.25))
        );
        assert_eq!(gear.movement[0].model, "Wheeled");
        assert_eq!(gear.movement[0].path, [1, 0]);
        assert_eq!(path, &[0, 0]);
        assert_eq!(ratios.len(), 3);
        assert!(
            ratios
                .iter()
                .any(|r| r.name == "first" && r.ratio == RunningGearNumber::Value(11.0))
        );
        let evidence = vehicle.running_gear_evidence().ok_or("observed")?;
        for (_, inputs) in evidence {
            assert!(inputs.issues().is_empty(), "{:?}", inputs.issues());
        }
        let used = evidence
            .into_iter()
            .filter(|(role, _)| *role == SourceUseRole::Conversion)
            .flat_map(|(_, values)| values.selectors())
            .filter_map(|s| support::base_fragment(s, VEHICLE))
            .collect::<Vec<_>>();
        assert!(used.iter().any(|text| text.contains("-0.9")));
        assert!(!used.iter().any(|text| text.contains("99")));
        Ok(())
    })
}

#[test]
fn unselected_overrides_and_skipped_parts_do_not_supply_values() -> TestResult {
    support::with_vehicle(VEHICLE, None, "", false, |vehicle, _| {
        let gear = vehicle.running_gear().ok_or("wheeled vehicle")?;
        assert_eq!(
            gear.wheels[0].settings[0].damping,
            Some(RunningGearNumber::Value(-1.0))
        );
        assert_eq!(gear.wheels[1].part_path, [0, 1]);
        let [malformed, sparse] = gear.wheels[1].settings.as_slice() else {
            return Err("expected both settings".into());
        };
        assert_eq!(malformed.id, None);
        assert_eq!(
            malformed.damping,
            Some(RunningGearNumber::Invalid {
                invalid: "NaN".into()
            })
        );
        assert_eq!(
            malformed.axle,
            Some(RunningGearNumber::Invalid {
                invalid: "2bad".into()
            })
        );
        assert_eq!(sparse.damping, None);
        assert_eq!(sparse.stiffness, Some(RunningGearNumber::Value(0.0)));
        assert_eq!(gear.wheels[2].settings, []);
        assert!(vehicle.running_gear_evidence().is_none());
        assert_eq!(vehicle.running_gear_field_evidence().count(), 0);
        Ok(())
    })
}

fn emitted(value: &Value, path: &str, paths: &mut BTreeSet<String>) {
    match value {
        Value::Object(fields) if !fields.is_empty() => {
            for (key, value) in fields {
                emitted(value, &format!("{path}/{key}"), paths);
            }
        }
        Value::Array(values) => {
            paths.insert(path.to_owned());
            for (index, value) in values.iter().enumerate() {
                emitted(value, &format!("{path}/{index}"), paths);
            }
        }
        _ => {
            paths.insert(path.to_owned());
        }
    }
}

fn sites<'a>(
    vehicle: &'a VehicleImplementation,
    path: &str,
    role: SourceUseRole,
) -> TestResult<Vec<&'a VehicleXmlSite>> {
    let (_, groups) = vehicle
        .running_gear_field_evidence()
        .find(|(pointer, _)| *pointer == path)
        .ok_or_else(|| format!("missing field {path}"))?;
    let (_, inputs) = groups
        .into_iter()
        .find(|(actual, _)| *actual == role)
        .ok_or("role")?;
    assert!(inputs.has_complete_coordinates(), "{path} {role:?}");
    Ok(inputs.selectors().collect())
}

#[test]
fn every_emitted_gear_scalar_array_and_empty_object_has_exactly_one_relative_pointer() -> TestResult
{
    let sparse = br#"<Vehicle><Parts><Part class="SubPartWheel"><SubPartWheel/></Part></Parts>
        <MovementParams><WheeledLegacy/><Gears/><PhysicsParams/></MovementParams></Vehicle>"#;
    for (xml, modification) in [
        (VEHICLE, "Observed"),
        (sparse.as_slice(), ""),
        (VEHICLE, ""),
    ] {
        support::with_vehicle(xml, None, modification, true, |vehicle, _| {
            let mut expected = BTreeSet::new();
            emitted(
                &serde_json::to_value(vehicle.running_gear().ok_or("gear")?)?,
                "",
                &mut expected,
            );
            let mut actual = BTreeSet::new();
            for (path, groups) in vehicle.running_gear_field_evidence() {
                assert!(actual.insert(path.to_owned()), "duplicate {path}");
                assert!(
                    groups
                        .iter()
                        .all(|(_, group)| group.has_complete_coordinates()),
                    "{path}"
                );
            }
            assert_eq!(actual, expected, "all and only serialized paths");
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn wheel_values_and_gear_labels_preserve_their_own_assignments() -> TestResult {
    support::with_vehicle(VEHICLE, None, "Observed", true, |vehicle, _| {
        for (path, role, expected) in [
            (
                "/wheels/0/settings/0/damping",
                SourceUseRole::Conversion,
                r#"value="-0.9""#,
            ),
            (
                "/wheels/0/settings/0/stiffness",
                SourceUseRole::Conversion,
                r#"stiffness="45000""#,
            ),
            (
                "/wheels/1/settings/0/axle/invalid",
                SourceUseRole::Conversion,
                r#"axle="2bad""#,
            ),
            (
                "/movement/0/settings/1/ratios/2/name",
                SourceUseRole::Payload,
                r#"first="12""#,
            ),
            (
                "/movement/0/settings/1/ratios/2/ratio",
                SourceUseRole::Conversion,
                r#"value="11""#,
            ),
        ] {
            let values = sites(vehicle, path, role)?;
            let [site] = values.as_slice() else {
                return Err(format!("expected one source for {path}").into());
            };
            assert!(
                support::base_fragment(site, VEHICLE).is_some_and(|text| text.contains(expected)),
                "{path}"
            );
        }
        let selectors = sites(
            vehicle,
            "/wheels/0/settings/0/damping",
            SourceUseRole::Selector,
        )?;
        assert!(
            selectors
                .iter()
                .filter_map(|site| support::base_fragment(site, VEHICLE))
                .any(|text| text.contains("idRef="))
        );
        assert!(
            sites(
                vehicle,
                "/wheels/0/settings/0/stiffness",
                SourceUseRole::Selector
            )?
            .iter()
            .filter_map(|site| support::base_fragment(site, VEHICLE))
            .all(|text| !text.contains("idRef="))
        );
        Ok(())
    })
}

#[test]
fn mixed_patch_and_new_override_keep_the_label_and_numeric_donors_separate() -> TestResult {
    let base = br#"<Vehicle><Parts><Part class="SubPartWheel"><SubPartWheel id="wheel" damping="1" stiffness="2"/></Part></Parts>
        <MovementParams><Model><Gears id="box" first="3"/></Model></MovementParams>
        <Modifications><Modification name="Observed" patchFile="Modifications/scope_Observed.xml">
        <Elems><Elem idRef="box" name="second" value="bad"/></Elems>
        </Modification></Modifications></Vehicle>"#;
    let adjustment = br#"<Modifications><Attributes id="wheel" damping="4"/></Modifications>"#;
    support::with_vehicle(base, Some(adjustment), "Observed", true, |vehicle, _| {
        let plain = sites(
            vehicle,
            "/wheels/0/settings/0/stiffness",
            SourceUseRole::Selector,
        )?;
        assert!(
            plain
                .iter()
                .all(|site| site.file().source().identity().entry_index == Some(0)),
            "an unrelated patch assignment is outside the effective part prefix"
        );
        assert!(
            plain
                .iter()
                .filter_map(|site| support::base_fragment(site, base))
                .any(|text| text.contains("SubPartWheel")),
            "wheel membership requires the part class"
        );
        for (field, expected) in [("damping", 1), ("stiffness", 0)] {
            let path = format!("/wheels/0/settings/0/{field}");
            let values = sites(vehicle, &path, SourceUseRole::Conversion)?;
            let [site] = values.as_slice() else {
                return Err(format!("expected one donor for {path}").into());
            };
            assert_eq!(
                site.file().source().identity().entry_index,
                Some(expected),
                "{path}"
            );
        }
        for (suffix, role, expected) in [
            ("name", SourceUseRole::Payload, r#"name="second""#),
            ("ratio/invalid", SourceUseRole::Conversion, r#"value="bad""#),
        ] {
            let path = format!("/movement/0/settings/0/ratios/1/{suffix}");
            let values = sites(vehicle, &path, role)?;
            let [site] = values.as_slice() else {
                return Err(format!("expected one donor for {path}").into());
            };
            assert!(
                support::base_fragment(site, base).is_some_and(|text| text.contains(expected)),
                "{path}"
            );
        }
        Ok(())
    })
}
