// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::equipment::{
    self, EquipmentVisitSummary, ProjectileAmmoSnapshot, WeaponCombatSnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{CancelToken, DataForgeEntry, ProvenanceMode};
use p4kx_testkit::{DataForgeBuilder, TestRecord};
use serde_json::{Value, json};

use super::fixture::{self, Case};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

const WEAPON: u32 = 3;
const ALIAS: u32 = 4;
const UNREADABLE: u32 = 6;
const EMPTY: u32 = 7;

#[derive(Clone, Copy)]
enum Projection {
    Projectile,
    Combat,
}

fn database() -> DataForgeBuilder {
    fixture::build(Case::Unique)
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
        for mode in [ProvenanceMode::MarkersOnly, ProvenanceMode::Full] {
            let session = CatalogQuerySession::from_entry(
                &archive,
                &entry,
                CatalogLanguageSelection::Selected(&[]),
                None,
            )?
            .with_provenance_mode(mode);
            let parsed = session.parsed(None)?;
            for (selection, expected, unreadable) in cases {
                check_projectiles(&parsed, selection, expected, unreadable, encrypted)?;
                check_combat(&parsed, selection, expected, unreadable)?;
            }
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
) -> TestResult {
    let mut seen = Vec::new();
    let summary =
        parsed.visit_weapon_combat_bases(selection, None, |index, snapshot| -> TestResult {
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
fn projection_visitors_stop_on_failure_or_cancellation_and_allow_reuse() -> TestResult {
    let (_folder, archive) = common::open(&database(), DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    for projection in [Projection::Projectile, Projection::Combat] {
        check_stop(&parsed, projection)?;
    }
    Ok(())
}

fn check_stop(parsed: &ParsedCatalogQueries<'_>, projection: Projection) -> TestResult {
    let mut seen = Vec::new();
    let failed = visit(parsed, projection, None, |index| -> TestResult {
        seen.push(index);
        Err("the consumer stopped".into())
    });
    assert_eq!(
        seen,
        [WEAPON],
        "a visitor failure stops before the next owner"
    );
    assert_eq!(
        failed.err().map(|error| error.to_string()).as_deref(),
        Some("the consumer stopped"),
        "the visitor returns the consumer error"
    );

    let cancel = CancelToken::new();
    seen.clear();
    let cancelled = visit(
        parsed,
        projection,
        Some(&cancel),
        |index| -> Result<(), CatalogError> {
            seen.push(index);
            cancel.cancel();
            Ok(())
        },
    );
    assert_eq!(seen, [WEAPON], "cancellation stops before the next owner");
    assert!(
        matches!(cancelled, Err(CatalogError::Cancelled)),
        "the visitor returns cancellation"
    );

    seen.clear();
    let summary = visit(parsed, projection, None, |index| -> TestResult {
        seen.push(index);
        Ok(())
    })?;
    check_summary(&summary, &seen, &[WEAPON, ALIAS, EMPTY], &[UNREADABLE]);
    Ok(())
}

fn visit<E: From<CatalogError>>(
    parsed: &ParsedCatalogQueries<'_>,
    projection: Projection,
    cancel: Option<&CancelToken>,
    mut inspect: impl FnMut(u32) -> Result<(), E>,
) -> Result<EquipmentVisitSummary, E> {
    match projection {
        Projection::Projectile => {
            parsed.visit_projectile_ammo(CatalogRecordSelection::All, cancel, |index, _| {
                inspect(index)
            })
        }
        Projection::Combat => {
            parsed.visit_weapon_combat_bases(CatalogRecordSelection::All, cancel, |index, _| {
                inspect(index)
            })
        }
    }
}

#[test]
fn archive_and_decoded_entry_projection_visitors_keep_the_selected_physical_owner() -> TestResult {
    let (_folder, archive) = common::open(&database(), DcbOrigin::Plain)?;
    let entry = DataForgeEntry::read(&archive)?;
    let selection = CatalogRecordSelection::RecordIndex(ALIAS);
    let mut seen = Vec::new();
    let projectile =
        equipment::visit_projectile_ammo(&archive, selection, None, |index, _| -> TestResult {
            seen.push(index);
            Ok(())
        })?;
    check_summary(&projectile, &seen, &[ALIAS], &[]);
    seen.clear();
    let projectile_from = equipment::visit_projectile_ammo_from(
        &archive,
        &entry,
        selection,
        None,
        |index, _| -> TestResult {
            seen.push(index);
            Ok(())
        },
    )?;
    check_summary(&projectile_from, &seen, &[ALIAS], &[]);
    seen.clear();
    let combat = equipment::visit_weapon_combat_bases(
        &archive,
        selection,
        None,
        |index, _| -> TestResult {
            seen.push(index);
            Ok(())
        },
    )?;
    check_summary(&combat, &seen, &[ALIAS], &[]);
    seen.clear();
    let combat_from = equipment::visit_weapon_combat_bases_from(
        &archive,
        &entry,
        selection,
        None,
        |index, _| -> TestResult {
            seen.push(index);
            Ok(())
        },
    )?;
    check_summary(&combat_from, &seen, &[ALIAS], &[]);
    Ok(())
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
