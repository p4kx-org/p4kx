// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::build_catalog;
use p4kx_export::catalog_queries::equipment::with_facilities;
use p4kx_export::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection};
use p4kx_testkit::{DataForgeBuilder, TestEntity, TestStruct, entity_schema};
use serde_json::Value;

use super::{TestResult, common, proof};

#[test]
fn attachment_candidates_need_a_panel_value_or_a_dedicated_declaration() -> TestResult {
    for (kind, gateway, availability, count) in [
        ("Misc", false, "absent", 0),
        ("CargoGrid", false, "absent", 0),
        ("ControlPanel", false, "available", 1),
        ("Misc", true, "available", 0),
    ] {
        let mut database = entity_schema(DataForgeBuilder::new().version(8));
        if gateway {
            database = database.structure(
                TestStruct::new("TransportGatewayControlPanelParams")
                    .parent("DataForgeComponentParams"),
            );
        }
        let owner = TestEntity::new(
            1,
            "FixtureOwner",
            "libs/foundry/records/entities/scitem/fixture/owner.xml",
        )
        .attach_type(kind);
        let database = database.record(owner.record());
        let (_folder, archive) = common::open(&database, common::DcbOrigin::Plain)?;
        with_facilities(
            &archive,
            CatalogRecordSelection::All,
            None,
            |snapshot| -> TestResult {
                assert_eq!(
                    snapshot.coverage(),
                    &CatalogRecordCoverage::default(),
                    "complete owner scan"
                );
                assert_eq!(
                    serde_json::to_value(snapshot.availability())?,
                    availability,
                    "SDK availability for {kind}"
                );
                assert_eq!(snapshot.rows().len(), count, "SDK owners for {kind}");
                Ok(())
            },
        )??;
        let built = build_catalog(&archive, common::options().with_full_provenance())?;
        let catalog: Value = serde_json::from_slice(built.json())?;
        let facilities = proof::at(&catalog, "/configurations/facilities")?;
        assert_eq!(
            proof::at(facilities, "/availability")?,
            availability,
            "catalog availability for {kind}"
        );
        assert_eq!(
            proof::rows(facilities, "/rows")?.len(),
            count,
            "catalog rows for {kind}"
        );
    }
    Ok(())
}
