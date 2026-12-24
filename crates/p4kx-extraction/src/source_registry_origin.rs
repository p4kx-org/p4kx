// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::SourceRegistry;
use crate::field_origin::{FieldOrigin, OriginAccumulator};
use crate::source_inventory::{PhysicalSourceRef, SourceEncryptionState};
use crate::source_use::{InputScope, SourceLocation, SourceUseRole};
use crate::source_value::{SourceValue, SourcedValue};
use crate::{EvidenceMode, ProvenanceMode};

impl SourceRegistry {
    pub(crate) fn origin_at(
        &mut self,
        source: &PhysicalSourceRef,
        scope: InputScope,
        location: SourceLocation,
        role: SourceUseRole,
        encryption: SourceEncryptionState,
        complete: bool,
    ) -> FieldOrigin {
        if self.evidence == EvidenceMode::ValuesOnly {
            if role == SourceUseRole::Attempted {
                self.register_use(source, scope, location, role, encryption);
            }
            return FieldOrigin::unassessed(&self.identity);
        }
        if self.mode == ProvenanceMode::MarkersOnly && role != SourceUseRole::Attempted {
            let mut origin = OriginAccumulator::new(complete, self.mode);
            if role.contributes() {
                origin.include_source(
                    encryption,
                    matches!(location, SourceLocation::Opaque { .. }),
                );
            }
            return origin.finish(&self.identity);
        }
        let used = self.register_use(source, scope, location, role, encryption);
        FieldOrigin::new(&self.identity, [&used], complete, self.mode)
    }

    pub(crate) fn file_metadata_value<T>(
        &mut self,
        source: &PhysicalSourceRef,
        field: String,
        value: SourceValue<T>,
    ) -> SourcedValue<T> {
        let origin = self.origin_at(
            source,
            InputScope::FileMetadata,
            SourceLocation::Metadata { field },
            SourceUseRole::Payload,
            SourceEncryptionState::Unknown,
            true,
        );
        SourcedValue::new(value, origin)
    }

    pub(crate) fn metadata_value<T>(
        &mut self,
        source: &PhysicalSourceRef,
        field: String,
        value: SourceValue<T>,
        encryption: SourceEncryptionState,
    ) -> SourcedValue<T> {
        let origin = self.origin_at(
            source,
            InputScope::ArchiveDirectoryMetadata,
            SourceLocation::Metadata { field },
            SourceUseRole::Payload,
            encryption,
            true,
        );
        SourcedValue::new(value, origin)
    }
}
