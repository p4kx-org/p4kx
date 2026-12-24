// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogPublicationMode;
use p4kx_export::catalog_queries::equipment::{
    self, EquipmentVisitSummary, ProjectileAmmoSnapshot, WeaponCombatSnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::DataForgeEntry;
use p4kx_testkit::{DataForgeBuilder, TestRecord};
use serde_json::{Value, json};

use super::fixture::{self, Case};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as proof;
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

#[path = "catalog_weapon_projection_visit_lifecycle.rs"]
mod lifecycle;
#[path = "catalog_weapon_projection_visit_values.rs"]
mod values;

const WEAPON: u32 = 3;
const ALIAS: u32 = 4;
const UNREADABLE: u32 = 6;
const EMPTY: u32 = 7;

fn database() -> DataForgeBuilder {
    database_for(Case::Unique)
}

fn database_for(case: Case) -> DataForgeBuilder {
    fixture::build(case)
        .record(
            TestRecord::new(
                fixture::WEAPON,
                "EntityClassDefinition",
                "EntityClassDefinition.ProjectionAlias",
                "libs/foundry/records/entities/scitem/fixture/projection_alias.xml",
            )
            .with_instance_index(0),
        )
        .record(
            TestRecord::new(
                fixture::WEAPON,
                "EntityClassDefinition",
                "EntityClassDefinition.ExcludedActor",
                "libs/foundry/records/actor/actors/projection_actor.xml",
            )
            .with_instance_index(0),
        )
        .record(
            TestRecord::new(
                0xfa11,
                "EntityClassDefinition",
                "EntityClassDefinition.UnreadableProjection",
                "libs/foundry/records/entities/scitem/fixture/unreadable_projection.xml",
            )
            .with_instance_index(u16::MAX),
        )
        .record(TestRecord::new(
            0xe000,
            "EntityClassDefinition",
            "EntityClassDefinition.EmptyProjection",
            "libs/foundry/records/entities/scitem/fixture/empty_projection.xml",
        ))
}

#[test]
fn projection_visitors_match_point_reads_with_aliases_and_scoped_evidence() -> TestResult {
    let guid = CatalogRecordSelection::Guid(common::guid(fixture::WEAPON).parse()?);
    let absent = CatalogRecordSelection::Guid(common::guid(0xabba).parse()?);
    let cases: [(CatalogRecordSelection, &[u32], &[u32]); 4] = [
        (
            CatalogRecordSelection::All,
            &[WEAPON, ALIAS, EMPTY],
            &[UNREADABLE],
        ),
        (guid, &[WEAPON, ALIAS], &[]),
        (CatalogRecordSelection::RecordIndex(ALIAS), &[ALIAS], &[]),
        (absent, &[], &[]),
    ];
    for origin in [DcbOrigin::Plain, DcbOrigin::Encrypted] {
        let encrypted = matches!(origin, DcbOrigin::Encrypted);
        let (_folder, archive) = common::open(&database(), origin)?;
        let entry = DataForgeEntry::read(&archive)?;
        let session = CatalogQuerySession::from_entry(
            &archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?;
        let parsed = session.parsed(None)?;
        for (selection, expected, unreadable) in cases {
            check_projectiles(&parsed, selection, expected, unreadable, encrypted)?;
            check_combat(&parsed, selection, expected, unreadable, encrypted)?;
        }
    }
    Ok(())
}

fn check_projectiles(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    expected: &[u32],
    unreadable: &[u32],
    encrypted: bool,
) -> TestResult {
    let mut seen = Vec::new();
    let summary =
        parsed.visit_projectile_ammo(selection, None, |index, snapshot| -> TestResult {
            assert_marker_inventory(snapshot.source_inventory());
            parsed.with_projectile_ammo(index, None, |point| {
                assert_eq!(
                    projectile_payload(snapshot),
                    projectile_payload(&point),
                    "visited projectile payload for Record {index} matches the keyed lookup"
                );
                assert_eq!(
                    snapshot.coverage(),
                    point.coverage(),
                    "visited coverage for Record {index} matches the keyed lookup"
                );
                for (owner, point) in snapshot.rows().iter().zip(point.rows()) {
                    assert_eq!(
                        owner.dependency_coverage, point.dependency_coverage,
                        "visited projectile dependency scope matches the keyed lookup"
                    );
                }
            })?;
            for owner in snapshot.rows() {
                for row in &owner.selections {
                    assert_eq!(
                        row.owner().record_index().value(),
                        Some(&index),
                        "each projected row retains its physical Record owner"
                    );
                    assert_eq!(
                        row.selection().origin().contains_encrypted_source(),
                        Some(encrypted),
                        "each physical route retains its original encryption marker"
                    );
                }
            }
            seen.push(index);
            Ok(())
        })?;
    check_summary(&summary, &seen, expected, unreadable);
    Ok(())
}

fn check_combat(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    expected: &[u32],
    unreadable: &[u32],
    encrypted: bool,
) -> TestResult {
    let mut seen = Vec::new();
    let summary =
        parsed.visit_weapon_combat_bases(selection, None, |index, snapshot| -> TestResult {
            assert_marker_inventory(snapshot.source_inventory());
            parsed.with_weapon_combat_bases(index, None, |point| {
                assert_eq!(
                    combat_payload(snapshot),
                    combat_payload(&point),
                    "visited combat payload for Record {index} matches the keyed lookup"
                );
                assert_eq!(
                    snapshot.coverage(),
                    point.coverage(),
                    "visited coverage for Record {index} matches the keyed lookup"
                );
                for (owner, point) in snapshot.rows().iter().zip(point.rows()) {
                    assert_eq!(
                        owner.projectile_ammo.dependency_coverage,
                        point.projectile_ammo.dependency_coverage,
                        "visited combat dependency scope matches the keyed lookup"
                    );
                }
            })?;
            for owner in snapshot.rows() {
                for row in &owner.combat_bases {
                    assert_eq!(
                        row.model().origin().contains_encrypted_source(),
                        Some(encrypted),
                        "the projected combat model carries its original marker"
                    );
                    assert_eq!(
                        row.owner().record_index().value(),
                        Some(&index),
                        "each projected row retains its physical Record owner"
                    );
                }
            }
            seen.push(index);
            Ok(())
        })?;
    check_summary(&summary, &seen, expected, unreadable);
    Ok(())
}

#[test]
fn weapon_visitors_match_both_catalog_projections_for_the_same_physical_owner() -> TestResult {
    let source = fixture::build(Case::Unique);
    for origin in [DcbOrigin::Plain, DcbOrigin::Encrypted] {
        let (_folder, archive) = common::open(&source, origin)?;
        let entry = DataForgeEntry::read(&archive)?;
        let mut options = common::options();
        options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
        let catalogs = FixtureCatalogs::build(&archive, &entry, options)?;
        let session = CatalogQuerySession::from_entry(
            &archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?;
        let parsed = session.parsed(None)?;
        let selected = CatalogRecordSelection::RecordIndex(WEAPON);
        let mut selections = Vec::new();
        let _ = parsed.visit_projectile_ammo(selected, None, |record, snapshot| -> TestResult {
            assert_eq!(record, WEAPON, "the admitted projectile owner");
            assert_marker_inventory(snapshot.source_inventory());
            for row in snapshot.rows().iter().flat_map(|owner| &owner.selections) {
                selections.push(serde_json::to_value(row)?);
            }
            Ok(())
        })?;
        let mut combat = Vec::new();
        let _ =
            parsed.visit_weapon_combat_bases(selected, None, |record, snapshot| -> TestResult {
                assert_eq!(record, WEAPON, "the admitted combat owner");
                assert_marker_inventory(snapshot.source_inventory());
                for row in snapshot.rows().iter().flat_map(|owner| &owner.combat_bases) {
                    combat.push(serde_json::to_value(row)?);
                }
                Ok(())
            })?;
        for (path, rows) in [(super::ROWS, selections), (super::COMBAT_ROWS, combat)] {
            assert_eq!(rows.len(), 2, "both authored action modes for {path}");
            assert_eq!(
                rows.as_slice(),
                proof::rows(&catalogs.markers, path)?,
                "all SDK values and markers match those of the catalog for {path}"
            );
            for ordinal in 0..rows.len() {
                catalogs.assert_row_sources(&format!("{path}/{ordinal}"))?;
            }
        }
    }
    Ok(())
}

fn check_summary(
    summary: &EquipmentVisitSummary,
    seen: &[u32],
    expected: &[u32],
    unreadable: &[u32],
) {
    assert_eq!(
        seen, expected,
        "admitted physical owners remain in Record order"
    );
    assert_eq!(
        summary.owner_count(),
        expected.len(),
        "the summary counts every admitted physical owner"
    );
    assert_eq!(
        summary.row_count(),
        expected.iter().filter(|&&index| index != EMPTY).count(),
        "the summary counts projected owner rows, including empty callbacks separately"
    );
    assert_eq!(
        summary.coverage().unreadable_bodies,
        unreadable,
        "the summary retains unreadable bodies in scope"
    );
}

fn projectile_payload(snapshot: &ProjectileAmmoSnapshot<'_>) -> Value {
    json!({
        "selections": snapshot.rows().iter().flat_map(|owner| &owner.selections).collect::<Vec<_>>(),
        "ammunition": snapshot.rows().iter().flat_map(|owner| &owner.ammo_definitions).collect::<Vec<_>>(),
        "emitters": snapshot.rows().iter().flat_map(|owner| &owner.countermeasure_emitters).collect::<Vec<_>>(),
        "inventory": snapshot.source_inventory(),
    })
}

fn combat_payload(snapshot: &WeaponCombatSnapshot<'_>) -> Value {
    json!({
        "combat": snapshot.rows().iter().flat_map(|owner| &owner.combat_bases).collect::<Vec<_>>(),
        "selections": snapshot.rows().iter().flat_map(|owner| &owner.projectile_ammo.selections).collect::<Vec<_>>(),
        "ammunition": snapshot.rows().iter().flat_map(|owner| &owner.projectile_ammo.ammo_definitions).collect::<Vec<_>>(),
        "inventory": snapshot.source_inventory(),
    })
}

#[test]
fn a_beam_only_owner_is_visited_for_combat_without_fabricated_projectile_routes() -> TestResult {
    let (_folder, archive) = common::open(&fixture::build(Case::BeamOnly), DcbOrigin::Plain)?;
    let selection = CatalogRecordSelection::RecordIndex(WEAPON);
    let projectile = equipment::visit_projectile_ammo(
        &archive,
        selection,
        None,
        |index, snapshot| -> TestResult {
            assert_eq!(
                index, WEAPON,
                "the callback retains the beam weapon Record index"
            );
            assert!(
                snapshot.rows().is_empty(),
                "a beam has no projectile dependency"
            );
            Ok(())
        },
    )?;
    assert_eq!(
        (projectile.owner_count(), projectile.row_count()),
        (1, 0),
        "the beam-only weapon contributes an empty projectile callback"
    );
    let combat = equipment::visit_weapon_combat_bases(
        &archive,
        selection,
        None,
        |index, snapshot| -> TestResult {
            assert_eq!(
                index, WEAPON,
                "the callback retains the beam weapon Record index"
            );
            let [owner] = snapshot.rows() else {
                return Err("the beam-only physical owner has one combat snapshot".into());
            };
            assert_eq!(
                owner.combat_bases.len(),
                1,
                "the beam-only weapon contributes one combat row"
            );
            assert!(
                matches!(
                    owner.combat_bases[0].model().value(),
                    Some(equipment::CombatModel::Beam)
                ),
                "the beam-only weapon keeps its combat model"
            );
            Ok(())
        },
    )?;
    assert_eq!(
        (combat.owner_count(), combat.row_count()),
        (1, 1),
        "the beam-only weapon contributes a populated combat callback"
    );
    Ok(())
}
