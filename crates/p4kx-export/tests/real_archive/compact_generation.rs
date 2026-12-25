// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use super::table::{Kind, Record, Table};
use super::{Digest, SlotCounts, Store, TestResult, Timeline};
use crate::real_archive_verification;

const MANIFEST: &str = "current.json";
const MAX_MANIFEST_BYTES: u64 = 16 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    slots: SlotCounts,
    tables: Vec<Record>,
}

pub(super) struct Generation {
    manifest: Manifest,
    pub(super) digest: String,
}

impl Generation {
    pub(super) fn finish(
        root: &Store,
        pending: Vec<Table>,
        slots: SlotCounts,
        timeline: &Timeline,
        identity: Digest,
        expected: Option<&str>,
    ) -> TestResult<Self> {
        let mut tables = Vec::with_capacity(pending.len());
        for table in pending {
            tables.push(table.finish(root, timeline)?);
        }
        let start = Instant::now();
        let complete = Self::validate(Manifest { slots, tables }, identity, expected)?;
        timeline.record("generation", "validate", start)?;
        Ok(complete)
    }

    fn validate(
        manifest: Manifest,
        mut identity: Digest,
        expected: Option<&str>,
    ) -> TestResult<Self> {
        if manifest
            .tables
            .iter()
            .map(|table| table.kind)
            .ne(Kind::ORDER)
        {
            return Err("incomplete or unordered compact generation".into());
        }
        identity.frame(&manifest)?;
        let digest = identity.finish()?;
        if expected.is_some_and(|reference| reference != digest) {
            return Err("compact tables differ from serial".into());
        }
        Ok(Self { manifest, digest })
    }

    pub(super) fn load(root: &Store, identity: Digest, expected: &str) -> TestResult<Self> {
        use std::io::Read as _;

        let file = root.open(MANIFEST, MAX_MANIFEST_BYTES)?;
        let mut bytes = Vec::new();
        file.take(MAX_MANIFEST_BYTES + 1).read_to_end(&mut bytes)?;
        if u64::try_from(bytes.len())? > MAX_MANIFEST_BYTES {
            return Err("oversized compact manifest".into());
        }
        let manifest = serde_json::from_slice(&bytes)?;
        Self::validate(manifest, identity, Some(expected))
    }

    pub(super) fn publish(
        &self,
        root: &Store,
        timeline: &Timeline,
        check: impl FnOnce() -> TestResult,
    ) -> TestResult {
        let start = Instant::now();
        let staged = root.stage(&serde_json::to_vec(&self.manifest)?)?;
        timeline.record("generation", "manifest", start)?;
        let start = Instant::now();
        root.publish(staged, MANIFEST, check)?;
        timeline.record("generation", "publish", start)
    }

    pub(super) fn report(&self, elapsed_ns: u128) {
        real_archive_verification::print_line(&format!(
            "compact generation={} elapsedNs={elapsed_ns} {}",
            self.digest, self.manifest.slots
        ));
        for table in &self.manifest.tables {
            real_archive_verification::print_line(&format!(
                "compact table={} rows={} bytes={} sha256={}",
                table.kind.name(),
                table.rows,
                table.content.byte_length(),
                table.content.sha256()
            ));
        }
    }

    pub(super) fn reuse(&self, root: &Store) -> TestResult {
        for table in &self.manifest.tables {
            table.verify(root, io::sink())?;
        }
        Ok(())
    }

    pub(super) fn mining(&self, source: &Store, target: &Store) -> TestResult<Table> {
        let mining = self
            .manifest
            .tables
            .iter()
            .find(|table| table.kind == Kind::MiningLocations)
            .ok_or("missing mining cache")?;
        if mining.rows == 0 || mining.content.byte_length() == 0 {
            return Err("empty mining cache".into());
        }
        mining.copy(source, target)
    }
}
