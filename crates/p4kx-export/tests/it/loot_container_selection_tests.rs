// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::Filter;
use p4kx_export::catalog_queries::loot::{
    self, LootAncestorSelection, LootContainerQuery, LootContainerSnapshot, LootContainerStatus,
};
use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_extraction::SourceValueState;
use p4kx_testkit::{ArchiveBuilder, TestEntry, TestRecord, TestValue};

use super::super::ENTITY_DOCUMENT;
use super::{
    ALIAS_TARGET, CONFIG, LITERAL, MARKER, PLANET, REACHED, ROOT, assert_occurrence, branch,
    entry_index, parent_records, root_entry, source, target, with_parent_records,
};
use crate::health_origin_fixture::{Fixture, TestResult};
use crate::sdk_fixture_catalogs::assert_marker_inventory;

#[test]
fn one_broken_target_is_one_failed_directory_read() -> TestResult {
    let fixture = source(
        [super::super::field_origin::main_system(LITERAL)],
        [TestEntry::stored(ALIAS_TARGET, b"broken")],
    )?;
    let session = CatalogQuerySession::open(
        &fixture.archive,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let query = LootContainerQuery::new(
        entry_index(&fixture, ROOT)?,
        CONFIG.parse()?,
        ALIAS_TARGET,
        LootAncestorSelection::WithoutResolvedObject,
    );
    let selected = parsed.values_only().read_loot_container(query, None)?;
    let all = parsed
        .values_only()
        .read_loot_containers(query.placement_budget, None)?;
    assert_eq!(
        selected.issues.failed_entries, all.issues.failed_entries,
        "one physical failure history"
    );
    let target_index = usize::try_from(entry_index(&fixture, ALIAS_TARGET)?)?;
    assert_eq!(
        selected
            .issues
            .failed_entries
            .iter()
            .filter(|failure| failure.entry_index == Some(target_index))
            .count(),
        1,
        "the link walk and tag count share a single target read"
    );
    Ok(())
}

#[test]
fn null_parent_selects_the_original_document_below_the_seed() -> TestResult {
    const AUTHOR: &str = "Data/ObjectContainers/PU/Synthetic/Author.socpak";
    let root = root_entry(&format!(
        r#"<Child name="{REACHED}" external="1" pos="1,0,0"/>"#
    ));
    let seed = ArchiveBuilder::v2()
        .entry(TestEntry::stored(
            "reached.xml",
            r#"<ObjectContainer version="14"/>"#,
        ))
        .entry(TestEntry::stored(
            ENTITY_DOCUMENT,
            format!(r#"<Entity objectContainer="{AUTHOR}"/>"#),
        ));
    let author = ArchiveBuilder::v2().entry(TestEntry::stored(
        ENTITY_DOCUMENT,
        format!(r#"<Entity objectContainer="{LITERAL}" multiConfigRef="{CONFIG}"/>"#),
    ));
    let fixture = source(
        [root],
        [
            TestEntry::stored(REACHED, seed.build()),
            TestEntry::stored(AUTHOR, author.build()),
            target(),
        ],
    )?;
    let selected = select(&fixture, LootAncestorSelection::WithoutResolvedObject, None)?;
    assert_eq!(
        selected.status,
        LootContainerStatus::Found,
        "a proven null parent is selectable"
    );
    assert!(
        selected.requested_aliases.is_empty(),
        "the null key requests no Record"
    );
    let row = selected
        .row
        .ok_or("the placement without a Starmap parent")?;
    assert_eq!(
        row.starmap_object_guid.state(),
        SourceValueState::Absent,
        "no ancestor was authored"
    );
    let occurrence = selected.occurrence.ok_or("the nested physical author")?;
    assert_occurrence(&fixture, occurrence, AUTHOR, 0)
}

#[test]
fn duplicate_admitted_parents_are_ambiguous_until_the_scope_excludes_one() -> TestResult {
    let fixture = with_alias("libs/foundry/records/starmap/pu/system/other/alias.xml")?;
    for index in [0, 3] {
        let selected = select(&fixture, LootAncestorSelection::RecordIndex(index), None)?;
        assert_eq!(
            selected.status,
            LootContainerStatus::Ambiguous,
            "neither admitted alias wins"
        );
        assert_eq!(
            selected.requested_aliases,
            [0, 3],
            "both original Record indices compete"
        );
        assert!(
            selected.row.is_none() && selected.occurrence.is_none(),
            "ambiguity publishes no owner"
        );
    }
    let filter = Filter::new("*/synthetic/*");
    assert_only_planet(&fixture, Some(&filter))
}

#[test]
fn a_guid_duplicate_outside_the_starmap_paths_never_competes() -> TestResult {
    let fixture = with_alias("libs/foundry/records/other/alias.xml")?;
    assert_only_planet(&fixture, None)
}

fn assert_only_planet(fixture: &Fixture, filter: Option<&Filter>) -> TestResult {
    let selected = select(fixture, LootAncestorSelection::RecordIndex(0), filter)?;
    assert_eq!(
        selected.status,
        LootContainerStatus::Found,
        "only the admitted planet owns the row"
    );
    assert_eq!(
        selected.requested_aliases,
        [0],
        "excluded aliases cannot create ambiguity"
    );
    assert!(
        selected.row.is_some() && selected.occurrence.is_some(),
        "the admitted owner retains its placement"
    );
    let excluded = select(fixture, LootAncestorSelection::RecordIndex(3), filter)?;
    assert_eq!(
        excluded.status,
        LootContainerStatus::NotFound,
        "the excluded Record cannot select the planet by GUID"
    );
    assert!(
        excluded.requested_aliases.is_empty(),
        "an excluded request stops before alias selection"
    );
    assert!(
        excluded.row.is_none() && excluded.occurrence.is_none(),
        "no placement belongs to the excluded Record"
    );
    Ok(())
}

fn with_alias(path: &str) -> TestResult<Fixture> {
    let alias = TestRecord::new(PLANET, "StarMapObject", "StarMapObject.Alias", path)
        .value("description", TestValue::text("@Alias"));
    with_parent_records(
        &branch(PLANET, MARKER, "1", true),
        &parent_records().record(alias),
        [],
    )
}

pub(super) fn select(
    fixture: &Fixture,
    ancestor: LootAncestorSelection,
    filter: Option<&Filter>,
) -> TestResult<LootContainerSnapshot> {
    let mut query = LootContainerQuery::new(
        entry_index(fixture, ROOT)?,
        CONFIG.parse()?,
        ALIAS_TARGET,
        ancestor,
    );
    query.catalog_filter = filter;
    let selected = loot::read_loot_container(&fixture.archive, query, None)?;
    assert_marker_inventory(&selected.source_inventory);
    let session = CatalogQuerySession::open(
        &fixture.archive,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let values = session
        .parsed(None)?
        .values_only()
        .read_loot_container(query, None)?;
    crate::sdk_marker_values::check(selected.row.as_slice(), values.row.as_slice())?;
    assert_eq!(
        values.occurrence, selected.occurrence,
        "same physical winner"
    );
    assert_eq!(
        values.requested_aliases, selected.requested_aliases,
        "same admitted aliases"
    );
    assert_eq!(
        values.ambiguous_ancestor,
        selected.status == LootContainerStatus::Ambiguous,
        "competing owners"
    );
    Ok(selected)
}
