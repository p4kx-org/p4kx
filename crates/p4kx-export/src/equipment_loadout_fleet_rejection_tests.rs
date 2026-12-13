// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{
    DataForgeBuilder, TestEntity, TestLoadout, TestLoadoutEntry, TestPort, TestRecord, TestStruct,
    entity_schema,
};

use crate::build::original_input::ship_pool_test_input;
use crate::catalog_queries::equipment::LoadoutSnapshot;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use crate::contract_loadout::Loadout;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn marker_loadout_batches_keep_one_rejection_per_physical_record_and_role() -> TestResult {
    let bytes = fixture();
    ship_pool_test_input::with_input(&bytes, Vec::new(), |archive, _, _, _| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let marker = parsed.read_loadouts(CatalogRecordSelection::All, None)?;
        let full = parsed.loadout_source_witness(CatalogRecordSelection::All)?;
        let ordered = |snapshot: &LoadoutSnapshot| {
            snapshot
                .rows
                .iter()
                .map(Loadout::record_index)
                .collect::<Vec<_>>()
        };
        assert_eq!(ordered(&marker), ordered(&full));
        assert_eq!(ordered(&marker), (1..=65).collect::<Vec<_>>());
        assert_eq!(
            independent_rejection_count(&parsed, &marker)?,
            marker.dependencies.resolver.incomplete_fields() + 2,
            "each role counts once across the owner batches"
        );
        let marker = &marker.dependencies.resolver;
        let full = &full.dependencies.resolver;
        assert_eq!(marker.incomplete_fields(), full.incomplete_fields());
        assert_eq!(marker.failed_records(), full.failed_records());
        assert_eq!(marker.failed_entries(), full.failed_entries());
        assert_eq!(marker.incomplete_records(), full.incomplete_records());
        assert_eq!(marker.directory_complete(), full.directory_complete());
        Ok(())
    })
}

fn independent_rejection_count(
    parsed: &ParsedCatalogQueries<'_>,
    snapshot: &LoadoutSnapshot,
) -> TestResult<usize> {
    let expected = [
        (1, "not_an_entity"),
        (33, "not_an_entity"),
        (34, "assortment"),
        (65, "assortment"),
    ];
    let mut count = 0;
    for (root, reason) in expected {
        let row = snapshot
            .rows
            .iter()
            .find(|row| row.record_index() == root)
            .ok_or("the rejecting Loadout owner must be present")?;
        assert!(
            row.issues().contains(&reason),
            "the fixture reaches {reason}"
        );
        let selected = parsed.read_loadouts(
            CatalogRecordSelection::RecordIndex(row.record_index()),
            None,
        )?;
        count += selected.dependencies.resolver.incomplete_fields();
    }
    Ok(count)
}

fn fixture() -> Vec<u8> {
    const WRONG: u128 = 1000;
    let mut forge = entity_schema(DataForgeBuilder::new())
        .structure(TestStruct::new("WrongLoadoutTarget"))
        .record(TestRecord::new(
            WRONG,
            "WrongLoadoutTarget",
            "WrongLoadoutTarget.synthetic",
            "synthetic/wrong.xml",
        ));
    for root in 1..=65 {
        let ship = TestEntity::new(
            root,
            format!("SyntheticShip{root}"),
            format!("libs/foundry/records/entities/spaceships/synthetic_ship_{root}.xml"),
        );
        let ship = match root {
            1 | 33 => ship
                .port(TestPort::new("target"))
                .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
                    "target", WRONG,
                )])),
            34 | 65 => ship.loadout(TestLoadout::RandomGenerated(vec![WRONG])),
            _ => ship,
        };
        forge = forge.record(ship.record());
    }
    forge.build()
}
