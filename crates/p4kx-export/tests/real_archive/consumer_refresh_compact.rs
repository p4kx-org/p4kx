// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::env;
use std::num::NonZeroUsize;
use std::path::Path;
use std::time::Instant;

use p4kx_export::catalog_queries::contract_locations::ContractLocationBatch;
use p4kx_export::catalog_queries::equipment::{ItemDefinitionSelection, LoadoutOwnerSelection};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, ReputationSelection,
};
use p4kx_extraction::{Archive, ArchiveWatch, CancelToken, Language};

use super::super::{checkpoint, scratch_directory};
use super::{
    ALL, Digest, ReadScope, Routes, Schedule, TestResult, equipment, mining, mission_locations,
    ranks, receipt, require_english,
};
use crate::real_archive_verification::print_line;

const WINDOW: usize = 32;

#[derive(Clone, Copy, Debug)]
enum Plan {
    Serial,
    Staged,
    Overlap,
}

impl Plan {
    fn configured() -> TestResult<Self> {
        match env::var("P4KX_COMPACT_PLAN")?.as_str() {
            "serial" => Ok(Self::Serial),
            "staged" => Ok(Self::Staged),
            "overlap" => Ok(Self::Overlap),
            _ => Err("expected serial, staged or overlap".into()),
        }
    }

    fn run(
        self,
        setup: impl FnOnce() -> TestResult<Routes> + Send,
        contracts: impl FnOnce() -> TestResult<Routes> + Send,
        slots: impl FnOnce() -> TestResult<Routes>,
        extras: impl FnOnce() -> TestResult<Routes> + Send,
    ) -> TestResult<[Routes; 4]> {
        let pair = match self {
            Self::Serial => Schedule::Serial,
            Self::Staged | Self::Overlap => Schedule::Overlap,
        };
        let other = match self {
            Self::Serial | Self::Staged => Schedule::Serial,
            Self::Overlap => Schedule::Overlap,
        };
        let (((slots, contracts), extras), setup) =
            other.pair(|| other.pair(|| pair.pair(slots, contracts), extras), setup)?;
        Ok([setup, contracts, slots, extras])
    }
}

#[test]
#[ignore = "installed Archive, local scratch and explicit compact refresh settings"]
fn installed_compact_refresh() -> TestResult {
    let start = Instant::now();
    let plan = Plan::configured()?;
    let expected = match plan {
        Plan::Serial => None,
        _ => Some(env::var("P4KX_COMPACT_REFERENCE")?),
    };
    let rebuild = match env::var("P4KX_COMPACT_MINING")?.as_str() {
        "hit" => false,
        "rebuild" => true,
        _ => return Err("expected hit or rebuild".into()),
    };
    let path = p4kx_testkit::real_archive_path()?;
    let access = env::var("P4KX_COMPACT_ACCESS")?;
    let archive = match access.as_str() {
        "configured" => Archive::open_with_key(path, Some(p4kx_testkit::real_archive_key()?))?,
        "default" => Archive::open(path)?,
        _ => return Err("expected default or configured".into()),
    };
    let watch = ArchiveWatch::new(&archive);
    watch.check()?;
    let scratch = scratch_directory()?;
    let cache = scratch.path().join("compact.sha256");
    let build = archive.build().ok_or("missing Archive Build")?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let scope = ReadScope {
        parsed: &parsed,
        build,
        cancel: None,
    };
    let workers = rayon::current_num_threads();
    print_line(&format!(
        "compact plan={plan:?} access={access} rebuild={rebuild} workers={workers} window={WINDOW} openMillis={}",
        start.elapsed().as_millis()
    ));
    let groups = plan.run(
        || equipment_index(&scope),
        || contracts(&scope),
        || slots(&scope),
        || extras(&scope, rebuild),
    )?;
    let mut digest = Digest::default();
    digest.frame(&(build.change_number(), build.build_id(), access, rebuild))?;
    for group in groups {
        group.publish(&mut digest)?;
    }
    let result = digest.finish()?;
    watch.check()?;
    publish(&cache, &result, expected.as_deref(), scope.cancel)?;
    print_line(&format!(
        "compact digest={result} elapsedMillis={}",
        start.elapsed().as_millis()
    ));
    Ok(())
}

fn publish(
    cache: &Path,
    result: &str,
    expected: Option<&str>,
    cancel: Option<&CancelToken>,
) -> TestResult {
    if expected.is_some_and(|reference| reference != result) {
        return Err("compact refresh differs from serial".into());
    }
    checkpoint(cancel)?;
    receipt::publish_cache(cache, result)?;
    receipt::verify_cache(cache, result)
}

fn equipment_index(scope: &ReadScope<'_, '_>) -> TestResult<Routes> {
    let mut routes = Routes::default();
    let start = Instant::now();
    scope.parsed.with_ship_index_and_store_slugs(
        scope.cancel,
        |snapshot, slugs, summary| -> TestResult {
            scope.verify(
                snapshot.build(),
                snapshot.availability(),
                snapshot.coverage(),
                snapshot.source_inventory(),
            )?;
            require_english(snapshot.available_languages())?;
            assert_eq!(slugs.len(), summary.exported, "Store mapping count");
            let mut digest = Digest::default();
            digest.frame(&format_args!("{snapshot:?} {summary:?}"))?;
            digest.table("slugs", slugs)?;
            routes.record("shipIndex", snapshot.rows().len(), digest, start)
        },
    )??;
    let start = Instant::now();
    let mut digest = Digest::default();
    let summary = scope.parsed.visit_part_index(
        ItemDefinitionSelection::Records(ALL),
        scope.cancel,
        |index, entry| -> TestResult { digest.frame(&(index, format_args!("{entry:?}"))) },
    )?;
    receipt::verify_coverage(summary.availability(), summary.coverage())?;
    digest.frame(&summary)?;
    routes.record("partIndex", summary.owner_count(), digest, start)?;
    Ok(routes)
}

fn slots(scope: &ReadScope<'_, '_>) -> TestResult<Routes> {
    let mut routes = Routes::default();
    equipment::manufacturers(scope, &mut routes)?;
    let start = Instant::now();
    let mut digest = Digest::default();
    let summary = scope.parsed.visit_slot_owners_parallel(
        LoadoutOwnerSelection::Records(ALL),
        NonZeroUsize::new(WINDOW).ok_or("zero window")?,
        scope.cancel,
        |owner| -> TestResult { digest.frame(&format_args!("{owner:?}")) },
    )?;
    receipt::verify_coverage(summary.availability, &summary.coverage)?;
    digest.frame(&format_args!("{summary:?}"))?;
    routes.record("slots", summary.owner_count, digest, start)?;
    Ok(routes)
}

fn contracts(scope: &ReadScope<'_, '_>) -> TestResult<Routes> {
    let mut routes = Routes::default();
    let start = Instant::now();
    let mut ids = scope.parsed.with_contract_summaries(
        ALL,
        scope.cancel,
        |snapshot| -> TestResult<_> {
            scope.verify(
                snapshot.build.as_ref(),
                snapshot.availability,
                &snapshot.coverage.selected,
                &snapshot.source_inventory,
            )?;
            require_english(&snapshot.available_languages)?;
            let mut digest = Digest::default();
            digest.frame(&format_args!("{snapshot:?}"))?;
            routes.record("summaries", snapshot.rows.len(), digest, start)?;
            Ok(snapshot
                .location_queries
                .iter()
                .map(|row| row.guid)
                .collect::<HashSet<_>>())
        },
    )??;
    let start = Instant::now();
    let mut digest = Digest::default();
    let summary = scope.parsed.visit_contract_location_queries(
        ContractLocationBatch::CatalogTemplates,
        scope.cancel,
        |snapshot| -> TestResult {
            scope.verify(
                snapshot.build.as_ref(),
                snapshot.availability,
                &snapshot.coverage,
                &snapshot.source_inventory,
            )?;
            if !snapshot.failures.is_empty() || !snapshot.coverage.incomplete_fields.is_empty() {
                return Err("incomplete template location query".into());
            }
            digest.frame(&format_args!("{snapshot:?}"))?;
            ids.extend(snapshot.rows.iter().map(|row| row.guid));
            Ok(())
        },
    )?;
    digest.frame(&format_args!("{summary:?}"))?;
    routes.record("locationUnion", ids.len(), digest, start)?;
    Ok(routes)
}

fn extras(scope: &ReadScope<'_, '_>, rebuild: bool) -> TestResult<Routes> {
    let mut routes = Routes::default();
    mission_locations(scope, &mut routes)?;
    let start = Instant::now();
    scope.parsed.with_reputation(
        ReputationSelection::ranks(),
        scope.cancel,
        |snapshot| -> TestResult {
            receipt::verify_markers(&snapshot.source_inventory)?;
            require_english(&snapshot.available_languages)?;
            let mut digest = Digest::default();
            let count = ranks("scopes", snapshot.scopes.as_ref(), &mut digest)?
                + ranks("standings", snapshot.standings.as_ref(), &mut digest)?;
            digest.table("publicNames", &snapshot.public_names)?;
            digest.table("gameTexts", &snapshot.game_texts)?;
            routes.record("ranks", count, digest, start)
        },
    )??;
    if rebuild {
        mining::collect(scope, &mut routes)?;
    }
    Ok(routes)
}

#[test]
fn compact_plans_preserve_order_and_propagate_failure() -> TestResult {
    let group = |name| -> TestResult<Routes> {
        let mut routes = Routes::default();
        routes.record(name, 1, Digest::default(), Instant::now())?;
        Ok(routes)
    };
    let mut reference = None;
    for plan in [Plan::Serial, Plan::Staged, Plan::Overlap] {
        let mut result = Digest::default();
        for route in plan.run(
            || group("index"),
            || group("contracts"),
            || group("slots"),
            || group("extras"),
        )? {
            route.publish(&mut result)?;
        }
        let digest = result.finish()?;
        assert_eq!(
            reference.get_or_insert_with(|| digest.clone()),
            &digest,
            "{plan:?} receipt order"
        );
        let failure = plan.run(
            || group("index"),
            || Err("failed contract read".into()),
            || group("slots"),
            || group("extras"),
        );
        assert!(
            matches!(failure, Err(error) if error.to_string() == "failed contract read"),
            "{plan:?} propagates failure"
        );
    }
    Ok(())
}

#[test]
fn rejected_compact_receipts_keep_the_last_success() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let path = scratch.path().join("receipt");
    let saved = Digest::default().finish()?;
    publish(&path, &saved, None, None)?;
    let cancel = CancelToken::default();
    cancel.cancel();
    assert!(
        publish(&path, "other", None, Some(&cancel)).is_err(),
        "cancelled"
    );
    assert!(
        publish(&path, "other", Some(&saved), None).is_err(),
        "mismatch"
    );
    receipt::verify_cache(&path, &saved)
}
