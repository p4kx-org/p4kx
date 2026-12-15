// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, VecDeque};
use std::error::Error;
use std::num::NonZeroUsize;
use std::time::Instant;

use p4kx_export::Playability;
use p4kx_export::catalog_queries::equipment::{
    ItemDefinitionSelection, LoadoutOwnerKind, LoadoutOwnerSelection, LoadoutVisitSummary,
    ShipManufacturerValue,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, DataForgeEntry, Guid, Language};
use serde_json::Value as Json;

use crate::real_archive_verification;
use equipment_values::{Name, Owner, Part};

#[path = "equipment_values.rs"]
mod equipment_values;

type Check<T = ()> = Result<T, Box<dyn Error>>;
const ALL: CatalogRecordSelection = CatalogRecordSelection::All;
const WINDOW: usize = 32;

struct Maker {
    index: u32,
    guid: Guid,
    name: Option<Name>,
}

struct Ship {
    guid: Guid,
    name: Option<Name>,
    manufacturer: Option<Guid>,
    tags: Option<String>,
    class: Option<String>,
    playability: Option<Playability>,
    cargo: Option<f64>,
    complete: bool,
    issues: Option<u64>,
}

#[test]
#[ignore = "requires an installed Archive with local access to Loadout sources"]
fn installed_compact_equipment_refresh() -> Check {
    let start = Instant::now();
    let archive = Archive::open_with_key(
        p4kx_testkit::real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )?;
    let change = archive.build().ok_or("missing Build")?.change_number();
    let entry = DataForgeEntry::read(&archive)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[Language::English, Language::German]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let makers = read_makers(&parsed)?;
    let (ships, slugs) = read_ships(&parsed)?;
    let mut parts = read_parts(&parsed)?;
    let mut owners = VecDeque::new();
    let (summary, slots) = check_slots(&parsed, &ships, &parts, &mut owners)?;
    real_archive_verification::print_line(&format!(
        "compact en+de with captured values build={change} ms={} manufacturers={} ships={} items={} owners={} rows={} slots={slots} incompleteOwners={} incompleteLoadoutFields={}",
        start.elapsed().as_millis(),
        makers.len(),
        ships.len(),
        parts.len(),
        summary.owner_count,
        summary.row_count,
        summary.owners_with_incomplete_dependencies,
        summary.coverage.incomplete_fields.len()
    ));
    assert!(
        slots > 0 && !ships.is_empty() && !parts.is_empty() && !makers.is_empty(),
        "empty equipment index"
    );
    assert_eq!(
        summary.missing_record_indices,
        [] as [u32; 0],
        "unmatched slot selection"
    );
    assert!(summary.dependencies_complete, "Loadout scope is incomplete");
    assert_eq!(
        summary.owners_with_incomplete_dependencies, 0,
        "owners with incomplete dependencies"
    );
    let comparison = Instant::now();
    compare_slugs(&parsed, &slugs)?;
    compare_makers(&parsed, &makers)?;
    compare_ships(&parsed, &ships, &entry)?;
    compare_parts(&parsed, &mut parts)?;
    compare_slots(&parsed, &mut owners, &summary)?;
    real_archive_verification::print_line(&format!(
        "full equipment comparison build={change} ms={}",
        comparison.elapsed().as_millis()
    ));
    Ok(())
}

fn read_makers(parsed: &ParsedCatalogQueries<'_>) -> Check<Vec<Maker>> {
    Ok(parsed.with_manufacturer_names(ALL, None, |snapshot| {
        assert!(
            snapshot.game_texts.is_empty(),
            "manufacturer descriptions were projected"
        );
        snapshot
            .rows
            .iter()
            .map(|row| Maker {
                index: row.record_index,
                guid: row.guid,
                name: Name::resolve(row.name.as_ref(), |id| snapshot.public_name(id)),
            })
            .collect::<Vec<_>>()
    })?)
}

fn compare_slugs(parsed: &ParsedCatalogQueries<'_>, slugs: &Json) -> Check {
    parsed.with_ship_store_slugs(None, None, |snapshot| -> Check {
        assert_eq!(
            *slugs,
            serde_json::to_value(snapshot.rows())?,
            "embedded Store mapping"
        );
        Ok(())
    })?
}

fn check_slots(
    parsed: &ParsedCatalogQueries<'_>,
    ships: &BTreeMap<u32, Ship>,
    parts: &BTreeMap<u32, Part>,
    owners: &mut VecDeque<Owner>,
) -> Check<(LoadoutVisitSummary, usize)> {
    let mut slots = 0_usize;
    let summary = parsed.visit_slot_owners_parallel(
        LoadoutOwnerSelection::Records(ALL),
        NonZeroUsize::new(WINDOW).ok_or("empty window")?,
        None,
        |owner| -> Check {
            let guid = match owner.entity_kind {
                LoadoutOwnerKind::Ship => ships.get(&owner.record_index).map(|ship| &ship.guid),
                LoadoutOwnerKind::Item => parts.get(&owner.record_index).map(|part| &part.guid),
                _ => return Err("unrecognized Loadout owner".into()),
            };
            assert_eq!(
                guid,
                Some(&owner.entity_guid),
                "owner {}",
                owner.record_index
            );
            owners.push_back(Owner::read(owner));
            for (index, slot) in owner.slots.unwrap_or_default().iter().enumerate() {
                assert!(
                    slot.parent.is_none_or(|parent| parent < index),
                    "parent must precede slot {index}"
                );
                slots += 1;
            }
            Ok(())
        },
    )?;
    Ok((summary, slots))
}

fn compare_slots(
    parsed: &ParsedCatalogQueries<'_>,
    owners: &mut VecDeque<Owner>,
    expected: &LoadoutVisitSummary,
) -> Check {
    let full = parsed.visit_loadout_owners_parallel(
        LoadoutOwnerSelection::Records(ALL),
        NonZeroUsize::new(WINDOW).ok_or("empty window")?,
        None,
        |owner| -> Check {
            owners
                .pop_front()
                .ok_or("missing compact owner")?
                .compare(owner)
        },
    )?;
    assert!(owners.is_empty(), "unmatched compact owners");
    assert_eq!(expected.owner_count, full.owner_count, "owner count");
    assert_eq!(expected.row_count, full.row_count, "Loadout count");
    assert_eq!(
        expected.dependencies_complete, full.dependencies_complete,
        "dependency coverage"
    );
    assert_eq!(
        expected.coverage.incomplete_fields, full.coverage.incomplete_fields,
        "field gaps"
    );
    Ok(())
}

fn read_parts(parsed: &ParsedCatalogQueries<'_>) -> Check<BTreeMap<u32, Part>> {
    let mut parts = BTreeMap::new();
    let definitions = parsed.visit_part_index(
        ItemDefinitionSelection::Records(ALL),
        None,
        |index, entry| -> Check {
            assert!(
                parts.insert(index, Part::compact(entry)?).is_none(),
                "duplicate Item Record {index}"
            );
            Ok(())
        },
    )?;
    assert_eq!(
        definitions.owner_count(),
        parts.len(),
        "each owner yields one part"
    );
    assert_eq!(
        definitions.missing_record_indices(),
        [] as [u32; 0],
        "unmatched part selection"
    );
    Ok(parts)
}

fn read_ships(parsed: &ParsedCatalogQueries<'_>) -> Check<(BTreeMap<u32, Ship>, Json)> {
    parsed.with_ship_index_and_store_slugs(None, |snapshot, slugs, summary| -> Check<_> {
        assert_eq!(slugs.len(), summary.exported, "Store export count");
        assert!(
            snapshot.game_texts().is_empty(),
            "Ship descriptions were projected"
        );
        let mut ships = BTreeMap::new();
        for row in snapshot.rows() {
            let index = row.record_index().value().ok_or("Ship Record index")?;
            let ship = Ship {
                guid: *row.guid().value().ok_or("Ship GUID")?,
                name: Name::resolve(row.name().value(), |id| snapshot.public_name(id)),
                manufacturer: row.manufacturer_guid().value().copied(),
                tags: row.attachment_tags().value().copied().map(str::to_owned),
                class: row.class_name().value().map(|class| (*class).to_owned()),
                playability: row.playability().value().copied(),
                cargo: row.cargo_scu().value().copied(),
                complete: row.cargo_scu_complete(),
                issues: row.cargo_grids_with_issue().value().copied(),
            };
            assert!(
                ships.insert(*index, ship).is_none(),
                "duplicate Ship Record {index}"
            );
        }
        Ok((ships, serde_json::to_value(slugs)?))
    })?
}

fn compare_makers(parsed: &ParsedCatalogQueries<'_>, makers: &[Maker]) -> Check {
    parsed.with_manufacturers(ALL, None, |snapshot| {
        assert_eq!(makers.len(), snapshot.rows.len(), "manufacturer count");
        for (maker, row) in makers.iter().zip(&snapshot.rows) {
            let index = maker.index;
            assert_eq!(
                Some(&index),
                row.source().record_index().value(),
                "manufacturer order"
            );
            assert_eq!(
                Some(&maker.guid),
                row.source().guid().value(),
                "manufacturer GUID at {index}"
            );
            assert_eq!(
                maker.name,
                Name::resolve(
                    row.localization()
                        .value()
                        .and_then(|loc| loc.name().value()),
                    |id| snapshot.public_name(id)
                ),
                "manufacturer name at {index}"
            );
        }
    })?;
    Ok(())
}

fn compare_ships(
    parsed: &ParsedCatalogQueries<'_>,
    ships: &BTreeMap<u32, Ship>,
    entry: &DataForgeEntry,
) -> Check {
    let forge = entry.open()?;
    parsed.with_ship_sources(ALL, None, |snapshot| -> Check {
        assert_eq!(ships.len(), snapshot.rows().len(), "Ship count");
        for row in snapshot.rows() {
            let index = row.source().record_index().value().ok_or("source index")?;
            let ship = ships.get(index).ok_or("missing compact Ship")?;
            assert_eq!(
                Some(&ship.guid),
                row.source().guid().value(),
                "GUID at {index}"
            );
            assert_eq!(
                ship.name,
                Name::resolve(row.name().value(), |id| snapshot.public_name(id)),
                "name at {index}"
            );
            let maker = match row.vehicle_manufacturer().manufacturer().value() {
                Some(ShipManufacturerValue::Record(link)) => link.guid().value().copied(),
                _ => None,
            };
            assert_eq!(ship.manufacturer, maker, "manufacturer at {index}");
            let record = forge.record(*index).ok_or("missing Ship Record")?;
            assert_eq!(
                ship.tags.as_deref(),
                equipment_values::attachment_tags(&record.tree()?),
                "attachment tags at {index}"
            );
            assert_eq!(
                ship.class.as_deref(),
                row.source().class_name().value().copied(),
                "class at {index}"
            );
            assert_eq!(
                ship.playability.as_ref(),
                row.playability().value(),
                "playability at {index}"
            );
            assert_eq!(
                ship.cargo.as_ref(),
                row.cargo().scu().value(),
                "SCU at {index}"
            );
            assert_eq!(
                ship.complete,
                row.cargo().scu_complete(),
                "cargo coverage at {index}"
            );
            assert_eq!(
                ship.issues.as_ref(),
                row.cargo().grids_with_issue().value(),
                "grid issues at {index}"
            );
        }
        Ok(())
    })??;
    Ok(())
}

fn compare_parts(parsed: &ParsedCatalogQueries<'_>, parts: &mut BTreeMap<u32, Part>) -> Check {
    let existing = parsed.visit_item_definitions(
        ItemDefinitionSelection::Records(ALL),
        None,
        |index, snapshot| -> Check {
            let part = parts.remove(&index).ok_or("missing part")?;
            assert_eq!(part, Part::full(snapshot, index)?, "part at {index}");
            Ok(())
        },
    )?;
    assert_eq!(
        existing.missing_record_indices(),
        [] as [u32; 0],
        "unmatched definition selection"
    );
    assert!(parts.is_empty(), "parts without corresponding definitions");
    Ok(())
}
