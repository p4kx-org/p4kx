// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;

pub(super) use super::catalog_unit_source::original;
use crate::source_value_catalog::{SourceRecordReference, SourceWeakReference};

pub(super) type InteractionList<T> = SourcedValue<Vec<SourcedValue<T>>>;
pub(super) type RecordLink<'source> = SourcedValue<Box<SourceRecordReference<'source>>>;
pub(super) type WeakLink<'source> = SourcedValue<Box<SourceWeakReference<'source>>>;
pub(super) type RecordLinks<'source> = SourcedValue<Vec<RecordLink<'source>>>;
pub(super) type WeakLinks<'source> = SourcedValue<Vec<WeakLink<'source>>>;
