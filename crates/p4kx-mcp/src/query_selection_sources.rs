// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_extraction::query::{QuerySource, RecordNameKind, ReferenceCoverage};

use crate::budget::MAX_RESPONSE_LEN;
use crate::error::ToolError;
use crate::page::Page;

#[derive(Debug)]
pub(crate) struct SelectionReceipt {
    pub(crate) records: Box<[u32]>,
    pub(crate) survey: Option<Survey>,
}

impl SelectionReceipt {
    pub(crate) fn page_indices(&self, page: Page) -> Result<Vec<u32>, ToolError> {
        page.check(self.records.len())?;
        Ok(page.slice(&self.records).to_vec())
    }
}

#[derive(Clone, Copy)]
pub(crate) enum SurveyMode {
    Complete,
    Witness,
}

#[derive(Debug, Default)]
pub(crate) struct Survey {
    sources: BTreeSet<QuerySource>,
    omitted: bool,
    reference_coverage: Option<ReferenceCoverage>,
}

impl Survey {
    pub(crate) fn record(&mut self, source: QuerySource) {
        const MINIMUM_USE_BYTES: usize = br#"{"id":"","location":{}}"#.len();
        if self.sources.insert(source)
            && self.sources.len().saturating_mul(MINIMUM_USE_BYTES) > MAX_RESPONSE_LEN
        {
            self.sources.pop_last();
            self.omitted = true;
        }
    }

    pub(crate) const fn set_reference_coverage(&mut self, coverage: ReferenceCoverage) {
        self.reference_coverage = Some(coverage);
    }

    pub(crate) const fn references_complete(&self) -> bool {
        matches!(self.reference_coverage, Some(ReferenceCoverage::Complete))
    }

    pub(crate) fn selected_by_guid(&self) -> bool {
        self.sources.iter().any(|source| {
            matches!(
                source,
                QuerySource::ReferenceTarget {
                    kind: RecordNameKind::Guid,
                    ..
                }
            )
        })
    }

    pub(crate) fn reference_for(&self, source: u32) -> Option<QuerySource> {
        let first = QuerySource::ReferenceEdge {
            source,
            ordinal: 0,
            target: 0,
        };
        let last = QuerySource::ReferenceEdge {
            source,
            ordinal: u64::MAX,
            target: u32::MAX,
        };
        self.sources.range(first..=last).next().copied()
    }

    pub(crate) fn selected(&self, mode: SurveyMode) -> impl Iterator<Item = QuerySource> + '_ {
        let sources = match mode {
            SurveyMode::Complete => self.sources.len(),
            SurveyMode::Witness => 1,
        };
        self.sources.iter().copied().take(sources)
    }

    pub(crate) const fn complete(&self, mode: SurveyMode) -> bool {
        !self.omitted && (matches!(mode, SurveyMode::Complete) || self.sources.len() <= 1)
    }
}

#[cfg(test)]
mod tests {
    use super::{Page, SelectionReceipt, Survey, ToolError};

    #[test]
    fn large_selection_materializes_only_the_requested_indices() -> Result<(), ToolError> {
        let selection = SelectionReceipt {
            records: (0..100_000).collect(),
            survey: Some(Survey::default()),
        };
        let first = Page::new(&"items", None, Some(100))?;
        let cursor = first.next_cursor_after(4_200, selection.records.len())?;
        let middle = Page::new(&"items", cursor.as_deref(), Some(100))?;
        let indices = selection.page_indices(middle)?;
        assert_eq!(indices.len(), 100, "bounded index count");
        assert!(indices.into_iter().eq(4_200..4_300), "physical order");
        Ok(())
    }
}
