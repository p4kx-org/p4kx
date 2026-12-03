// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{EntryOrigin, SourceLocation, SourceUseRole};

use super::health_entry_metadata::EntryMetadata;
use super::health_reference_receipt::{ReferenceFrame, ReferenceSite};

#[derive(Debug, Clone)]
pub(super) struct EntrySelectionUse {
    pub(super) source: SelectionInput,
    pub(super) role: SourceUseRole,
}

impl EntrySelectionUse {
    pub(super) fn entry(
        source: SelectionSource,
        location: SourceLocation,
        role: SourceUseRole,
    ) -> Self {
        Self {
            source: SelectionInput::Entry(Arc::new(EntryCoordinate { source, location })),
            role,
        }
    }

    pub(super) const fn record(
        frame: Arc<ReferenceFrame>,
        site: ReferenceSite,
        role: SourceUseRole,
    ) -> Self {
        Self {
            source: SelectionInput::Record { frame, site },
            role,
        }
    }

    pub(super) fn with_role(&self, role: SourceUseRole) -> Self {
        Self {
            source: self.source.clone(),
            role,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) enum SelectionInput {
    Record {
        frame: Arc<ReferenceFrame>,
        site: ReferenceSite,
    },
    Entry(Arc<EntryCoordinate>),
}

#[derive(Debug)]
pub(super) struct EntryCoordinate {
    pub(super) source: SelectionSource,
    pub(super) location: SourceLocation,
}

#[derive(Debug, Clone)]
pub(super) enum SelectionSource {
    Archive(EntryOrigin),
    Entry(EntryMetadata),
    UnboundLoadout(p4kx_assembly::LoadoutFileObservation),
}
