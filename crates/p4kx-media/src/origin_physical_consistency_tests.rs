// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{ArchiveBuilder, TestContainer, TestEntry};
use serde_json::Value;

use super::consistency_mutation as changes;
use super::mutation::{Snapshot, Target};
use super::support::{Fixture, Scene, TestResult};
use crate::MediaError;
use crate::origin_inventory_wire::Encryption;

const PHYSICAL: &str = "captured source-use encryption contradicts physical source evidence";
const DECLARATIONS: &str = "stored source encryption contradicts available directory declarations";
const BYTES: &str = "raw declaration word disagrees with available raw bytes";
const DECLARATION: &str = "/declarations/value/0/value";
const LOCAL_FLAGS: &str = "local ZIP flags contradict the nested entry description";

fn nested_zip() -> Result<Fixture, Box<dyn std::error::Error>> {
    let bytes = TestContainer::new()
        .entry(TestEntry::stored("leaf.ext", b"original synthetic bytes"))
        .build();
    Fixture::from_builder(&ArchiveBuilder::new().entry(TestEntry::stored("outer.socpak", bytes)))
}

#[test]
fn nested_zip_requires_the_local_flags_fact_for_clear_storage_without_declarations() -> TestResult {
    for unknown in [false, true] {
        let mut fixture = nested_zip()?;
        let mut snapshot = checked(&fixture)?;
        let leaf = snapshot.source(Target::Leaf)?;
        assert_eq!(
            leaf.pointer("/zipLocalFlagsOffset/value")
                .and_then(Value::as_str),
            Some("6")
        );
        snapshot
            .sources
            .iter_mut()
            .find(|row| row.get("zipLocalFlagsOffset").is_some())
            .and_then(Value::as_object_mut)
            .and_then(|row| row.remove("zipLocalFlagsOffset"))
            .ok_or("local ZIP observation")?;
        if unknown {
            changes::relabel_stored(&mut snapshot, Encryption::Unknown)?;
            snapshot.publish_forgery(&mut fixture)?;
            assert!(fixture.reuse()?.is_some());
        } else {
            reject(&mut fixture, &mut snapshot, DECLARATIONS)?;
        }
    }
    Ok(())
}

#[test]
fn local_zip_flags_must_agree_with_the_complete_nested_header_pair() -> TestResult {
    for (pointer, value) in [
        ("/zipFlags/value", Value::from(1)),
        ("/recordFormat", Value::from("p4kV2")),
        ("/zipLocalFlagsOffset/value", Value::from("0")),
        ("/zipLocalFlagsOffset/value", Value::from("4294967296")),
        ("/zipLocalFlagsOffset/sourceSetComplete", Value::from(false)),
        ("/storedEncryption", Value::from("unknown")),
        ("/ancestors", Value::Array(Vec::new())),
    ] {
        let mut fixture = nested_zip()?;
        let mut snapshot = checked(&fixture)?;
        changes::replace(&mut snapshot, pointer, value)?;
        reject(&mut fixture, &mut snapshot, LOCAL_FLAGS)?;
    }
    Ok(())
}

#[test]
fn local_zip_evidence_cannot_replace_an_inner_cig_declaration() -> TestResult {
    let mut fixture = Fixture::new(Scene::EncryptedAncestor)?;
    let mut snapshot = checked(&fixture)?;
    let leaf = snapshot
        .sources
        .iter_mut()
        .find(|row| row.pointer("/path/value").and_then(Value::as_str) == Some("leaf.ext"))
        .and_then(Value::as_object_mut)
        .ok_or("nested entry with a CIG declaration")?;
    let mut local = leaf.get("zipFlags").ok_or("central ZIP flags")?.clone();
    *local.get_mut("value").ok_or("ZIP flag value")? = Value::from("6");
    assert!(leaf.insert("zipLocalFlagsOffset".into(), local).is_none());
    reject(&mut fixture, &mut snapshot, LOCAL_FLAGS)
}

#[test]
fn local_zip_evidence_requires_the_original_metadata_reference() -> TestResult {
    for field in ["zipFlags", "declarations", "zipLocalFlagsOffset"] {
        let mut fixture = nested_zip()?;
        let mut snapshot = checked(&fixture)?;
        let path = snapshot
            .source(Target::Leaf)?
            .pointer("/path/sourceUsesRefs")
            .ok_or("path metadata uses")?
            .clone();
        changes::replace(&mut snapshot, &format!("/{field}/sourceUsesRefs"), path)?;
        reject(
            &mut fixture,
            &mut snapshot,
            "ZIP header facts lack their original metadata uses",
        )?;
    }
    Ok(())
}

#[test]
fn available_encrypted_raw_declarations_prevent_relabelling_stored_state_and_uses() -> TestResult {
    for state in [Encryption::Unencrypted, Encryption::Unknown] {
        let mut fixture = Fixture::new(Scene::EncryptedLeaf)?;
        let mut snapshot = checked(&fixture)?;
        changes::relabel_stored(&mut snapshot, state)?;
        reject(&mut fixture, &mut snapshot, DECLARATIONS)?;
    }
    Ok(())
}

#[test]
fn available_plain_raw_declarations_prevent_invented_encrypted_or_unknown_states() -> TestResult {
    for state in [Encryption::Encrypted, Encryption::Unknown] {
        let mut fixture = Fixture::new(Scene::Plain)?;
        let mut snapshot = checked(&fixture)?;
        changes::relabel_stored(&mut snapshot, state)?;
        reject(&mut fixture, &mut snapshot, DECLARATIONS)?;
    }
    Ok(())
}

#[test]
fn raw_word_and_zero_one_or_two_available_bytes_cannot_disagree() -> TestResult {
    for bytes in [vec![], vec![1], vec![0, 0], vec![1, 0, 0]] {
        let mut fixture = Fixture::new(Scene::EncryptedLeaf)?;
        let mut snapshot = checked(&fixture)?;
        changes::replace(
            &mut snapshot,
            &format!("{DECLARATION}/rawBytes/value"),
            serde_json::to_value(bytes)?,
        )?;
        reject(&mut fixture, &mut snapshot, BYTES)?;
    }
    let mut fixture = Fixture::new(Scene::EncryptedLeaf)?;
    let mut snapshot = checked(&fixture)?;
    changes::replace(
        &mut snapshot,
        &format!("{DECLARATION}/rawWord/value"),
        Value::from(0),
    )?;
    reject(&mut fixture, &mut snapshot, BYTES)
}

#[test]
fn zip_flags_record_format_and_declaration_shape_constrain_the_same_stored_fact() -> TestResult {
    for (pointer, value) in [
        ("/zipFlags/value", Value::from(1)),
        ("/zipFlags/value", Value::from(64)),
        ("/recordFormat", Value::String("unknown".into())),
        (
            "/declarations/value/0/value/kind",
            Value::String("unknown".into()),
        ),
        (
            "/declarations/value/0/value/kind",
            Value::String("p4kV2Field".into()),
        ),
        (
            "/declarations/value/0/value/declaredBlockLength/value",
            Value::from(5),
        ),
    ] {
        let mut fixture = Fixture::new(Scene::Plain)?;
        let mut snapshot = checked(&fixture)?;
        changes::replace(&mut snapshot, pointer, value)?;
        reject(&mut fixture, &mut snapshot, DECLARATIONS)?;
    }
    Ok(())
}

#[test]
fn supported_unknown_declarations_cannot_be_relabelled_definite() -> TestResult {
    for builder in unknown_builders() {
        for state in [Encryption::Encrypted, Encryption::Unencrypted] {
            let mut fixture = Fixture::from_builder(&builder)?;
            let mut snapshot = checked(&fixture)?;
            let source = snapshot.source(Target::Leaf)?;
            assert_eq!(
                source.get("storedEncryption").and_then(Value::as_str),
                Some("unknown"),
                "malformed, unsupported or conflicting actual declarations remain unknown"
            );
            changes::relabel_stored(&mut snapshot, state)?;
            reject(&mut fixture, &mut snapshot, DECLARATIONS)?;
        }
    }
    Ok(())
}

#[test]
fn transitive_encrypted_grandparents_survive_a_cropped_leaf_ancestor_list() -> TestResult {
    for scene in [
        Scene::EncryptedGrandparent,
        Scene::EncryptedOuterUnknownAncestor,
    ] {
        for forged in [Encryption::Unencrypted, Encryption::Unknown] {
            let mut fixture = Fixture::new(scene)?;
            let mut snapshot = checked(&fixture)?;
            changes::crop_outer(&mut snapshot, Encryption::Encrypted, forged)?;
            reject(&mut fixture, &mut snapshot, PHYSICAL)?;
        }
    }
    Ok(())
}

#[test]
fn transitive_unknown_grandparents_cannot_be_cropped_into_complete_plain_evidence() -> TestResult {
    let mut fixture = Fixture::new(Scene::UnknownGrandparent)?;
    let mut snapshot = checked(&fixture)?;
    changes::crop_outer(&mut snapshot, Encryption::Unknown, Encryption::Unencrypted)?;
    reject(&mut fixture, &mut snapshot, PHYSICAL)
}

#[test]
fn canonical_plain_encrypted_and_unknown_directory_facts_remain_reusable() -> TestResult {
    let mut builders = unknown_builders();
    builders.extend([
        ArchiveBuilder::new().entry(TestEntry::stored("leaf.ext", b"original synthetic bytes")),
        ArchiveBuilder::v2().entry(TestEntry::stored("leaf.ext", b"original synthetic bytes")),
        ArchiveBuilder::v2()
            .entry(TestEntry::zstd("leaf.ext", b"original synthetic bytes").encrypted()),
    ]);
    for builder in builders {
        let fixture = Fixture::from_builder(&builder)?;
        let _snapshot = checked(&fixture)?;
    }
    Ok(())
}

#[test]
fn unavailable_optional_full_details_preserve_known_encrypted_minimal_evidence() -> TestResult {
    for minimal in [false, true] {
        let mut fixture = Fixture::new(Scene::EncryptedLeaf)?;
        let mut snapshot = checked(&fixture)?;
        if minimal {
            changes::minimal(&mut snapshot)?;
        } else {
            changes::fact(&mut snapshot, "/declarations", None)?;
            *snapshot
                .sources
                .iter_mut()
                .find(|source| {
                    source.pointer("/path/value").and_then(Value::as_str) == Some("leaf.ext")
                })
                .and_then(|source| source.pointer_mut("/declarations/state"))
                .ok_or("the original declarations fact state")? =
                Value::String("unreadable".into());
        }
        snapshot.publish_forgery(&mut fixture)?;
        assert!(
            fixture.reuse()?.is_some(),
            "absence of optional details cannot erase known original proof"
        );
    }
    Ok(())
}

fn unknown_builders() -> Vec<ArchiveBuilder> {
    [
        TestEntry::zstd("leaf.ext", b"original synthetic bytes")
            .encrypted()
            .with_encryption_field(7),
        TestEntry::zstd("leaf.ext", b"original synthetic bytes")
            .encrypted()
            .with_encryption_block(Vec::new()),
        TestEntry::zstd("leaf.ext", b"original synthetic bytes")
            .encrypted()
            .with_encryption_block(vec![1]),
        TestEntry::zstd("leaf.ext", b"original synthetic bytes")
            .encrypted()
            .with_encryption_field(0)
            .with_empty_encryption_blocks(1),
        TestEntry::zstd("leaf.ext", b"original synthetic bytes")
            .encrypted()
            .with_empty_encryption_blocks(1),
    ]
    .into_iter()
    .map(|entry| ArchiveBuilder::new().entry(entry))
    .collect()
}

fn checked(fixture: &Fixture) -> Result<Snapshot, Box<dyn std::error::Error>> {
    assert!(
        fixture.reuse()?.is_some(),
        "the genuine producer generation is a reusable positive control"
    );
    Snapshot::load(fixture)
}

fn reject(fixture: &mut Fixture, snapshot: &mut Snapshot, expected: &str) -> TestResult {
    snapshot.publish_forgery(fixture)?;
    let outcome = fixture.reuse();
    assert!(
        matches!(&outcome, Err(MediaError::Destination(detail)) if detail == expected),
        "fully rebound generation must fail the intended {expected} consistency check"
    );
    Ok(())
}
