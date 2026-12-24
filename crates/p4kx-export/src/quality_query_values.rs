// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::convert;

use p4kx_extraction::CancelToken;

use super::read::Query;
use super::rows::{Distributions, Projector, Quantizations};
use super::{CatalogRecordSelection, QualityDistributionDefinition, QualityQuantizationDefinition};
use crate::CatalogError;
use crate::catalog_queries::{RecordValues, ValuesOnly};

impl ValuesOnly<'_, '_> {
    /// Supplies authored distributions and location overrides without assessing their sources.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_quality_distributions<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(RecordValues<'_, QualityDistributionDefinition<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.quality_values::<Distributions, T>(selection, cancel, inspect)
    }

    /// Supplies authored quantization bands without an inverse membership survey.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_quality_quantizations<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(RecordValues<'_, QualityQuantizationDefinition<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.quality_values::<Quantizations, T>(selection, cancel, inspect)
    }

    fn quality_values<P: Projector, T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl for<'source> FnOnce(RecordValues<'source, P::Row<'source>>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let query = Query {
                archive,
                entry,
                forge,
                selection,
                cancel,
                observer: None,
            };
            let origins = entry.record_values(archive)?;
            let batch = query.project::<P>(&origins)?;
            Ok(inspect(batch.values(archive, cancel, convert::identity)?))
        })
    }
}
