// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::Archive;
use p4kx_media::{ExportOptions, MediaKind};
use p4kx_testkit::{ArchiveBuilder, TestEntry};
use serde_json::Value;

use super::support::{self, TestResult};

const STREAM: &str = "animation-definition.jsonl";

#[test]
fn loose_aim_links_resolve_named_and_recursive_registrations() -> TestResult {
    const AIM: &str = "Data/Animations/Actor/poses/one.aim";
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    let params = br##"<Params><AnimationList>
      <Animation name="#FilePath" path="Animations/Actor"/>
      <Animation name="pose" path="poses/one.aim"/>
      <Animation name="*" path="*/*.aim"/>
    </AnimationList></Params>"##;
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Objects/fixture.chrparams", params))
        .entry(TestEntry::stored(AIM, b"pose"))
        .entry(TestEntry::stored(
            "Data/Animations/Actor/poses/one.caf",
            b"decoy",
        ))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let out = folder.path().join("out");
    let options = ExportOptions {
        kinds: vec![MediaKind::AnimationDefinition],
        ..ExportOptions::default()
    };
    let index = support::published(p4kx_media::export(&archive, &out, &options)?)?;
    let rows = support::records(&out, &index, STREAM)?;
    let validator = jsonschema::validator_for(&p4kx_media::builtin_record_schema()?)?;
    for row in &rows {
        validator
            .validate(&serde_json::to_value(row)?)
            .map_err(|error| error.to_string())?;
    }
    let named = rows
        .iter()
        .find(|row| row.subresource.namespace == "animation-definition-named-aim")
        .ok_or("named AIM")?;
    assert_eq!(
        named
            .data
            .pointer("/payload/archive_path")
            .and_then(Value::as_str),
        Some(AIM)
    );
    let mut candidates = rows
        .iter()
        .filter(|row| row.subresource.namespace == "animation-definition-wildcard-candidate");
    let candidate = candidates.next().ok_or("recursive AIM")?;
    assert_eq!(
        candidate
            .data
            .pointer("/payload/family")
            .and_then(Value::as_str),
        Some("aim")
    );
    assert!(
        candidates.next().is_none(),
        "a same-stem CAF is a different clip"
    );
    Ok(())
}
