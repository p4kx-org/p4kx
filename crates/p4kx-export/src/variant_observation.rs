// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::Cell;
use std::time::{Duration, Instant};

use crate::options::CatalogStage;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Reads {
    pub(crate) walks: usize,
    pub(crate) inspections: usize,
    pub(crate) headers: usize,
    pub(crate) selectors: usize,
}

// Each survey and its nested ledgers run synchronously on the catalog thread.
thread_local! {
    static READS: Cell<Reads> = Cell::default();
}

pub(crate) fn inspection() {
    READS.update(|mut reads| {
        reads.inspections += 1;
        reads
    });
}

pub(crate) fn walk() {
    READS.update(|mut reads| {
        reads.walks += 1;
        reads
    });
}

pub(crate) fn header(selectors: usize) {
    READS.update(|mut reads| {
        reads.headers += 1;
        reads.selectors += selectors;
        reads
    });
}

#[derive(Default)]
pub(crate) struct Observer(Cell<Option<(CatalogStage, Instant)>>);

pub(crate) struct Survey {
    pub(crate) stage: CatalogStage,
    pub(crate) reads: Reads,
    elapsed: Duration,
}

impl Observer {
    pub(crate) fn phase(&self, stage: CatalogStage) -> Option<Survey> {
        let reads = READS.take();
        let previous = self.0.take();
        if matches!(
            stage,
            CatalogStage::ProjectShipVariants
                | CatalogStage::ProjectItemVariants
                | CatalogStage::ExportHealth
        ) {
            self.0.set(Some((stage, Instant::now())));
        }
        previous.map(|(stage, start)| Survey {
            stage,
            reads,
            elapsed: start.elapsed(),
        })
    }
}

impl Survey {
    #[expect(
        clippy::print_stderr,
        reason = "the sizing witness emits per-phase work and timing"
    )]
    pub(crate) fn report(&self) {
        eprintln!(
            "catalog reads stage={} walks={} inspections={} headers={} selectors={} elapsed_us={}",
            self.stage.as_str(),
            self.reads.walks,
            self.reads.inspections,
            self.reads.headers,
            self.reads.selectors,
            self.elapsed.as_micros()
        );
    }
}
