// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::EquipmentSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::Archive;
use serde::Serialize;

use crate::real_archive_catalog_table_parity::{
    Origins, Table, TestResult, capture_rows, with_bound_measurement_from_producer,
};
use crate::real_archive_resource_configurations_sdk::component_identity;
use crate::real_archive_verification::print_line;

#[path = "real_archive_supply_claim.rs"]
pub(crate) mod claim;

use claim::Claim;

#[derive(Clone, Copy)]
enum Family {
    Tanks,
    Intakes,
    Containers,
    Components,
    Connections,
}

const FAMILIES: [Family; 5] = [
    Family::Tanks,
    Family::Intakes,
    Family::Containers,
    Family::Components,
    Family::Connections,
];

impl Family {
    const fn path(self) -> &'static str {
        match self {
            Self::Tanks => "/configurations/fuelTanks",
            Self::Intakes => "/configurations/fuelIntakes",
            Self::Containers => "/configurations/resourceContainers",
            Self::Components => "/configurations/resourceComponents",
            Self::Connections => "/configurations/resourceConnections",
        }
    }

    fn read(
        self,
        archive: &Archive,
        parsed: &ParsedCatalogQueries<'_>,
        tables: Option<&mut Vec<Table>>,
    ) -> TestResult<Claim> {
        let all = CatalogRecordSelection::All;
        let query = Query {
            archive,
            path: self.path(),
            tables,
        };
        match self {
            Self::Tanks => parsed.with_fuel_tanks(all, None, |rows| query.observe(&rows))?,
            Self::Intakes => parsed.with_fuel_intakes(all, None, |rows| query.observe(&rows))?,
            Self::Containers => {
                parsed.with_resource_containers(all, None, |rows| query.observe(&rows))?
            }
            Self::Components => {
                parsed.with_resource_components(all, None, |rows| query.observe(&rows))?
            }
            Self::Connections => {
                parsed.with_resource_connections(all, None, |rows| query.observe(&rows))?
            }
        }
    }
}

struct Query<'a> {
    archive: &'a Archive,
    path: &'static str,
    tables: Option<&'a mut Vec<Table>>,
}

impl Query<'_> {
    fn observe<Row: Serialize, Dependencies>(
        self,
        snapshot: &EquipmentSnapshot<'_, Row, Dependencies>,
    ) -> TestResult<Claim> {
        let claim = Claim::observe(self.path, self.archive.build(), snapshot)?;
        if let Some(tables) = self.tables {
            tables.push(capture_rows(
                snapshot.availability(),
                snapshot.rows(),
                snapshot.source_inventory(),
                &mut Origins::default(),
                component_identity,
            )?);
        }
        Ok(claim)
    }
}

#[test]
#[ignore = "same Build: set P4KX_DATA_P4K, P4KX_CATALOG_MEASUREMENT_DIR and P4KX_RESOURCE_SUPPLY_PRODUCER_REVISION"]
fn installed_resource_supply_sdk_matches_one_complete_catalog() -> TestResult {
    let revision = std::env::var("P4KX_RESOURCE_SUPPLY_PRODUCER_REVISION")
        .map_err(|_| "configure the exact resource-supply Catalog producer revision")?;
    let (counts, claims) =
        with_bound_measurement_from_producer(&revision, |archive, measurement| {
            let session =
                CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
            let parsed = session.parsed(None)?;
            let mut tables = Vec::with_capacity(FAMILIES.len());
            let mut claims = Vec::with_capacity(FAMILIES.len());
            for family in FAMILIES {
                claims.push(family.read(archive, &parsed, Some(&mut tables))?);
            }
            let tables = tables
                .try_into()
                .map_err(|_| "missing resource supply table")?;
            let counts = measurement
                .verify_tables_with_retained_marker_origins(FAMILIES.map(Family::path), &tables)?;
            Ok((counts, claims))
        })?;
    let [tanks, intakes, containers, components, connections] = counts.rows;
    print_line(&format!(
        "Resource supply SDK parity: fuelTankRows={tanks} fuelIntakeRows={intakes} resourceContainerRows={containers} resourceComponentRows={components} resourceConnectionRows={connections} sourceUses={} physicalSources={}",
        counts.source_uses, counts.physical_sources,
    ));
    for claim in claims {
        claim.report();
    }
    Ok(())
}

#[test]
#[ignore = "standalone SDK peak: configure one resource supply dataset and its verified marker claim"]
fn installed_resource_supply_cold_query() -> TestResult {
    claim::cold(cold_query)
}

fn cold_query(archive: &Archive, dataset: &str) -> TestResult<Claim> {
    let family = FAMILIES
        .into_iter()
        .find(|family| family.path() == dataset)
        .ok_or("configure one exact resource supply dataset")?;
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
    family.read(archive, &session.parsed(None)?, None)
}

#[test]
fn supply_marker_claim_matches_both_physical_components_in_a_fresh_session() -> TestResult {
    use p4kx_testkit::{
        DataForgeBuilder, TestEntity, TestInstance, TestStruct, TestType, TestValue, entity_schema,
    };

    const TANK: &str = "SCItemFuelTankParams";
    const FLOW: &str = "hydrogenMaxFlowMultiplier";
    let tank =
        |value| TestValue::Struct(TestInstance::new(TANK).value(FLOW, TestValue::Single(value)));
    let database = entity_schema(DataForgeBuilder::new().version(8))
        .structure(
            TestStruct::new(TANK)
                .parent("DataForgeComponentParams")
                .field(FLOW, TestType::Single),
        )
        .record(
            TestEntity::new(
                1,
                "TwinTank",
                "libs/foundry/records/entities/scitem/fuel/tanks.xml",
            )
            .attach_type("Misc")
            .component(tank(-0.0))
            .component(tank(2.0))
            .record(),
        );
    let (_directory, archive) = claim::fixture(&database)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let mut tables = Vec::new();
    let expected = Family::Tanks.read(&archive, &session.parsed(None)?, Some(&mut tables))?;
    let [table] = tables.as_slice() else {
        return Err("expected one fuel tank table".into());
    };
    assert_eq!(table.rows().len(), 2, "both physical occurrences survive");
    assert_eq!(
        cold_query(&archive, Family::Tanks.path())?,
        expected,
        "the standalone query preserves the full marker sequence"
    );
    assert!(
        cold_query(&archive, Family::Intakes.path()).is_err(),
        "a missing family cannot establish supply coverage"
    );
    assert!(
        cold_query(&archive, "fuelTanks").is_err(),
        "the dataset needs its exact path"
    );
    Ok(())
}
