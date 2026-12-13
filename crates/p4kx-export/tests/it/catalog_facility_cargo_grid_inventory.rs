// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::TestCargoGridLayout;
use serde_json::{Value, json};

use super::GRID_SCU;
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as proof;

#[test]
fn inventory_backed_grid_classifies_only_known_open_freight_with_proof() -> TestResult {
    for (always_open, exclude_cargo) in [(false, false), (true, false), (false, true)] {
        let database =
            p4kx_testkit::cargo_grid_facility_database_for(TestCargoGridLayout::InventoryOnly {
                always_open,
                exclude_cargo,
            });
        let (_directory, archive) = common::open(&database, DcbOrigin::Encrypted)?;
        let catalog: Value = serde_json::from_slice(
            p4kx_export::build_catalog(&archive, common::options().with_full_provenance())?.json(),
        )?;
        let grid = super::only_grid(&catalog)?;
        assert_eq!(
            grid["sourceType"]["value"],
            "SCItemInventoryContainerComponentParams"
        );
        assert_eq!(grid["componentOrdinal"]["value"], 1);
        assert_eq!(grid["capacity"]["scu"]["value"], GRID_SCU);
        assert_eq!(grid["invisible"]["state"], "absent");
        if exclude_cargo {
            assert_eq!(grid["miningOnly"]["state"], "absent");
        } else {
            proof::present(grid, "miningOnly", &json!(false), Some(true))?;
        }
        proof::closure(&catalog)?;
    }
    Ok(())
}
