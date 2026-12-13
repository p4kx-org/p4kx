// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_dataforge::DataForge;
use p4kx_dataforge::query::Query;

use super::{FieldStatisticsReport, FieldStatisticsReportError};
use crate::{ProvenanceMode, SourceInput};

pub(super) fn all<'a>(
    forge: &'a DataForge<'a>,
) -> Result<FieldStatisticsReport<'a>, FieldStatisticsReportError> {
    FieldStatisticsReport::all_with_provenance_mode(
        forge,
        SourceInput::Unknown,
        ProvenanceMode::Full,
    )
}

pub(super) fn query<'a>(
    forge: &'a DataForge<'a>,
    selection: &Query,
) -> Result<FieldStatisticsReport<'a>, FieldStatisticsReportError> {
    FieldStatisticsReport::query_with_provenance_mode(
        forge,
        SourceInput::Unknown,
        selection,
        ProvenanceMode::Full,
    )
}
