// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_export::catalog_queries::DatasetAvailability;

use super::{Family, TestResult, known_population, matches_text_ids};

#[test]
fn component_definition_parity_requires_exact_scoped_text_ids() {
    let expected = || HashSet::from(["first", "second"]);
    assert!(
        matches_text_ids(expected(), [Some("second"), Some("first")].into_iter()),
        "unique referenced text IDs resolve independently of their row order",
    );
    for rows in [
        [Some("first"), Some("first")],
        [Some("first"), Some("unselected")],
        [Some("first"), None],
    ] {
        assert!(
            !matches_text_ids(expected(), rows.into_iter()),
            "duplicate, foreign and unreadable text IDs cannot establish the requested scope",
        );
    }
    assert!(
        !matches_text_ids(expected(), [Some("first")].into_iter()),
        "a missing protected or public text row cannot establish the requested scope",
    );
}

#[test]
fn component_definition_parity_retains_declared_empty_and_absent_flows() {
    assert!(
        known_population(DatasetAvailability::Available, 0),
        "a declared empty definition family remains available",
    );
    assert!(
        known_population(DatasetAvailability::Absent, 0),
        "an undeclared definition family remains absent",
    );
    assert!(
        !known_population(DatasetAvailability::Absent, 1),
        "no authored row belongs to an absent family",
    );
}

#[test]
fn component_definition_parity_uses_each_exact_physical_header() -> TestResult {
    use serde_json::json;

    let flat = json!({"recordIndex":{"state":"present","value":7}});
    let nested = json!({"source":{"recordIndex":{"state":"present","value":11}}});
    for family in [Family::ConsumableTypes, Family::ConsumableSubtypes] {
        assert_eq!(
            family.owner().physical_index(&flat)?,
            7,
            "{}",
            family.path()
        );
        assert!(
            family.owner().physical_index(&nested).is_err(),
            "a nested header cannot replace the flat identity for {}",
            family.path(),
        );
    }
    for family in [
        Family::DamageResistanceMacros,
        Family::MiningLaserGlobals,
        Family::TurretHealthModifiers,
        Family::RadarSystemSharedParams,
    ] {
        assert_eq!(
            family.owner().physical_index(&nested)?,
            11,
            "{}",
            family.path()
        );
        assert!(
            family.owner().physical_index(&flat).is_err(),
            "a flat header cannot replace the nested identity for {}",
            family.path(),
        );
    }
    Ok(())
}
