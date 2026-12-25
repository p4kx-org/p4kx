// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;
use std::mem;
use std::time::Instant;

use super::table::{Kind, Table, Writer};
use super::timeline::{Callbacks, Timeline};
use super::{Digest, Routes, Seed, Store, TestResult, WINDOW};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pass {
    Oracle,
    Verify,
    VerifyEarly,
    Deferred,
    Early,
}

impl Pass {
    pub(super) fn configured() -> TestResult<Self> {
        match env::var("P4KX_COMPACT_PASS") {
            Err(env::VarError::NotPresent) => Ok(Self::Oracle),
            Err(error) => Err(error.into()),
            Ok(value) => match value.as_str() {
                "verify" => Ok(Self::Verify),
                "verify-early" => Ok(Self::VerifyEarly),
                "deferred" => Ok(Self::Deferred),
                "early" => Ok(Self::Early),
                _ => Err("expected verify, verify-early, deferred or early".into()),
            },
        }
    }

    #[must_use]
    pub(super) const fn verifies(self) -> bool {
        matches!(self, Self::Oracle | Self::Verify | Self::VerifyEarly)
    }

    #[must_use]
    pub(super) const fn early(self) -> bool {
        matches!(self, Self::Early | Self::VerifyEarly)
    }
}

#[derive(Default)]
pub(super) struct Group {
    pub(super) routes: Routes,
    pub(super) tables: Vec<Table>,
}

pub(super) struct Run<'run> {
    pub(super) root: &'run Store,
    pub(super) seed: Option<&'run Seed>,
    pub(super) pass: Pass,
    pub(super) timeline: &'run Timeline,
}

impl Run<'_> {
    pub(super) fn stage(&self, group: &mut Group, table: Table) -> TestResult {
        group.tables.push(if self.pass.early() {
            Table::Ready(table.finish(self.root, self.timeline)?)
        } else {
            table
        });
        Ok(())
    }

    pub(super) fn route(&self, kind: Kind) -> TestResult<Route<'_>> {
        let started = Instant::now();
        let writer = if self.pass == Pass::Oracle {
            None
        } else {
            let writer = Writer::create(self.root, kind)?;
            self.timeline.record(kind.name(), "create", started)?;
            Some(writer)
        };
        Ok(Route {
            kind,
            run: self,
            started,
            digest: self.pass.verifies().then(Digest::default),
            writer,
            callbacks: Callbacks::default(),
            first: started,
            last: started,
        })
    }
}

pub(super) struct Route<'run> {
    kind: Kind,
    run: &'run Run<'run>,
    started: Instant,
    digest: Option<Digest>,
    writer: Option<Writer>,
    callbacks: Callbacks,
    first: Instant,
    last: Instant,
}

impl Route<'_> {
    pub(super) fn callback(
        &mut self,
        validate: impl FnOnce() -> TestResult,
        oracle: impl FnOnce(&mut Digest) -> TestResult,
        serialize: impl FnOnce(&mut Writer) -> TestResult,
    ) -> TestResult {
        if self.run.pass == Pass::Oracle {
            validate()?;
            return oracle(self.digest.as_mut().ok_or("missing compact oracle")?);
        }
        let start = Instant::now();
        if self.callbacks.count == 0 {
            self.first = start;
        }
        validate()?;
        let validated = Instant::now();
        self.callbacks.validation += validated.duration_since(start);
        if let Some(digest) = &mut self.digest {
            oracle(digest)?;
            self.callbacks.oracle += validated.elapsed();
        }
        let encoding = Instant::now();
        self.callbacks.first_write.get_or_insert(encoding);
        serialize(self.writer.as_mut().ok_or("missing compact table")?)?;
        self.last = Instant::now();
        self.callbacks.serialization += self.last.duration_since(encoding);
        self.callbacks.active += self.last.duration_since(start);
        self.callbacks.count += 1;
        if self.callbacks.count == WINDOW {
            self.report_window()?;
        }
        Ok(())
    }

    fn report_window(&mut self) -> TestResult {
        if self.callbacks.count > 0 {
            self.run.timeline.window(
                self.kind.name(),
                self.first,
                self.last,
                mem::take(&mut self.callbacks),
            )?;
        }
        Ok(())
    }

    pub(super) fn finish(
        mut self,
        group: &mut Group,
        rows: usize,
        summary: impl FnOnce(&mut Digest) -> TestResult,
    ) -> TestResult {
        self.run
            .timeline
            .record(self.kind.name(), "route", self.started)?;
        self.report_window()?;
        if let Some(mut digest) = self.digest {
            let start = Instant::now();
            summary(&mut digest)?;
            group
                .routes
                .record(self.kind.name(), rows, digest, self.started)?;
            self.run
                .timeline
                .record(self.kind.name(), "oracleReceipt", start)?;
        }
        if let Some(writer) = self.writer {
            let table = Table::Pending {
                kind: self.kind,
                rows,
                writer,
            };
            self.run.stage(group, table)?;
        }
        Ok(())
    }
}
