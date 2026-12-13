// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::MissionLocationTemplateSnapshot;
use p4kx_extraction::SourceValueState;
use serde_json::Value;

use super::TestResult;
use crate::health_origin_assertions::at;

pub(super) fn spawn(snapshot: &MissionLocationTemplateSnapshot<'_>, full: &[Value]) -> TestResult {
    let spawn = first_spawn(snapshot)?;
    assert_eq!(
        spawn.limits().min_group_size().value(),
        Some(&-1),
        "signed limit"
    );
    let minimum = spawn
        .limits()
        .min_spawn_delay()
        .value()
        .ok_or("minimum delay")?;
    let maximum = spawn
        .limits()
        .max_spawn_delay()
        .value()
        .ok_or("maximum delay")?;
    assert_eq!(
        minimum.raw_bits(),
        (-0.0_f32).to_bits(),
        "negative zero bits"
    );
    assert_eq!(maximum.raw_bits(), 0x7fc0_4321, "original nonfinite bits");
    assert!(
        maximum.finite().is_none(),
        "nonfinite has no finite decimal projection"
    );
    let positive = spawn
        .tags()
        .positive_character_tags()
        .value()
        .ok_or("positive tags")?;
    let slots = positive.tags().value().ok_or("tag slots")?;
    let [first, null, repeated] = slots.as_slice() else {
        return Err("three original operands".into());
    };
    assert_eq!(
        null.state(),
        SourceValueState::Null,
        "null slot stays in its original position"
    );
    assert_eq!(
        first.value().ok_or("first Tag")?.guid().value(),
        repeated.value().ok_or("repeated Tag")?.guid().value(),
        "same authored target"
    );
    let original = full.first().ok_or("physical location row")?;
    let positive = at(
        original,
        "/configuration/value/autoSpawnSettings/value/0/value/positiveCharacterTags/value/tags/value",
    )?;
    distinct_occurrences(positive, 0, 2)
}

pub(super) fn inventory(
    snapshot: &MissionLocationTemplateSnapshot<'_>,
    full: &[Value],
) -> TestResult {
    complete_spawn(snapshot, full)?;
    let items = first_spawn(snapshot)?
        .inventory_items()
        .value()
        .ok_or("inventory")?;
    assert_eq!(items.len(), 2, "two authored inventory rows");
    for item in items {
        let item = item.value().ok_or("inventory row")?;
        assert_eq!(
            item.entity_class().state(),
            SourceValueState::Null,
            "original null reference"
        );
        assert_eq!(item.quantity().value(), Some(&-1), "signed quantity");
        assert_eq!(
            item.amount_inventories_to_fill().value(),
            Some(&0),
            "zero remains zero"
        );
        assert_eq!(
            item.mark_as_mission_item().value(),
            Some(&false),
            "false remains false"
        );
        assert_eq!(
            item.authored_fields().roots().len(),
            1,
            "additional original field stays typed"
        );
    }
    let original = full.first().ok_or("physical location row")?;
    let inventory = at(
        original,
        "/configuration/value/autoSpawnSettings/value/0/value/inventoryItems/value",
    )?;
    distinct_occurrences(inventory, 0, 1)
}

fn distinct_occurrences(rows: &Value, first: usize, repeated: usize) -> TestResult {
    let uses = |index| at(rows, &format!("/{index}/sourceUsesRefs"));
    let first = uses(first)?.as_array().ok_or("first original uses")?;
    let repeated = uses(repeated)?.as_array().ok_or("repeated original uses")?;
    assert!(
        !first.is_empty() && !repeated.is_empty(),
        "both authored slots have evidence in the Full Catalog"
    );
    assert_ne!(
        first, repeated,
        "repeated values keep their physical occurrences"
    );
    Ok(())
}

fn first_spawn<'a, 'source>(
    snapshot: &'a MissionLocationTemplateSnapshot<'source>,
) -> TestResult<&'a p4kx_export::catalog_queries::LocationAutoSpawnSettings<'source>> {
    let config = snapshot
        .rows
        .first()
        .and_then(|row| row.configuration().value())
        .ok_or("configuration")?;
    config
        .auto_spawn_settings()
        .value()
        .and_then(|rows| rows.first())
        .and_then(|row| row.value())
        .ok_or_else(|| "first spawn setting".into())
}

fn complete_spawn(snapshot: &MissionLocationTemplateSnapshot<'_>, full: &[Value]) -> TestResult {
    spawn(snapshot, full)?;
    let spawn = first_spawn(snapshot)?;
    assert_eq!(
        spawn.name().value().copied(),
        Some("FixtureSpawnName"),
        "original name"
    );
    assert_eq!(
        spawn.initial_activity().value().copied(),
        Some("FixtureSpawnActivity"),
        "original activity"
    );
    assert_eq!(
        spawn.exclude_ship_crew().value(),
        Some(&true),
        "authored crew flag"
    );
    assert_eq!(
        spawn.limits().max_group_size().value(),
        Some(&5),
        "group limit"
    );
    assert_eq!(
        spawn.limits().max_concurrent_spawns().value(),
        Some(&7),
        "concurrency limit"
    );
    assert_eq!(
        spawn.limits().max_spawns().value(),
        Some(&11),
        "total limit"
    );
    assert_eq!(
        spawn.mission_allied_marker().value(),
        Some(&false),
        "authored marker flag"
    );
    assert_eq!(
        spawn.is_critical().value(),
        Some(&true),
        "authored critical flag"
    );
    assert_eq!(
        spawn.authored_fields().roots().len(),
        1,
        "additional settings field stays typed"
    );
    let faction = spawn.faction_override().value().ok_or("faction selector")?;
    assert!(
        faction.guid().value().is_some(),
        "original faction selector remains present"
    );
    assert!(
        faction.resolved_index().is_none(),
        "fixture target remains unresolved"
    );
    Ok(())
}
