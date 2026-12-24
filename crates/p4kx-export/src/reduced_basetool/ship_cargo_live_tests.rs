// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::io;

use p4kx_extraction::Archive;
use p4kx_testkit::{self as testkit, watchdog};
use serde_json::Value;

use super::super::selected_texts::SelectedTexts;
use super::super::ship_equipment;
use super::ShipCargo;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_crafting_volumes_match_canonical_ship_sources() -> TestResult {
    watchdog::start();
    let archive = Archive::open_with_key(
        testkit::real_archive_path()?,
        Some(testkit::real_archive_key()?),
    )?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let scratch = tempfile::tempdir()?;
    let mut cargo = BTreeMap::new();
    let mut expected = BTreeMap::new();
    parsed.with_ship_sources(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            for ship in snapshot.rows() {
                let facts = ship.base_facts();
                let index = *facts.ship_record_index().value().ok_or("physical owner")?;
                let split = facts.cargo().by_use();
                if split.is_complete() && split.crafting_scu().value().is_some_and(|&scu| scu > 0.0)
                {
                    let amounts = [
                        *split.freight_scu().value().ok_or("freight")?,
                        *split.crafting_scu().value().ok_or("crafting")?,
                        *split.mining_scu().value().ok_or("mining")?,
                    ];
                    let installed = *facts.cargo().scu().value().ok_or("installed capacity")?;
                    expected.insert(index, Expected { installed, amounts });
                }
                cargo.insert(index, ShipCargo::from(facts));
            }
            Ok(())
        },
    )??;
    let (staged, _) = ship_equipment::collect(
        &parsed,
        scratch.path(),
        None,
        cargo,
        &mut SelectedTexts::default(),
    )?;
    let facts = serde_json::to_value(staged.ship_base_facts)?;
    let rows = facts["rows"].as_array().ok_or("ship base rows")?;
    compare(rows, expected)
}

struct Expected {
    installed: f64,
    amounts: [f64; 3],
}

fn compare(rows: &[Value], mut expected: BTreeMap<u32, Expected>) -> TestResult {
    use std::io::Write;

    let count = expected.len();
    assert!(count > 0, "installed archive covers crafting storage");
    let mut complete = 0;
    for row in rows {
        let index = u32::try_from(
            row["shipRecordIndex"]["value"]
                .as_u64()
                .ok_or("ship index")?,
        )?;
        let cargo = &row["cargo"];
        if cargo["freight"]["complete"] == true {
            complete += 1;
        }
        if let Some(Expected { installed, amounts }) = expected.remove(&index) {
            assert_eq!(cargo["scu"]["value"], installed, "{index} installed");
            assert_eq!(
                cargo["scuComplete"], true,
                "{index} complete installed capacity"
            );
            let roles = ["freight", "crafting", "mining"].into_iter().zip(amounts);
            for (role, amount) in roles {
                assert_eq!(cargo[role]["scu"], amount, "{index} {role}");
                assert_eq!(
                    cargo[role]["observedScu"], amount,
                    "{index} {role} observed"
                );
                assert_eq!(cargo[role]["complete"], true, "{index} {role} completeness");
                assert_eq!(
                    cargo[role]["autoLoadEligible"],
                    role == "freight",
                    "{index} {role} loading"
                );
            }
            writeln!(
                io::stdout().lock(),
                "ship={index} split={amounts:?} installed={}",
                cargo["scu"]["value"]
            )?;
        }
    }
    assert!(
        expected.is_empty(),
        "every crafting ship reached the reduced table"
    );
    writeln!(
        io::stdout().lock(),
        "ships={} complete={complete} crafting={count}",
        rows.len()
    )?;
    Ok(())
}
