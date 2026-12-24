// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::mem;

use p4kx_extraction::{Archive, EvidenceMode, EvidenceStatus, Filter};
use p4kx_testkit::{ArchiveBuilder, TestEntry};

use crate::build::original_input::test_support::TestResult;
use crate::catalog_queries::equipment::{ProjectileAmmoChoice as Choice, markers};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, ParsedCatalogQueries, ValuesOnly,
};
use crate::catalog_read::original::OriginalValueFact;

#[path = "../tests/it/catalog_weapon_linked_ammo_fixture.rs"]
mod fixture;

use fixture::Case;

const WEAPON: u32 = 2;
const MAGAZINE: u32 = 3;

fn with_weapon(
    case: Case,
    check: impl FnOnce(&ParsedCatalogQueries<'_>) -> TestResult,
) -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("weapon.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            "Data/Game2.dcb",
            fixture::build(case).build(),
        ))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    check(&session.parsed(None)?)
}

#[test]
fn linked_weapon_values_skip_optional_observations_on_the_owner_and_dependencies() -> TestResult {
    with_weapon(Case::Unique, |parsed| {
        let filter = Filter::parse(fixture::FILTER)?;
        let values = parsed.values_only();
        let before = OriginalValueFact::observation_count();
        values.with_weapon_magazine_resolutions(WEAPON, None, |view| {
            assert!(
                matches!(view.evidence, EvidenceStatus::Unassessed),
                "no checked coverage"
            );
            assert_eq!(view.rows.len(), 1, "one primary route");
        })?;
        values.with_weapon_magazine_dependencies(WEAPON, Some(&filter), None, |view| {
            let [owner] = view.rows.as_slice() else {
                panic!("one physical weapon with a primary magazine");
            };
            assert_eq!(owner.dependencies.len(), 1, "out-of-filter magazine");
            assert_eq!(
                owner.dependencies[0]
                    .container
                    .owner()
                    .record_index()
                    .value(),
                Some(&MAGAZINE),
                "physical magazine index"
            );
            assert!(
                owner.primary_ammo_definition.is_some(),
                "reached definition"
            );
            assert!(
                owner.dependency_coverage.unreadable_bodies.is_empty(),
                "readable dependencies"
            );
        })?;
        check_linked_projectiles(&values)?;
        assert_eq!(
            OriginalValueFact::observation_count(),
            before,
            "no optional field observations"
        );
        check_dependency_fields(parsed, &filter)?;
        parsed.with_weapon_combat_bases(WEAPON, None, |view| {
            assert_eq!(view.rows()[0].combat_bases.len(), 2, "checked fire slots");
        })?;
        assert!(
            OriginalValueFact::observation_count() > before,
            "checked observations"
        );
        Ok(())
    })
}

fn check_linked_projectiles(values: &ValuesOnly<'_, '_>) -> TestResult {
    values.with_projectile_ammo(WEAPON, None, |view| {
        assert_eq!(view.rows.len(), 1, "one weapon");
        assert_eq!(view.rows[0].selections.len(), 2, "two roles");
        assert_eq!(
            view.rows[0].ammo_definitions.len(),
            2,
            "two physical definitions"
        );
    })?;
    values.with_weapon_combat_bases(WEAPON, None, |view| {
        assert_eq!(view.rows.len(), 1, "one combat owner");
        assert_eq!(view.rows[0].combat_bases.len(), 2, "both fire slots");
        assert_eq!(
            view.rows[0].projectile_ammo.ammo_definitions.len(),
            2,
            "both definitions"
        );
    })?;
    Ok(())
}

fn check_dependency_fields(parsed: &ParsedCatalogQueries<'_>, filter: &Filter) -> TestResult {
    let values = parsed.values_only();
    parsed.with_weapon_magazine_dependencies(WEAPON, Some(filter), None, |checked| {
        values.with_weapon_magazine_dependencies(WEAPON, Some(filter), None, |view| {
            let expected = &checked.rows()[0];
            let actual = &view.rows[0];
            markers::check(
                &[(
                    &expected.resolution,
                    &expected.dependencies[0].binding,
                    &expected.dependencies[0].container,
                    &expected.primary_ammo_definition,
                )],
                &[(
                    &actual.resolution,
                    &actual.dependencies[0].binding,
                    &actual.dependencies[0].container,
                    &actual.primary_ammo_definition,
                )],
            )
        })
    })??
}

#[test]
fn rejected_projectile_routes_remain_distinct_without_source_surveys() -> TestResult {
    for (case, expected) in [
        (Case::NoContainer, Choice::LinkedMagazineWithoutContainer),
        (
            Case::MultipleContainers,
            Choice::AmbiguousLinkedMagazineContainer,
        ),
        (
            Case::TrailingUnreadable,
            Choice::IncompleteLinkedMagazineComponents,
        ),
        (Case::DuplicateGuid, Choice::AmbiguousMagazineReference),
        (Case::Dangling, Choice::DanglingMagazine),
        (Case::WrongType, Choice::UnsupportedMagazineTarget),
        (Case::OwnSubtype, Choice::AmbiguousComponents),
        (Case::OwnWithLink, Choice::OtherMagazineRoute),
        (Case::Conditional, Choice::OtherMagazineRoute),
        (Case::SelfLink, Choice::SelfLinkedMagazine),
    ] {
        with_weapon(case, |parsed| {
            let before = OriginalValueFact::observation_count();
            parsed
                .values_only()
                .with_projectile_ammo(WEAPON, None, |view| -> TestResult {
                    let [owner] = view.rows.as_slice() else {
                        return Err("one weapon owner".into());
                    };
                    assert!(
                        owner.ammo_definitions.is_empty(),
                        "no selected definition for {case:?}"
                    );
                    assert_eq!(owner.selections.len(), 2, "both action slots for {case:?}");
                    for route in &owner.selections {
                        let cell = route.selection();
                        assert_eq!(
                            cell.origin().evidence_mode(),
                            EvidenceMode::ValuesOnly,
                            "route evidence for {case:?}"
                        );
                        assert_eq!(
                            mem::discriminant(cell.value().ok_or("launcher outcome")?),
                            mem::discriminant(&expected),
                            "{case:?}"
                        );
                    }
                    Ok(())
                })??;
            if case == Case::TrailingUnreadable {
                assert!(
                    OriginalValueFact::observation_count() > before,
                    "failed slot attempt"
                );
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn magazine_dependencies_do_not_require_a_launcher_or_secondary_ammo() -> TestResult {
    for case in [Case::NoActions, Case::MissingSecondary] {
        with_weapon(case, |parsed| {
            let values = parsed.values_only();
            values.with_weapon_magazine_dependencies(WEAPON, None, None, |view| {
                assert!(
                    view.rows[0].primary_ammo_definition.is_some(),
                    "primary definition for {case:?}"
                );
            })?;
            values.with_projectile_ammo(WEAPON, None, |view| {
                if case == Case::NoActions {
                    assert!(view.rows.is_empty(), "no projectile action");
                } else {
                    let owner = &view.rows[0];
                    assert_eq!(owner.ammo_definitions.len(), 1, "only primary ammunition");
                    assert!(
                        matches!(
                            owner.selections[1].selection().value(),
                            Some(Choice::MissingAmmo)
                        ),
                        "missing secondary ammunition"
                    );
                }
            })?;
            Ok(())
        })?;
    }
    Ok(())
}
