// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::time::Instant;

use p4kx_extraction::{Checksum, OriginArtifactDigest, OriginDigestWriter, OwnedFileToken};
use serde::{Deserialize, Serialize};

use super::{Store, TestResult, Timeline};
use crate::real_archive_catalog_size::replay::DigestReader;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Kind {
    ShipIndex,
    PartIndex,
    Summaries,
    LocationUnion,
    Manufacturers,
    Slots,
    MissionLocations,
    Ranks,
    MiningLocations,
}

impl Kind {
    pub(super) const ORDER: [Self; 9] = [
        Self::ShipIndex,
        Self::PartIndex,
        Self::Summaries,
        Self::LocationUnion,
        Self::Manufacturers,
        Self::Slots,
        Self::MissionLocations,
        Self::Ranks,
        Self::MiningLocations,
    ];

    #[must_use]
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::ShipIndex => "shipIndex",
            Self::PartIndex => "partIndex",
            Self::Summaries => "summaries",
            Self::LocationUnion => "locationUnion",
            Self::Manufacturers => "manufacturers",
            Self::Slots => "slots",
            Self::MissionLocations => "missionLocations",
            Self::Ranks => "ranks",
            Self::MiningLocations => "miningLocations",
        }
    }
}

pub(super) struct Writer {
    stream: BufWriter<File>,
    owner: OwnedFileToken,
}

impl Writer {
    pub(super) fn create(root: &Store, kind: Kind) -> TestResult<Self> {
        let (file, owner) = root.create(kind.name())?;
        Ok(Self {
            stream: BufWriter::new(file),
            owner,
        })
    }

    pub(super) fn row(&mut self, value: &impl Serialize) -> TestResult {
        serde_json::to_writer(&mut self.stream, value)?;
        self.stream.write_all(b"\n")?;
        Ok(())
    }
}

pub(super) enum Table {
    Pending {
        kind: Kind,
        rows: usize,
        writer: Writer,
    },
    Ready(Record),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    pub(super) kind: Kind,
    pub(super) rows: usize,
    pub(super) content: OriginArtifactDigest,
}

impl Table {
    pub(super) fn finish(self, root: &Store, timeline: &Timeline) -> TestResult<Record> {
        let (kind, rows, mut writer) = match self {
            Self::Ready(record) => return Ok(record),
            Self::Pending { kind, rows, writer } => (kind, rows, writer),
        };
        let name = kind.name();
        let start = Instant::now();
        root.verify_writer(name, &writer.owner)?;
        writer.stream.flush()?;
        writer.stream.get_ref().sync_all()?;
        let size = writer.stream.get_ref().metadata()?.len();
        drop(writer);
        timeline.record(name, "flushSync", start)?;
        let start = Instant::now();
        let mut digest = OriginDigestWriter::new(io::sink());
        copy_exact(root.open(name, size)?, &mut digest, size)?;
        let content = digest.finish()?;
        timeline.record(name, "integrity", start)?;
        Ok(Record {
            kind,
            rows,
            content,
        })
    }
}

impl Record {
    pub(super) fn verify(&self, source: &Store, target: impl Write) -> TestResult {
        let size = self.content.byte_length();
        let mut input = DigestReader::new(source.open(self.kind.name(), size)?);
        copy_exact(&mut input, target, size)?;
        if Checksum::Sha256(input.finish()).hex() != self.content.sha256() {
            return Err("corrupt compact table".into());
        }
        Ok(())
    }

    pub(super) fn copy(&self, source: &Store, root: &Store) -> TestResult<Table> {
        let mut writer = Writer::create(root, self.kind)?;
        self.verify(source, &mut writer.stream)?;
        Ok(Table::Pending {
            kind: self.kind,
            rows: self.rows,
            writer,
        })
    }
}

fn copy_exact(mut input: impl Read, mut target: impl Write, size: u64) -> TestResult {
    if io::copy(&mut input, &mut target)? != size {
        return Err("unexpected compact table size".into());
    }
    Ok(())
}
