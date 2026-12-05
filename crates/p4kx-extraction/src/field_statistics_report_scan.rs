// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;
use std::sync::Mutex;

use p4kx_dataforge::query::{
    QueryAdmissionOutcome, QueryRecordAdmission, QuerySource, QueryTypeSource, QueryUnavailable,
    ReferenceCoverage,
};
use p4kx_dataforge::{
    DataForge, FieldStatisticsObservation, FieldStatisticsReduction, FieldStatisticsUse,
    LayoutSource, RecordPathObservation,
};

use crate::dataforge_layout_evidence;
use crate::field_statistics_evidence::FieldStatisticsSourceUses;
use crate::query_admission_evidence::{self, HeaderCensus};
use crate::query_instance_bounds::InstanceBounds;
use crate::query_source_evidence::QuerySourceSite;
use crate::{
    FieldOrigin, ProvenanceMode, SourceEvidenceError, SourceScope, SourceUseRef, SourceUseRole,
    SourceUses,
};

use super::counts::{FieldStatisticsCounterProof, ScanAccounting};
use super::rows::{FieldStatisticsRowProof, Rows, Uses};
use super::{FieldStatisticsReportError, FieldStatisticsSelectionProof};

pub(super) struct BoundCapture {
    pub(super) selection_origin: FieldOrigin,
    pub(super) selection_attempts: Vec<SourceUseRef>,
    pub(super) unresolved_ancestry_positions: Vec<usize>,
    pub(super) unavailable_traversals: Vec<QueryUnavailable>,
    pub(super) fields: Vec<FieldStatisticsRowProof>,
    pub(super) counters: FieldStatisticsCounterProof,
    pub(super) root_attempts: Vec<SourceUseRef>,
}

#[derive(Clone, Copy, Default)]
enum ScalarPredicateCoverage {
    #[default]
    Unobserved,
    Observed,
    Incomplete,
}

impl ScalarPredicateCoverage {
    const fn include(&mut self, outcome: QueryAdmissionOutcome, direct_scalar: bool) {
        use QueryAdmissionOutcome::{Admitted, NoTypePlan, PathRejected, PredicateRejected};
        *self = match (*self, outcome, direct_scalar) {
            (Self::Incomplete, _, _) => Self::Incomplete,
            (Self::Observed | Self::Unobserved, Admitted | PredicateRejected, true) => {
                Self::Observed
            }
            (coverage, NoTypePlan | PathRejected, _) => coverage,
            _ => Self::Incomplete,
        };
    }
}

#[derive(Default)]
pub(super) struct Capture {
    selection: Uses,
    headers: HeaderCensus,
    query_candidates: usize,
    scalar_predicates: ScalarPredicateCoverage,
    selection_attempts: Uses,
    ancestry_gaps: BTreeSet<usize>,
    instance_bounds: InstanceBounds,
    unavailable_traversals: BTreeSet<QueryUnavailable>,
    rows: Rows,
    accounting: ScanAccounting,
    error: Option<SourceEvidenceError>,
}

pub(super) trait Observe {
    fn path(&self, scope: &SourceScope, entry: &RecordPathObservation);
    fn query_type(&self, scope: &SourceScope, input: &QueryTypeSource);
    fn query_layout(&self, scope: &SourceScope, input: &LayoutSource);
    fn query_source(&self, scope: &SourceScope, input: QuerySource);
    fn query_record(&self, scope: &SourceScope, entry: &QueryRecordAdmission, direct_scalar: bool);
    fn field(
        &self,
        scope: &SourceScope,
        mode: ProvenanceMode,
        event: &FieldStatisticsObservation<'_>,
    );
}

impl Observe for Mutex<Capture> {
    fn path(&self, scope: &SourceScope, entry: &RecordPathObservation) {
        collect(self, |capture| {
            capture.observe_header(scope, |headers| headers.all_records(entry))
        });
    }

    fn query_type(&self, scope: &SourceScope, input: &QueryTypeSource) {
        collect(self, |capture| {
            if let QueryTypeSource::UnreadableAncestry { index, .. } = input {
                capture.ancestry_gaps.insert(*index);
            }
            capture.select(scope, query_admission_evidence::type_sites(input))
        });
    }

    fn query_layout(&self, scope: &SourceScope, input: &LayoutSource) {
        collect(self, |capture| {
            if let LayoutSource::UnavailableAncestry { index, .. } = input {
                capture.ancestry_gaps.insert(*index);
            }
            capture.select(scope, dataforge_layout_evidence::sites(input))
        });
    }

    fn query_source(&self, scope: &SourceScope, input: QuerySource) {
        collect(self, |capture| {
            match input {
                QuerySource::AncestorGap { index } => {
                    capture.ancestry_gaps.insert(index);
                }
                QuerySource::InstanceBlockBound { structure } => {
                    capture.instance_bounds.count(structure);
                }
                QuerySource::InstanceExtent {
                    structure,
                    resolved,
                } => {
                    capture.instance_bounds.extent(structure, resolved);
                }
                QuerySource::Unavailable(gap) => {
                    capture.unavailable_traversals.insert(gap);
                }
                _ => {}
            }
            let site = QuerySourceSite::of(input, SourceUseRole::Selector);
            let site = site.map(|mut site| {
                if matches!(input, QuerySource::ReferenceGap { .. }) {
                    site.role = SourceUseRole::Attempted;
                }
                site
            });
            capture.select(scope, site)
        });
    }

    fn query_record(&self, scope: &SourceScope, entry: &QueryRecordAdmission, direct_scalar: bool) {
        collect(self, |capture| {
            capture.query_candidates += 1;
            capture
                .scalar_predicates
                .include(entry.outcome, direct_scalar);

            capture.observe_header(scope, |headers| headers.record(entry))
        });
    }

    fn field(
        &self,
        scope: &SourceScope,
        mode: ProvenanceMode,
        event: &FieldStatisticsObservation<'_>,
    ) {
        if mode == ProvenanceMode::MarkersOnly
            && !matches!(
                event.usage(),
                FieldStatisticsUse::Record { .. } | FieldStatisticsUse::Skipped(_)
            )
        {
            return;
        }
        collect(self, |capture| {
            capture.accounting.observe(event);
            if mode == ProvenanceMode::Full {
                let bound = FieldStatisticsSourceUses::bind(scope, event)?;
                capture.rows.observe(event, &bound);
            }
            Ok(())
        });
    }
}

fn collect(
    capture: &Mutex<Capture>,
    observe: impl FnOnce(&mut Capture) -> Result<(), SourceEvidenceError>,
) {
    if let Ok(mut capture) = capture.lock()
        && capture.error.is_none()
        && let Err(error) = observe(&mut capture)
    {
        capture.error = Some(error);
    }
}

impl Capture {
    pub(super) fn selection_complete(
        &self,
        proof: FieldStatisticsSelectionProof,
        physical_record_count: usize,
    ) -> bool {
        match proof {
            FieldStatisticsSelectionProof::AllRecords => true,
            FieldStatisticsSelectionProof::QueryHeaders { record_count } => {
                self.query_candidates == record_count
                    && self.selection_attempts.iter().next().is_none()
                    && self.ancestry_gaps.is_empty()
            }
            FieldStatisticsSelectionProof::QueryRuntime {
                reference_coverage: ReferenceCoverage::Complete,
            } => {
                matches!(self.scalar_predicates, ScalarPredicateCoverage::Observed)
                    && self.query_candidates == physical_record_count
                    && self.selection_attempts.iter().next().is_none()
                    && self.ancestry_gaps.is_empty()
                    && self.unavailable_traversals.is_empty()
            }
            _ => false,
        }
    }

    fn observe_header(
        &mut self,
        scope: &SourceScope,
        observe: impl FnOnce(&mut HeaderCensus) -> Option<QuerySourceSite>,
    ) -> Result<(), SourceEvidenceError> {
        let attempt = observe(&mut self.headers);
        self.select(scope, attempt)
    }

    fn select(
        &mut self,
        scope: &SourceScope,
        sites: impl IntoIterator<Item = QuerySourceSite>,
    ) -> Result<(), SourceEvidenceError> {
        for site in sites {
            let source = site.bind(scope)?;
            if source.role().contributes() {
                self.selection.insert(&source);
            } else {
                self.selection_attempts.insert(&source);
            }
        }
        Ok(())
    }

    pub(super) fn finish(
        mut self,
        inventory: &SourceUses,
        scope: &SourceScope,
        forge: &DataForge<'_>,
        reduction: &FieldStatisticsReduction<'_>,
        selection_complete: bool,
    ) -> Result<BoundCapture, FieldStatisticsReportError> {
        if let Some(error) = self.error {
            return Err(error.into());
        }
        self.select(
            scope,
            ["recordCount", "structCount"]
                .map(|field| QuerySourceSite::header(field, SourceUseRole::Selector)),
        )?;
        let headers = std::mem::take(&mut self.headers);
        self.select(scope, headers.sites())?;
        let bounds = std::mem::take(&mut self.instance_bounds)
            .sites(forge)
            .ok_or(FieldStatisticsReportError::UnboundSelection)?;
        self.select(scope, bounds)?;
        for source in self.rows.root_uses() {
            self.selection.insert(source);
        }
        let selection =
            inventory.shared_origin_from_uses(self.selection.iter(), selection_complete)?;
        let mut fields = Vec::with_capacity(reduction.statistics().fields().len());
        for ordinal in 0..reduction.statistics().fields().len() {
            let row = reduction
                .row(ordinal)
                .ok_or(FieldStatisticsReportError::UnboundField)?;
            let proof = self
                .rows
                .bind(inventory, scope, &row, ordinal, &selection)?
                .ok_or(FieldStatisticsReportError::UnboundField)?;
            fields.push(proof);
        }
        let counters =
            self.accounting
                .bind(inventory, reduction.statistics(), &selection, &self.rows)?;
        let (root_attempts, selection_attempts) = match inventory.provenance_mode() {
            ProvenanceMode::MarkersOnly => (Vec::new(), Vec::new()),
            ProvenanceMode::Full => (
                self.rows
                    .root_attempts()
                    .map(|source| source.reference().clone())
                    .collect(),
                self.selection_attempts.refs(),
            ),
        };
        Ok(BoundCapture {
            selection_origin: counters.records.clone(),
            counters,
            root_attempts,
            selection_attempts,
            unresolved_ancestry_positions: self.ancestry_gaps.into_iter().collect(),
            unavailable_traversals: self.unavailable_traversals.into_iter().collect(),
            fields,
        })
    }
}

#[test]
fn only_full_mode_retains_field_uses_during_the_scan() -> Result<(), Box<dyn std::error::Error>> {
    use p4kx_dataforge::FieldStatistics;

    use crate::{InputScope, SourceInput};

    let bytes = super::addresses_tests::fixture();
    let forge = DataForge::open(&bytes)?;
    for mode in [ProvenanceMode::MarkersOnly, ProvenanceMode::Full] {
        let sources = SourceUses::with_field_statistics_coordinates(mode);
        let scope = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
        let capture = Mutex::new(Capture::default());
        FieldStatistics::of_all_with_reduction(
            &forge,
            |_| {},
            |event| capture.field(&scope, mode, &event),
        )?;
        let capture = capture
            .into_inner()
            .map_err(|_| SourceEvidenceError::PoisonedEvidence)?;
        if let Some(error) = capture.error {
            return Err(error.into());
        }
        assert_eq!(
            capture.rows.checked_values().next().is_some(),
            mode == ProvenanceMode::Full,
            "retained field coordinates in {mode:?}"
        );
    }
    Ok(())
}
