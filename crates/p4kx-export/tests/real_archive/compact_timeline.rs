// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{Schedule, TestResult};
use crate::real_archive_verification;

#[derive(Default)]
pub(super) struct Callbacks {
    pub(super) count: usize,
    pub(super) active: Duration,
    pub(super) validation: Duration,
    pub(super) oracle: Duration,
    pub(super) serialization: Duration,
    pub(super) first_write: Option<Instant>,
}

struct Span {
    name: &'static str,
    phase: &'static str,
    start: Instant,
    end: Instant,
    callbacks: Option<Callbacks>,
}

#[derive(Default)]
pub(super) struct Timeline {
    spans: Mutex<Vec<Span>>,
}

impl Timeline {
    pub(super) fn record(
        &self,
        name: &'static str,
        phase: &'static str,
        start: Instant,
    ) -> TestResult {
        self.push(Span {
            name,
            phase,
            start,
            end: Instant::now(),
            callbacks: None,
        })
    }

    pub(super) fn window(
        &self,
        name: &'static str,
        start: Instant,
        end: Instant,
        callbacks: Callbacks,
    ) -> TestResult {
        self.push(Span {
            name,
            phase: "callbacks",
            start,
            end,
            callbacks: Some(callbacks),
        })
    }

    fn push(&self, span: Span) -> TestResult {
        self.spans
            .lock()
            .map_err(|_| "compact timing buffer poisoned")?
            .push(span);
        Ok(())
    }

    pub(super) fn pair<A, B: Send>(
        &self,
        schedule: Schedule,
        name: &'static str,
        first: impl FnOnce() -> TestResult<A>,
        second: impl FnOnce() -> TestResult<B> + Send,
    ) -> TestResult<(A, B)> {
        if schedule == Schedule::Serial {
            return schedule.pair(first, second);
        }
        let ((left, waiting), right) = schedule.pair(|| Ok((first()?, Instant::now())), second)?;
        self.record(name, "join", waiting)?;
        Ok((left, right))
    }

    pub(super) fn report(self, origin: Instant) -> TestResult {
        let mut spans = self
            .spans
            .into_inner()
            .map_err(|_| "compact timing buffer poisoned")?;
        spans.sort_by_key(|span| span.start);
        for span in spans {
            let start = span.start.duration_since(origin).as_nanos();
            let end = span.end.duration_since(origin).as_nanos();
            let mut line = format!(
                "compact span={} phase={} startNs={start} endNs={end}",
                span.name, span.phase
            );
            if let Some(batch) = span.callbacks {
                use std::fmt::Write as _;
                let first = batch.first_write.ok_or("missing serialization boundary")?;
                write!(
                    line,
                    " count={} activeNs={} validationNs={} oracleNs={} serializationNs={} serializationStartNs={} serializationEndNs={end}",
                    batch.count,
                    batch.active.as_nanos(),
                    batch.validation.as_nanos(),
                    batch.oracle.as_nanos(),
                    batch.serialization.as_nanos(),
                    first.duration_since(origin).as_nanos()
                )?;
            }
            real_archive_verification::print_line(&line);
        }
        Ok(())
    }
}
