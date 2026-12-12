// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::SourceEncryption::{self, Encrypted, Unencrypted};
use p4kx_testkit::{ArchiveBuilder, TestEntry};

use super::{CONFIG, OWNER, TARGET, TYPE, TestResult};
use crate::catalog_queries::loot::{self, HarvestPlacementLink as Link, HarvestPlacements};

fn descriptor(owners: &[&str]) -> Result<TestEntry, std::fmt::Error> {
    use std::fmt::Write as _;

    let mut xml = String::from("<ObjectContainer><ChildObjectContainers>");
    for owner in owners {
        write!(
            xml,
            r#"<Child class="HarvestableStreamableObjectContainer" guid="{owner}" name="{TARGET}"/>"#
        )?;
    }
    xml.push_str("</ChildObjectContainers></ObjectContainer>");
    Ok(TestEntry::stored("cave.xml", xml))
}

fn database() -> TestEntry {
    TestEntry::stored("Data/Game2.dcb", super::database(TYPE).build())
}

fn read(
    descriptor: TestEntry,
    entities: impl IntoIterator<Item = TestEntry>,
    database: TestEntry,
) -> Result<HarvestPlacements, Box<dyn Error>> {
    let container = entities.into_iter().fold(
        ArchiveBuilder::new().entry(descriptor),
        ArchiveBuilder::entry,
    );
    let root = ArchiveBuilder::new()
        .entry(TestEntry::stored(
            "Data/ObjectContainers/cave.socpak",
            container.build(),
        ))
        .entry(TestEntry::stored(TARGET, b"unopened").encrypted())
        .entry(database);
    let (_folder, archive) = super::archive(&root)?;
    Ok(loot::read_harvest_placements(&archive, 0, None)?)
}

fn config_marker(
    result: &HarvestPlacements,
    index: usize,
) -> Result<SourceEncryption, Box<dyn Error>> {
    let entity = result.entities.get(&index).ok_or("candidate document")?;
    let [config] = entity.configs.as_slice() else {
        return Err("expected one configuration".into());
    };
    Ok(config.records_encryption)
}

#[test]
fn owner_and_record_markers_stop_at_the_last_consulted_selector() -> TestResult {
    for (path, guid, link, link_marker, record_marker) in [
        (
            TARGET,
            CONFIG,
            Link::Resolved { record_index: 0 },
            Encrypted,
            Encrypted,
        ),
        (TARGET, OWNER, Link::MissingRecord, Encrypted, Encrypted),
        (
            TARGET,
            "invalid",
            Link::InvalidConfig,
            Unencrypted,
            Unencrypted,
        ),
        (
            "absent.socpak",
            CONFIG,
            Link::MissingContainer,
            Unencrypted,
            Encrypted,
        ),
    ] {
        let result = read(
            descriptor(&[OWNER])?,
            [TestEntry::stored(
                "entdata/a.entxml",
                super::entity(path, guid),
            )],
            database().encrypted(),
        )?;
        let [matched] = result.placements.as_slice() else {
            return Err("expected one owner selection".into());
        };
        assert_eq!(
            matched.entity_indices_encryption, Unencrypted,
            "owner matches exclude the Record directory"
        );
        assert_eq!(
            (matched.link, matched.link_encryption),
            (link, link_marker),
            "link stops at the selected step for {path} and {guid}"
        );
        assert_eq!(
            config_marker(&result, 1)?,
            record_marker,
            "candidate Records follow the selector even if the link stops earlier"
        );
    }
    Ok(())
}

fn protected_entity() -> TestEntry {
    TestEntry::stored("entdata/b.entxml", super::entity(TARGET, CONFIG)).encrypted()
}

#[test]
fn invalid_and_missing_owners_exclude_unconsulted_records() -> TestResult {
    let result = read(
        descriptor(&["invalid", CONFIG])?,
        [protected_entity()],
        database().encrypted(),
    )?;
    let [invalid, missing] = result.placements.as_slice() else {
        return Err("expected two unresolved owners".into());
    };
    assert_eq!(
        (invalid.link, invalid.link_encryption),
        (Link::InvalidOwner, Unencrypted),
        "invalid owner consumes only the descriptor"
    );
    assert_eq!(
        (missing.link, missing.link_encryption),
        (Link::MissingEntity, Unencrypted),
        "no matching entity consumes no Record directory"
    );
    assert_eq!(
        missing.entity_indices_encryption, Unencrypted,
        "unrelated entity is excluded"
    );
    Ok(())
}

#[test]
fn encrypted_entity_marks_the_resolved_link() -> TestResult {
    let result = read(descriptor(&[OWNER])?, [protected_entity()], database())?;
    let [matched] = result.placements.as_slice() else {
        return Err("expected one matched owner".into());
    };
    assert_eq!(
        matched.link,
        Link::Resolved { record_index: 0 },
        "the encrypted entity resolves"
    );
    assert_eq!(
        matched.entity_indices_encryption, Encrypted,
        "matching candidate contributes"
    );
    assert_eq!(
        matched.link_encryption, Encrypted,
        "resolved link inherits entity encryption"
    );
    Ok(())
}

#[test]
fn mixed_candidates_keep_each_entity_marker() -> TestResult {
    let clear = TestEntry::stored("entdata/a.entxml", super::entity(TARGET, CONFIG));
    let result = read(
        descriptor(&[OWNER])?,
        [clear, protected_entity()],
        database(),
    )?;
    let [mixed] = result.placements.as_slice() else {
        return Err("expected one placement".into());
    };
    assert_eq!(mixed.link, Link::AmbiguousOwner, "both entities match");
    assert_eq!(
        mixed.entity_indices_encryption, Encrypted,
        "the complete list includes encrypted evidence"
    );
    assert_eq!(
        mixed.link_encryption, Encrypted,
        "both matches establish ambiguity"
    );
    assert_eq!(
        mixed.entity_indices,
        [1, 2],
        "physical candidates remain addressable"
    );
    for (index, expected) in [(1, Unencrypted), (2, Encrypted)] {
        let entity = result.entities.get(&index).ok_or("candidate document")?;
        assert_eq!(
            result.descriptor_encryption.combine(entity.encryption),
            expected,
            "each candidate retains its own marker"
        );
        assert_eq!(
            config_marker(&result, index)?,
            expected,
            "the Record lookup uses its own declaring entity"
        );
    }
    Ok(())
}

#[test]
fn descriptor_ambiguity_stops_before_entity_selection() -> TestResult {
    let entity = TestEntry::stored("entdata/a.entxml", super::entity(TARGET, CONFIG)).encrypted();
    let result = read(descriptor(&[OWNER, OWNER])?, [entity], database())?;
    assert_eq!(result.placements.len(), 2, "duplicate descriptor owners");
    for placement in result.placements {
        assert_eq!(
            placement.entity_indices_encryption, Encrypted,
            "ambiguity starts in the descriptor"
        );
        assert_eq!(
            placement.link,
            Link::AmbiguousOwner,
            "the matched document is still returned"
        );
        assert_eq!(
            placement.link_encryption, Unencrypted,
            "the link stops before the document"
        );
    }
    Ok(())
}

#[test]
fn descriptor_marker_applies_to_links_but_not_standalone_entity_records() -> TestResult {
    let entity = TestEntry::stored("entdata/a.entxml", super::entity(TARGET, CONFIG));
    let result = read(descriptor(&[OWNER])?.encrypted(), [entity], database())?;
    let [placement] = result.placements.as_slice() else {
        return Err("expected one placement".into());
    };
    assert_eq!(
        placement.link,
        Link::Resolved { record_index: 0 },
        "unique target"
    );
    assert_eq!(
        placement.entity_indices_encryption, Encrypted,
        "descriptor contributes to selection"
    );
    assert_eq!(
        placement.link_encryption, Encrypted,
        "descriptor contributes to resolution"
    );
    assert_eq!(
        config_marker(&result, 1)?,
        Unencrypted,
        "standalone entity has no descriptor dependency"
    );
    Ok(())
}
