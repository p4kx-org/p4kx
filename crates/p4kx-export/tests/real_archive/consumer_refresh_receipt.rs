// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs::File;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::time::Instant;

use p4kx_export::catalog_queries::{
    CatalogRecordCoverage, DatasetAvailability, ParsedCatalogQueries, ProvenanceMode,
};
use p4kx_extraction::{Build, CancelToken, SourceInventory};
use serde::Serialize;
use sha2::{Digest as _, Sha256};

use super::TestResult;
use crate::real_archive_catalog_table_parity::update_json_digest;
use crate::real_archive_marker_sdk_ab::finish_lower;
use crate::real_archive_verification::print_line;

const DIGEST_LENGTH: usize = 64;

#[derive(Default)]
pub(super) struct Digest(Sha256);

impl Digest {
    pub(super) fn frame(&mut self, value: &impl Serialize) -> TestResult {
        update_json_digest(&mut self.0, value).map_err(|_| "hash the selected SDK values")?;
        self.0.update([0]);
        Ok(())
    }

    pub(super) fn table(&mut self, name: &str, rows: &[impl Serialize]) -> TestResult {
        self.frame(&(name, rows.len()))?;
        for row in rows {
            self.frame(row)?;
        }
        Ok(())
    }

    pub(super) fn finish(self) -> TestResult<String> {
        Ok(finish_lower(self.0)?)
    }
}

#[derive(Default)]
pub(super) struct Routes(Vec<(&'static str, usize, String)>);

impl Routes {
    pub(super) fn append(&mut self, mut other: Self) {
        self.0.append(&mut other.0);
    }

    pub(super) fn publish(self, output: &mut Digest) -> TestResult {
        for row in self.0 {
            output.frame(&row)?;
        }
        Ok(())
    }

    pub(super) fn record(
        &mut self,
        name: &'static str,
        rows: usize,
        digest: Digest,
        start: Instant,
    ) -> TestResult {
        let sha256 = digest.finish()?;
        print_line(&format!(
            "consumer route={name} rows={rows} elapsedMillis={} sha256={sha256}",
            start.elapsed().as_millis()
        ));
        self.0.push((name, rows, sha256));
        Ok(())
    }
}

pub(super) struct ReadScope<'read, 'archive> {
    pub(super) parsed: &'read ParsedCatalogQueries<'archive>,
    pub(super) build: &'read Build,
    pub(super) cancel: Option<&'read CancelToken>,
}

impl ReadScope<'_, '_> {
    pub(super) fn verify(
        &self,
        build: Option<&Build>,
        availability: DatasetAvailability,
        coverage: &CatalogRecordCoverage,
        sources: &SourceInventory,
    ) -> TestResult {
        if build != Some(self.build) {
            return Err("a consumer query returned a different Build".into());
        }
        verify_coverage(availability, coverage)?;
        verify_markers(sources)
    }
}

pub(super) fn verify_coverage(
    availability: DatasetAvailability,
    coverage: &CatalogRecordCoverage,
) -> TestResult {
    if !matches!(availability, DatasetAvailability::Available)
        || !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
    {
        return Err("a consumer query did not establish its original Record coverage".into());
    }
    Ok(())
}

pub(super) fn verify_markers(sources: &SourceInventory) -> TestResult {
    if sources.provenance_mode() != ProvenanceMode::MarkersOnly
        || sources.use_count() != 0
        || sources.source_count() != 0
    {
        return Err("a consumer query retained a source inventory in MarkersOnly mode".into());
    }
    Ok(())
}

pub(super) fn publish_cache(path: &Path, digest: &str) -> TestResult {
    let parent = path
        .parent()
        .ok_or("the consumer cache requires a parent directory")?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    staged.write_all(digest.as_bytes())?;
    staged.as_file().sync_all()?;
    staged
        .persist(path)
        .map_err(|_| "publish the staged consumer cache")?;
    Ok(())
}

pub(super) fn verify_cache(path: &Path, digest: &str) -> TestResult {
    let mut current = [0; DIGEST_LENGTH];
    let mut file = File::open(path)?;
    file.read_exact(&mut current)?;
    if current.as_slice() != digest.as_bytes() || file.read(&mut [0])? != 0 {
        return Err("the last successful consumer cache changed".into());
    }
    Ok(())
}

#[test]
fn grouped_receipts_keep_the_sequential_cache_digest() -> TestResult {
    let mut expected = Digest::default();
    let mut actual = Digest::default();
    expected.frame(&"prefix")?;
    actual.frame(&"prefix")?;
    let mut groups = Routes::default();
    for name in ["first", "second"] {
        let mut next = Routes::default();
        let mut digest = Digest::default();
        digest.frame(&name)?;
        let mut reference = Digest::default();
        reference.frame(&name)?;
        expected.frame(&(name, 1_usize, reference.finish()?))?;
        next.record(name, 1, digest, Instant::now())?;
        groups.append(next);
    }
    groups.publish(&mut actual)?;
    assert_eq!(
        actual.finish()?,
        expected.finish()?,
        "the cache includes the prefix and ordered route frames"
    );
    Ok(())
}
