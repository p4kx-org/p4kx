// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::water::ThrusterWater;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ResourceFloat32,
};
use p4kx_extraction::{Archive, EvidenceMode, SourceValueState};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};

use super::{Route, TestResult};

const PATH: &str = "libs/foundry/records/entities/water";
const ENTITY: &str = "EntityClassDefinition";
const WAKE: &str = "WakeMFXEntityParams";
const THRUSTER: &str = "ThrusterMFXEntityParams";
const STATIC: &str = "StaticEntityClassData";

fn fixture() -> TestResult<(tempfile::TempDir, Archive)> {
    with_cutoff(TestType::Single, TestValue::Single(77.0))
}

fn with_cutoff(
    cutoff_type: TestType,
    cutoff: TestValue,
) -> TestResult<(tempfile::TempDir, Archive)> {
    let builder = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("Root"))
        .structure(
            TestStruct::new("Range")
                .field("minimum", TestType::Single)
                .field("maximum", TestType::Single),
        )
        .structure(
            TestStruct::new(WAKE)
                .parent("Root")
                .field("foamNoiseStrength", TestType::Single)
                .field("speedRange", TestType::Class("Range".to_owned())),
        )
        .structure(
            TestStruct::new(THRUSTER)
                .parent("Root")
                .field("cutoffSpeed", cutoff_type),
        )
        .structure(
            TestStruct::new(ENTITY)
                .array(STATIC, TestType::StrongPointer("Root".to_owned()))
                .array("Components", TestType::StrongPointer("Root".to_owned())),
        )
        .record(
            TestRecord::new(
                1,
                ENTITY,
                "EntityClassDefinition.Water",
                format!("{PATH}.xml"),
            )
            .value(
                STATIC,
                TestValue::Array(vec![
                    TestValue::Null,
                    wake(-0.0),
                    TestValue::Struct(TestInstance::new(THRUSTER).value("cutoffSpeed", cutoff)),
                    wake(3.0),
                ]),
            )
            .value("Components", TestValue::Array(vec![wake(42.0)])),
        );
    with_definitions(builder)
}

fn with_definitions(mut builder: DataForgeBuilder) -> TestResult<(tempfile::TempDir, Archive)> {
    for (id, name) in [
        (2, "SActorForceReactionsDef"),
        (3, "ActorMovementModifiers"),
        (4, "ActorStatusComponent"),
        (5, "BuildingBlocks_Canvas"),
        (6, "BuildingBlocks_Style"),
        (7, "BuildingBlocks_ExternalColorReference"),
    ] {
        builder = builder
            .structure(TestStruct::new(name))
            .record(TestRecord::new(
                id,
                name,
                format!("{name}.Owner"),
                format!("libs/foundry/records/fixture/{id}.xml"),
            ));
    }
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", builder.build()))
        .write_to(&path)?;
    let archive = Archive::open(&path)?;
    Ok((dir, archive))
}

fn wake(noise: f32) -> TestValue {
    TestValue::Struct(
        TestInstance::new(WAKE)
            .value("foamNoiseStrength", TestValue::Single(noise))
            .value(
                "speedRange",
                TestValue::Struct(
                    TestInstance::new("Range")
                        .value("minimum", TestValue::Single(25.0))
                        .value("maximum", TestValue::Single(4.0)),
                ),
            ),
    )
}

pub(super) fn read() -> TestResult<[Route; 8]> {
    let (_dir, archive) = fixture()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let all = CatalogRecordSelection::All;
    Ok([
        session.with_water_wakes(all, None, |snapshot| {
            Route::queried_rows("/configurations/waterWakes", snapshot.rows(), None)
        })??,
        session.with_thruster_water_effects(all, None, |snapshot| {
            Route::queried_rows(
                "/configurations/thrusterWaterEffects",
                snapshot.rows(),
                None,
            )
        })??,
        session.with_actor_force_reactions(all, None, |snapshot| {
            Route::queried_rows("/configurations/actorForceReactions", snapshot.rows(), None)
        })??,
        session.with_actor_movement_modifiers(all, None, |snapshot| {
            Route::queried_rows(
                "/configurations/actorMovementModifiers",
                snapshot.rows(),
                None,
            )
        })??,
        session.with_actor_status_effects(all, None, |snapshot| {
            Route::queried_rows("/configurations/actorStatusEffects", snapshot.rows(), None)
        })??,
        session.with_ui_styles(all, None, |snapshot| {
            Route::queried_rows("/configurations/uiStyles", snapshot.rows(), None)
        })??,
        session.with_ui_external_colors(all, None, |snapshot| {
            Route::queried_rows("/configurations/uiExternalColors", snapshot.rows(), None)
        })??,
        session.with_canvas_styles(all, None, |snapshot| {
            Route::queried_rows("/configurations/canvasStyles", snapshot.rows(), None)
        })??,
    ])
}

#[test]
fn water_queries_keep_physical_slots_and_authored_values() -> TestResult<()> {
    let (_dir, archive) = fixture()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let owner = CatalogRecordSelection::RecordIndex(0);
    session.with_water_wakes(owner, None, |snapshot| -> TestResult<()> {
        let rows = snapshot.rows();
        assert_eq!(rows.len(), 2);
        for (row, slot, noise) in [(&rows[0], 1, -0.0_f32), (&rows[1], 3, 3.0_f32)] {
            assert_eq!(row.source.owner.component_ordinal().value(), Some(&slot));
            assert_eq!(row.source.owner.record_index().value(), Some(&0));
            assert_eq!(row.source.owner_record_path.value(), Some(&PATH));
            assert_eq!(
                row.foam_noise_strength
                    .value()
                    .and_then(ResourceFloat32::finite)
                    .map(f32::to_bits),
                Some(noise.to_bits())
            );
            assert_eq!(row.water_sim_size.state(), SourceValueState::Absent);
            let range = row.speed_range.value().ok_or("speed range")?;
            assert_eq!(
                range.minimum().value().and_then(ResourceFloat32::finite),
                Some(25.0)
            );
            assert_eq!(
                range.maximum().value().and_then(ResourceFloat32::finite),
                Some(4.0)
            );
        }
        Ok(())
    })??;
    session.with_thruster_water_effects(owner, None, |snapshot| {
        assert_eq!(snapshot.rows().len(), 1);
        let row = &snapshot.rows()[0];
        assert_eq!(row.source.owner.component_ordinal().value(), Some(&2));
        assert_eq!(
            row.cutoff_speed.value().and_then(ResourceFloat32::finite),
            Some(77.0)
        );
    })?;
    Ok(())
}

#[test]
fn incorrect_cutoff_type_does_not_replace_the_value_with_a_default() -> TestResult<()> {
    let (_dir, archive) = with_cutoff(TestType::UInt32, TestValue::UInt32(65))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let selection = CatalogRecordSelection::All;
    parsed
        .values_only()
        .with_thruster_water_effects(selection, None, |values| {
            check_invalid_cutoff(&values.rows, EvidenceMode::ValuesOnly)
        })??;
    session.with_thruster_water_effects(selection, None, |snapshot| {
        check_invalid_cutoff(snapshot.rows(), EvidenceMode::Checked)
    })??;
    Ok(())
}

fn check_invalid_cutoff(rows: &[ThrusterWater<'_>], mode: EvidenceMode) -> TestResult<()> {
    let [row] = rows else {
        return Err("one physical thruster water effect".into());
    };
    assert_eq!(
        row.cutoff_speed.state(),
        SourceValueState::Invalid,
        "bad cutoff"
    );
    assert!(row.cutoff_speed.value().is_none(), "no invented default");
    assert_eq!(
        row.cutoff_speed.origin().evidence_mode(),
        mode,
        "request-local evidence"
    );
    assert_eq!(
        row.source.owner.component_ordinal().value(),
        Some(&2),
        "static array position"
    );
    Ok(())
}
