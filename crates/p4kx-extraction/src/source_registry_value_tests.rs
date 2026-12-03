// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::Cell;
use std::sync::Arc;

use super::SourceRegistry;
use crate::source_use::ValueLocation;
use crate::source_use_ref_encoding::UseReferences;
use crate::{
    InputScope, PhysicalSourceRef, ProvenanceMode, SourceEncryptionState, SourceLocation,
    SourceUseRole,
};

struct CountedLocation<'a>(&'a Cell<usize>);

impl ValueLocation for CountedLocation<'_> {
    fn is_opaque(&self) -> bool {
        false
    }

    fn into_location(self) -> SourceLocation {
        self.0.set(self.0.get() + 1);
        SourceLocation::Metadata {
            field: "path".into(),
        }
    }
}

#[test]
fn direct_marker_observations_consume_no_reference_ordinals() {
    let mut registry = SourceRegistry::with_mode(
        Arc::new(()),
        UseReferences::ordinal(),
        ProvenanceMode::MarkersOnly,
    );
    let source = PhysicalSourceRef::new("physical");
    let copies = Cell::new(0);
    for role in [
        SourceUseRole::Payload,
        SourceUseRole::Selector,
        SourceUseRole::Conversion,
        SourceUseRole::Reference,
    ] {
        registry.origin_at(
            &source,
            InputScope::Payload,
            CountedLocation(&copies),
            role,
            SourceEncryptionState::Encrypted,
            true,
        );
    }
    assert_eq!(copies.get(), 0, "ordinary markers borrow the coordinates");
    registry.origin_at(
        &source,
        InputScope::Payload,
        CountedLocation(&copies),
        SourceUseRole::Attempted,
        SourceEncryptionState::Encrypted,
        true,
    );
    assert_eq!(copies.get(), 1, "an attempted observation retains the site");
    let attempted = registry.register_use(
        &source,
        InputScope::Payload,
        SourceLocation::Metadata {
            field: "path".into(),
        },
        SourceUseRole::Attempted,
        SourceEncryptionState::Encrypted,
    );
    assert_eq!(
        attempted.reference().as_str(),
        "u0",
        "the first requested detailed reference gets the first ordinal"
    );
}
