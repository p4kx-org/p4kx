// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::equipment::{EquipmentValueSummary, ProjectileAmmoOwner};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
    ValueSelection,
};
use p4kx_extraction::{CancelToken, EvidenceStatus};

use super::{ALIAS, Case, EMPTY, UNREADABLE, WEAPON};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::sdk_marker_values as markers;

const ALL: CatalogRecordSelection = CatalogRecordSelection::All;

fn check_visit(summary: &EquipmentValueSummary, owners: &[u32]) {
    assert_eq!(
        owners,
        &[WEAPON, ALIAS, EMPTY],
        "physical aliases and empty owner"
    );
    assert_eq!(summary.owner_count, owners.len(), "all readable owners");
    assert_eq!(
        summary.selection.unreadable_bodies,
        [UNREADABLE],
        "scoped body failure"
    );
    assert!(
        matches!(summary.evidence, EvidenceStatus::Unassessed),
        "physical selection only"
    );
}

#[test]
fn weapon_values_visit_the_same_physical_aliases_and_fields_as_checked_points() -> TestResult {
    for case in [Case::Unique, Case::Countermeasure, Case::BeamOnly] {
        let (_folder, archive) = common::open(&super::database_for(case), DcbOrigin::Encrypted)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        check_weapon_visits(&parsed, case)?;
    }
    Ok(())
}

fn check_ammo(
    checked: &ProjectileAmmoOwner<'_>,
    selected: &ProjectileAmmoOwner<'_, ValueSelection>,
    case: Case,
) -> TestResult {
    if case == Case::Countermeasure {
        assert_eq!(
            selected.selections.len(),
            3,
            "two actions share the primary role"
        );
        assert_eq!(
            selected.countermeasure_emitters.len(),
            2,
            "one emitter per role"
        );
    } else if case == Case::BeamOnly {
        assert!(
            selected.selections.is_empty(),
            "a beam has no projectile route"
        );
        assert!(
            selected.ammo_definitions.is_empty(),
            "a beam reaches no ammunition"
        );
    }
    markers::check(&checked.selections, &selected.selections)?;
    markers::check(&checked.ammo_definitions, &selected.ammo_definitions)?;
    markers::check(
        &checked.countermeasure_emitters,
        &selected.countermeasure_emitters,
    )
}

fn check_weapon_visits(parsed: &ParsedCatalogQueries<'_>, case: Case) -> TestResult {
    let values = parsed.values_only();
    let mut owners = Vec::new();
    let magazines =
        values.visit_weapon_magazine_resolutions(ALL, None, |index, view| -> TestResult {
            owners.push(index);
            parsed.with_weapon_magazine_resolutions(index, None, |checked| {
                markers::check(checked.rows(), &view.rows)
            })?
        })?;
    check_visit(&magazines, &owners);
    owners.clear();
    let ammo = values.visit_projectile_ammo(ALL, None, |index, view| -> TestResult {
        owners.push(index);
        parsed.with_projectile_ammo(index, None, |checked| -> TestResult {
            assert_eq!(
                checked.rows().len(),
                view.rows.len(),
                "projectile owner {index}"
            );
            for (row, selected) in checked.rows().iter().zip(&view.rows) {
                check_ammo(row, selected, case)?;
            }
            Ok(())
        })?
    })?;
    check_visit(&ammo, &owners);
    owners.clear();
    let combat = values.visit_weapon_combat_bases(ALL, None, |index, view| -> TestResult {
        owners.push(index);
        parsed.with_weapon_combat_bases(index, None, |checked| -> TestResult {
            assert_eq!(
                checked.rows().len(),
                view.rows.len(),
                "combat owner {index}"
            );
            for (row, selected) in checked.rows().iter().zip(&view.rows) {
                if case == Case::BeamOnly {
                    assert_eq!(selected.combat_bases.len(), 1, "one beam action");
                }
                markers::check(&row.combat_bases, &selected.combat_bases)?;
                check_ammo(&row.projectile_ammo, &selected.projectile_ammo, case)?;
            }
            Ok(())
        })?
    })?;
    check_visit(&combat, &owners);
    let projectile_rows = if case == Case::BeamOnly { 0 } else { 2 };
    assert_eq!(
        (ammo.row_count, combat.row_count),
        (projectile_rows, 2),
        "only weapons with the requested actions supply rows for {case:?}"
    );
    Ok(())
}

#[test]
fn weapon_values_stop_on_cancellation_and_callback_errors() -> TestResult {
    let (_folder, archive) = common::open(&super::database(), DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let token = CancelToken::new();
    let result = values.visit_weapon_combat_bases(ALL, Some(&token), |index, _| {
        assert_eq!(index, WEAPON, "first physical owner");
        token.cancel();
        Ok::<_, CatalogError>(())
    });
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "callback cancellation"
    );
    let result = values.visit_projectile_ammo(ALL, None, |index, _| {
        assert_eq!(index, WEAPON, "visitor failure stops before alias");
        Err(CatalogError::Cancelled)
    });
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "visitor error"
    );
    Ok(())
}
