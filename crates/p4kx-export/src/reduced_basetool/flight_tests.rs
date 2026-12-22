// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use serde_json::{self as json, Value};

use super::{Controller, Engine, IFCS, ReducedError, component};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

#[path = "../../tests/catalog_schema/sdk_flight_configuration_fixture.rs"]
mod fixture;

#[test]
fn an_unreadable_controller_owner_prevents_complete_output() -> TestResult {
    let (directory, archive) = fixture::archive(true)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let selection = CatalogRecordSelection::RecordIndex(fixture::UNREADABLE_BODY);
    parsed.with_ifcs(selection, None, |snapshot| {
        let table =
            component::stage_selected(IFCS, &snapshot, directory.path(), None, Controller::read);
        assert!(matches!(table, Err(ReducedError::IncompleteScope(IFCS))));
    })?;
    Ok(())
}

#[test]
fn flight_components_keep_distinct_capacity_fields_and_owner_slots() -> TestResult {
    let (_directory, archive) = fixture::archive(false)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    parsed.with_ifcs(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            let row = snapshot.rows().first().ok_or("IFCS")?;
            let controller = json::to_value(Controller::read(row)?)?;
            assert_eq!(
                controller.pointer("/componentOrdinal/value"),
                Some(&Value::from(2))
            );
            for (key, expected) in [("afterburner", 10.0), ("afterburnerNew", 20.0)] {
                let path = format!("/{key}/value/capacitorMax/value/finite");
                assert_eq!(controller.pointer(&path), Some(&Value::from(expected)));
            }
            Ok(())
        },
    )??;
    parsed.with_thrusters(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            let row = snapshot.rows().first().ok_or("thruster")?;
            let engine = json::to_value(Engine::read(row)?)?;
            assert_eq!(
                engine.pointer("/ownerRecordIndex/value"),
                Some(&Value::from(0))
            );
            assert_eq!(
                engine.pointer("/thrusterType/value"),
                Some(&Value::from("Main"))
            );
            assert_eq!(
                engine.pointer("/thrustCapacity/value/finite"),
                Some(&Value::from(0.0))
            );
            assert_eq!(
                engine.pointer("/thrustCapacityNew/value/finite"),
                Some(&Value::from(7.5))
            );
            Ok(())
        },
    )??;
    Ok(())
}
