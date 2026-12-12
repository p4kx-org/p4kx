// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_export::{CatalogOptions, CatalogPublicationMode, build_catalog};
use p4kx_extraction::Archive;
use p4kx_testkit::{
    DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue, test_key,
    write_build_manifest,
};
use serde_json::Value;

use super::{Evidence, FAMILIES, TestResult, jump_tables, read_family};
use crate::authored_component_witness::compare_marker_row;
use crate::commodity_v3_fixture::{self as source, DcbOrigin};
use crate::real_archive_catalog_table_parity::{Origins, collect_references};

#[path = "../catalog_schema/sdk_jump_configuration_fixture.rs"]
mod fixture;

const DEVICE: &str = "SCItemJumpDriveParams";
const TUNING: &str = "JumpDriveFlightParams";
const TUNING_GUID: u128 = 42;

fn with_drive() -> DataForgeBuilder {
    let device = TestInstance::new(DEVICE)
        .value("alignmentRate", TestValue::Single(0.25))
        .value("flightTuning", TestValue::Reference(TUNING_GUID));
    fixture::database()
        .structure(TestStruct::new(TUNING).field("respoolTime", TestType::Single))
        .structure(
            TestStruct::new(DEVICE)
                .parent("FixtureComponent")
                .field("alignmentRate", TestType::Single)
                .field("flightTuning", TestType::ReferenceTo(TUNING.to_owned())),
        )
        .record(
            TestRecord::new(
                9,
                "EntityClassDefinition",
                "EntityClassDefinition.JumpDrive",
                "libs/foundry/records/entities/scitem/ships/fixture_jump.xml",
            )
            .value(
                "Components",
                TestValue::Array(vec![TestValue::Struct(device)]),
            ),
        )
        .record(
            TestRecord::new(
                TUNING_GUID,
                TUNING,
                "JumpDriveFlightParams.witness",
                "fixture/jump/flight.xml",
            )
            .value("respoolTime", TestValue::Single(-0.0)),
        )
}

#[test]
fn jump_markers_cover_five_families_and_shared_guid_records() -> TestResult {
    let (storage, _) = source::open(&with_drive(), DcbOrigin::Encrypted)?;
    write_build_manifest(
        storage.path(),
        "fixture",
        "1.2.3",
        "456",
        "jump-marker-witness",
    )?;
    let archive = Archive::open_with_key(storage.path().join("fixture.p4k"), Some(test_key()))?;
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..source::options()
    };
    let written = build_catalog(&archive, options.with_full_provenance())?;
    let full: Value = serde_json::from_slice(written.json())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let mut origins = Origins::default();
    for ((family, table), count) in FAMILIES
        .into_iter()
        .zip(jump_tables(&archive)?)
        .zip([1, 2, 1, 1, 1])
    {
        assert!(
            read_family(&archive, &parsed, family, Evidence::Cold)?.is_none(),
            "a cold single-family query retains no comparison table"
        );
        let path = family.path();
        let originals = full
            .pointer(&format!("{path}/rows"))
            .and_then(Value::as_array)
            .ok_or("expected Full Jump configuration rows")?;
        assert_eq!(
            originals.len(),
            count,
            "independent original count for {path}"
        );
        assert_eq!(
            table.rows().len(),
            count,
            "complete public scope for {path}"
        );
        origins.extend_export_document(&full, originals)?;
        for (original, marker) in originals.iter().zip(table.rows()) {
            let mut uses = HashSet::new();
            collect_references(original, &mut uses);
            assert!(
                !uses.is_empty(),
                "{path} must retain the original Record or component evidence"
            );
            compare_marker_row(original, marker).map_err(|error| format!("{path}: {error}"))?;
        }
    }
    origins.verify_in_document(&full)?;
    Ok(())
}
