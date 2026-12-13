// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::QueryBuild;
use p4kx_extraction::{Build, Checksum};
use serde::Serialize;
use sha2::{Digest as _, Sha256};

use super::expectation::ExpectedLocations;
use super::{Occurrence, TestResult};

pub(super) fn exact(
    build: Option<&Build>,
    key: &Occurrence,
    coverage: &impl Serialize,
) -> TestResult<String> {
    bound(build, b"complete-empty-exact-location\0", &(key, coverage))
}

pub(super) fn all(
    build: Option<&Build>,
    expected: &ExpectedLocations,
    ordered_tables: &str,
) -> TestResult<String> {
    bound(
        build,
        b"complete-empty-locations\0",
        &(expected, ordered_tables),
    )
}

fn bound(build: Option<&Build>, domain: &[u8], evidence: &impl Serialize) -> TestResult<String> {
    let identity = QueryBuild::from(build.ok_or("missing location Build")?);
    if [
        identity.branch,
        identity.version,
        identity.change_number,
        identity.build_id,
    ]
    .iter()
    .any(|part| part.trim().is_empty())
    {
        return Err("incomplete location Build".into());
    }
    let mut digest = Sha256::new();
    digest.update(domain);
    digest.update(serde_json::to_vec(&(identity, evidence))?);
    Ok(Checksum::Sha256(digest.finalize().into()).hex())
}

fn fixture_build(id: &str) -> TestResult<Build> {
    let folder = tempfile::tempdir()?;
    p4kx_testkit::write_build_manifest(folder.path(), "test", "1.0", "42", id)?;
    Build::read_from(folder.path())?.ok_or_else(|| "missing fixture Build".into())
}

fn occurrence() -> Occurrence {
    Occurrence {
        root_entry_index: 7,
        child_node_indices: vec![2],
        external_child_step_indices: Vec::new(),
    }
}

#[test]
fn both_claims_require_the_same_complete_manifest() -> TestResult {
    let key = occurrence();
    let roots = ExpectedLocations::Empty([(7, 0)].into());
    let first = fixture_build("first")?;
    let second = fixture_build("second")?;
    assert_ne!(
        all(Some(&first), &roots, "rows")?,
        all(Some(&second), &roots, "rows")?,
        "different build IDs with the same change number"
    );
    assert_ne!(
        exact(Some(&first), &key, &1)?,
        exact(Some(&second), &key, &1)?,
        "same occurrence in different builds"
    );
    let blank = fixture_build(" ")?;
    for invalid in [None, Some(&blank)] {
        assert!(exact(invalid, &key, &1).is_err(), "invalid exact Build");
        assert!(all(invalid, &roots, "rows").is_err(), "invalid full Build");
    }
    Ok(())
}

#[test]
fn exact_claim_binds_external_steps_and_measured_coverage() -> TestResult {
    let build = fixture_build("one")?;
    let mut key = occurrence();
    let coverage = serde_json::json!({"attemptedDescriptors": 1});
    let more = serde_json::json!({"attemptedDescriptors": 2});
    let expected = exact(Some(&build), &key, &coverage)?;
    assert_ne!(
        expected,
        exact(Some(&build), &key, &more)?,
        "different coverage"
    );
    key.external_child_step_indices.push(0);
    assert_ne!(
        expected,
        exact(Some(&build), &key, &coverage)?,
        "same ordinals across different external document steps"
    );
    Ok(())
}
