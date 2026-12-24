// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::support::{self, TestResult};

#[test]
fn scalar_sums_keep_part_order_and_hull_selection_without_diagnostics() -> TestResult {
    let source=br#"<Vehicle><Parts><Part name="chassis" mass="7.5" damageMax="100" detachRatio="0.5">
        <Parts><Part name="damaged" mass="broken" damageMax="20x"/>
        <Part name="negative" mass="-1" damageMax="-20"/>
        <Part name="port" class="ItemPort" mass="2" damageMax="300"><ItemPort flags="invisible"/></Part>
        </Parts></Part></Parts></Vehicle>"#;
    for enabled in [false, true] {
        support::with_vehicle(source, None, "", enabled, |vehicle, _| {
            let checked = vehicle.totals();
            assert_eq!(
                vehicle.part_sums(),
                *checked.sums(),
                "same contributors and sums"
            );
            assert!(
                checked.mass_parts() > 0 && checked.health_parts() > 0,
                "nonempty measurement"
            );
            assert!(
                !checked.detach().is_empty(),
                "threshold present in checked totals"
            );
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn modification_failure_distinguishes_malformed_and_absent_patches() -> TestResult {
    let source=br#"<Vehicle itemPortTags="ship" requiredItemTags="fighter">
        <Modifications><Modification name="Observed" patchFile="Modifications/scope_Observed.xml"/></Modifications>
    </Vehicle>"#;
    for enabled in [false, true] {
        for patch in [None, Some(b"<Patch><Part".as_slice())] {
            support::with_vehicle(source, patch, "Observed", enabled, |vehicle, _| {
                assert_eq!(
                    vehicle.modification_failed(),
                    patch.is_some(),
                    "only malformed patch failed"
                );
                assert_eq!(
                    vehicle.item_port_tags_source().0,
                    Some("ship"),
                    "base attribute still exists"
                );
                Ok(())
            })?;
        }
    }
    Ok(())
}
