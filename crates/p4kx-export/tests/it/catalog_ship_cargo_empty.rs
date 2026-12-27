// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_extraction::EvidenceStatus;
use p4kx_testkit::{DataForgeBuilder, TestEntity, TestLoadout, TestLoadoutEntry};

use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

const HOST: u128 = 1;
const MODULE: u128 = 2;

fn empty_ship(loadout: TestLoadout) -> DataForgeBuilder {
    let module = TestEntity::new(
        MODULE,
        "Fixture_Module",
        "libs/foundry/records/entities/scitem/ships/module.xml",
    )
    .loadout(loadout);
    let host = TestEntity::new(
        HOST,
        "Fixture_Host",
        "libs/foundry/records/entities/spaceships/host.xml",
    )
    .vehicle("unavailable.xml", "")
    .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
        "module", MODULE,
    )]));
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .record(module.record())
        .record(host.record())
}

#[test]
fn empty_cargo_requires_resolved_attachments_in_both_ship_queries() -> TestResult {
    let missing = || TestLoadoutEntry::class("nested", "MissingEntity");
    let cycle = || TestLoadoutEntry::reference("laser", MODULE);
    let nested = |loadout| TestLoadout::Manual(vec![cycle().loadout(loadout)]);
    for (loadout, expected) in [
        (TestLoadout::Manual(Vec::new()), Some(0.0)),
        (TestLoadout::Manual(vec![cycle()]), Some(0.0)),
        (nested(TestLoadout::Manual(Vec::new())), Some(0.0)),
        (nested(TestLoadout::Manual(vec![missing()])), None),
        (nested(TestLoadout::Xml("unread.xml".to_owned())), None),
        (
            TestLoadout::Manual(vec![TestLoadoutEntry::reference("ship", HOST)]),
            None,
        ),
        (TestLoadout::Xml("missing.xml".to_owned()), None),
        (TestLoadout::Manual(vec![missing()]), None),
        (TestLoadout::Manual(vec![cycle(), missing()]), None),
    ] {
        let database = empty_ship(loadout);
        let (_folder, archive) = common::open(&database, DcbOrigin::Encrypted)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        parsed.with_ship_sources_and_store_slugs(None, |snapshot, _, _| -> TestResult {
            let [ship] = snapshot.rows() else {
                return Err("one checked ship".into());
            };
            let cargo = ship.cargo();
            assert!(cargo.mounts().is_empty());
            assert!(cargo.has_unresolved_loadout());
            assert_eq!(cargo.grids_with_issue().value(), Some(&0));
            assert_eq!(cargo.scu_complete(), expected.is_some());
            assert_eq!(cargo.by_use().is_complete(), expected.is_some());
            assert_eq!(cargo.by_use().freight_scu().value().copied(), expected);
            assert_eq!(cargo.by_use().crafting_scu().value().copied(), expected);
            assert_eq!(cargo.by_use().mining_scu().value().copied(), expected);
            assert!(!cargo.scu().origin().source_set_complete());
            Ok(())
        })??;
        parsed.values_only().with_ship_sources_and_store_slugs(
            None,
            |snapshot, _, _| -> TestResult {
                let [ship] = snapshot.rows.as_slice() else {
                    return Err("one values-only ship".into());
                };
                assert!(matches!(ship.evidence, EvidenceStatus::Unassessed));
                assert!(ship.cargo.has_unresolved_loadout);
                assert_eq!(ship.cargo.freight_scu, expected);
                assert_eq!(ship.cargo.crafting_scu, expected);
                assert_eq!(ship.cargo.mining_scu, expected);
                Ok(())
            },
        )??;
    }
    Ok(())
}
