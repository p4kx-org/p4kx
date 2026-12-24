// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_extraction::Guid;

use super::{
    ContractQueryCoverage, GeneratorFacets, Interpreter, Projected, RETAINED, Retention,
    TestResult, finish, fixture, test_support,
};
use crate::guid_text::CatalogGuid;
use crate::spawn_model::{
    ShipSpawnGroup, ShipSpawnOption, ShipSpawnPool, ShipSpawnSlot, SpawnLevel, SpawnPoolLink,
};
use crate::spawn_tag_text::SpawnTagText;

fn option(weight: f32, excluded: &str) -> ShipSpawnOption {
    ShipSpawnOption {
        weight: Some(weight),
        concurrent_amount: Some(2),
        include_location_ai_spawn_tags: Some(false),
        crew_inherits_location_faction: Some(true),
        tags: vec![SpawnTagText::owned("vehicle".to_owned())],
        negative_tags: vec![SpawnTagText::owned(excluded.to_owned())],
        markup_tags: Vec::new(),
        entity_tags: Vec::new(),
        initial_damage_guid: None,
        name_property_variable: None,
    }
}

fn link(variable: &str, pool_guid: CatalogGuid) -> SpawnPoolLink {
    SpawnPoolLink {
        variable: variable.to_owned(),
        level: SpawnLevel::Contract,
        token: None,
        pool_guid,
    }
}

#[test]
fn shared_and_missing_ship_targets_keep_link_and_option_order() -> TestResult {
    test_support::with_projection(&fixture::database(Some("Retained")), |forge, projection| {
        let mut interpreter =
            Interpreter::new(forge, projection, None, GeneratorFacets::Summaries)?;
        let mut coverage = ContractQueryCoverage::default();
        let mut output = Projected::default();
        let mut transaction = super::transaction(projection, Retention::SummariesWithShipSpawns);
        let tree = forge.record(RETAINED).ok_or("second owner")?.tree()?;
        interpreter.generator(&tree, true, &mut transaction, &mut output, &mut coverage)?;
        let [row] = transaction.pending.as_mut_slice() else {
            return Err("one pending contract".into());
        };
        let shared = CatalogGuid(Guid::from_stored([1; 16]));
        let missing = CatalogGuid(Guid::from_stored([2; 16]));
        row.base.ship_spawns = vec![link("Z", shared), link("M", missing), link("A", shared)];
        let links = serde_json::to_value(&row.base.ship_spawns)?;
        let pool = ShipSpawnPool {
            guid: shared,
            allowed_for_mission_restricted_deliveries: Some(false),
            groups: vec![ShipSpawnGroup {
                name: Some("Wave".to_owned()),
                slots: vec![ShipSpawnSlot {
                    options: vec![option(7.0, "heavy"), option(2.0, "light")],
                }],
            }],
        };
        let expected = serde_json::to_value(&pool)?;
        transaction.pools.ships.insert(shared.text(), pool);
        finish::finish(
            projection,
            &BTreeSet::from([RETAINED]),
            None,
            transaction,
            &mut output,
            &mut coverage,
            None,
        )?;
        let [actual] = output.ship_links.as_slice() else {
            return Err("one ordered slice for the surviving row".into());
        };
        assert_eq!(
            serde_json::to_value(actual)?,
            links,
            "retain unresolved links"
        );
        let [actual] = output.ships.as_slice() else {
            return Err("one available pool shared by both variables".into());
        };
        assert_eq!(
            serde_json::to_value(actual)?,
            expected,
            "ordered alternatives and exclusions"
        );
        Ok(())
    })
}
