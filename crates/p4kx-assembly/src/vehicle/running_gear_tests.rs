// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::support::{self, TestResult};
use crate::{MovementSetting, RunningGearNumber};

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
            .filter(|(role, _)| *role == p4kx_extraction::SourceUseRole::Conversion)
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
        Ok(())
    })
}
