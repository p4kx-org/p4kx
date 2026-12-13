// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_export::{CatalogOptions, CatalogPublicationMode};
use p4kx_testkit::TestRecord;
use serde_json::Value;

use super::{TABLES, TestResult, expected_tables};
use crate::commodity_v3_fixture::{self as source, DcbOrigin};
use crate::real_archive_catalog_table_parity::{
    Origins, collect_references, fingerprint, project_full_value,
};

#[expect(
    dead_code,
    reason = "The physical slot witness uses the original linked container outside the Items directory."
)]
#[path = "../it/catalog_weapon_linked_ammo_fixture.rs"]
mod fixture;

#[test]
fn selected_weapon_markers_match_direct_and_linked_full_slots() -> TestResult {
    let source = fixture::build(fixture::Case::Unique).record(
        TestRecord::new(
            0x805,
            "EntityClassDefinition",
            "EntityClassDefinition.DirectMagazine",
            "libs/foundry/records/entities/scitem/ships/direct_magazine.xml",
        )
        .with_instance_index(1),
    );
    let (_directory, archive) = source::open(&source, DcbOrigin::Encrypted)?;
    let expected = expected_tables(&archive)?;
    assert_eq!(expected.direct, [1, 1, 2], "original direct component rows");
    assert_eq!(
        expected
            .tables
            .each_ref()
            .map(super::DigestedTable::dependency_count),
        [0, 1, 1],
        "the physical magazine outside the Items directory contributes two linked rows",
    );

    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..source::options()
    };
    let written = p4kx_export::build_catalog(&archive, options.with_full_provenance())?;
    let full: Value = serde_json::from_slice(written.json())?;
    let mut origins = Origins::default();
    for (path, table) in TABLES.into_iter().zip(&expected.tables) {
        let original = full
            .pointer(&format!("{path}/rows"))
            .and_then(Value::as_array)
            .ok_or("physical catalog rows")?;
        origins.extend_export_document(&full, original)?;
        let mut digests = Vec::new();
        for row in original {
            let mut required = HashSet::new();
            collect_references(row, &mut required);
            assert!(
                !required.is_empty(),
                "Full contributing source references at {path}"
            );
            let mut marker = row.clone();
            project_full_value(&mut marker)?;
            digests.push(fingerprint(marker)?);
        }
        assert!(
            table.physical_order_digests().eq(digests),
            "ordered physical SDK rows match the Full projection at {path}"
        );
    }
    origins.verify_in_document(&full)?;
    Ok(())
}
