// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::Instant;

use p4kx_export::catalog_queries::CatalogRecordCoverage;
use p4kx_extraction::CancelToken;

use super::{Digest, Plan, Routes, TestResult, receipt};

#[test]
fn compact_receipt_checks_record_identity_and_exclusions() -> TestResult {
    let mut coverage = CatalogRecordCoverage::default();
    coverage.incomplete_fields.push(12);
    let initial = super::snapshot_digest(&coverage)?.finish()?;
    coverage.incomplete_fields = vec![37];
    let other = super::snapshot_digest(&coverage)?.finish()?;
    assert_ne!(initial, other, "different incomplete Records");
    coverage.skipped_leftovers = 1;
    assert_ne!(
        other,
        super::snapshot_digest(&coverage)?.finish()?,
        "excluded Records"
    );
    Ok(())
}

fn group(name: &'static str) -> TestResult<Routes> {
    let mut routes = Routes::default();
    routes.record(name, 1, Digest::default(), Instant::now())?;
    Ok(routes)
}

#[test]
fn compact_plans_preserve_order_and_keep_the_last_success() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let path = scratch.path().join("receipt");
    let mut reference = None;
    for plan in [Plan::Serial, Plan::Staged, Plan::Overlap] {
        let token = CancelToken::default();
        let collect = || {
            plan.run(
                || group("index"),
                || group("contracts"),
                || group("slots"),
                || group("extras"),
            )
        };
        let digest = super::publish(
            &path,
            reference.as_deref(),
            &token,
            Digest::default(),
            collect,
        )?;
        let saved = reference.get_or_insert(digest);
        let failure = super::publish(&path, None, &token, Digest::default(), || {
            plan.run(
                || group("index"),
                || Err("failed contract read".into()),
                || group("slots"),
                || group("extras"),
            )
        });
        assert!(
            matches!(failure, Err(error) if error.to_string() == "failed contract read"),
            "{plan:?} propagates failure"
        );
        receipt::verify_cache(&path, saved)?;
        assert!(
            super::publish(&path, Some("mismatch"), &token, Digest::default(), collect).is_err(),
            "{plan:?} rejects a different serial receipt"
        );
        receipt::verify_cache(&path, saved)?;
        let cancelled = super::publish(&path, None, &token, Digest::default(), || {
            plan.run(
                || group("index"),
                || group("contracts"),
                || {
                    token.cancel();
                    group("partial")
                },
                || group("extras"),
            )
        });
        assert!(cancelled.is_err(), "{plan:?} cancels during the read");
        receipt::verify_cache(&path, saved)?;
    }
    Ok(())
}
