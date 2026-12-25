// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ptr;

use crate::source_inventory::PhysicalSourceRef;
use crate::source_use::LocationView;
use crate::use_key::UseKey;
use crate::{
    InputScope, SourceEvidenceError, SourceInput, SourceLocation, SourceUseRole, SourceUses,
};

use super::super::{CoordinateEncoding, MAX_RETAINED_KEY_BYTES, UseReferences};
use super::subresource;

fn at<'scratch>(
    refs: &'scratch mut UseReferences,
    source: &PhysicalSourceRef,
    site: &SourceLocation,
) -> UseKey<'scratch> {
    let key = refs.key(
        source,
        InputScope::Payload,
        SourceUseRole::Selector,
        LocationView::Original(site),
    );
    assert_eq!(key.full_start(), None);
    assert!(
        key.is_compact_coordinate(),
        "coordinate uses compact storage"
    );
    key
}

#[test]
fn compact_keys_borrow_scratch_until_registration_and_release_oversized_buffers() {
    let source = PhysicalSourceRef::new("a0.1");
    let mut references = UseReferences::coordinates(CoordinateEncoding::Standard);
    let value = subresource("dataforgeValue", &[3, 7], "$value");
    let key = at(&mut references, &source, &value);
    assert!(
        matches!(key, UseKey::Borrowed(_)),
        "short keys borrow scratch"
    );
    let first = key.into_registered();
    assert!(matches!(
        &references,
        UseReferences::CompactCoordinates { scratch, .. }
            if (first.as_str().len()..=MAX_RETAINED_KEY_BYTES).contains(&scratch.capacity())
    ));
    let field = "é".repeat(MAX_RETAINED_KEY_BYTES);
    let expected = format!("c4:a0.1psm{field}");
    let long = at(
        &mut references,
        &source,
        &SourceLocation::Metadata { field },
    );
    assert!(
        matches!(long, UseKey::Owned(_)),
        "oversized keys leave scratch"
    );
    let long = long.into_registered();
    assert!(matches!(
        &references,
        UseReferences::CompactCoordinates { scratch, .. } if scratch.capacity() <= MAX_RETAINED_KEY_BYTES
    ));
    let next = at(
        &mut references,
        &source,
        &SourceLocation::Metadata { field: "x".into() },
    )
    .into_registered();
    assert_eq!(next.as_str(), "c4:a0.1psmx");
    assert_eq!(long.as_str(), expected);
    assert_eq!(first.as_str(), "c4:a0.1pssv3.7.:$value");
    assert_eq!(
        at(&mut references, &source, &value).into_registered(),
        first
    );
}

#[test]
fn ordinal_aliases_share_text_only_within_their_batch() -> std::io::Result<()> {
    let source = PhysicalSourceRef::new("a0.1");
    let site = SourceLocation::Metadata { field: "é".into() };
    let mut references = UseReferences::batched();
    let at = |refs: &mut UseReferences| {
        let key = refs.key(
            &source,
            InputScope::Payload,
            SourceUseRole::Selector,
            LocationView::Original(&site),
        );
        assert_eq!(key.full_start(), None);
        assert!(!key.is_compact_coordinate(), "ordinal omits the coordinate");
        key.into_registered()
    };
    let first = at(&mut references);
    assert_eq!(first.as_str(), "u0.0");
    assert!(
        ptr::eq(first.as_str(), at(&mut references).as_str()),
        "repeated ordinals share their registered text"
    );
    references.advance_batch()?;
    assert_eq!(at(&mut references).as_str(), "u1.0");
    assert_eq!(first.as_str(), "u0.0");
    Ok(())
}

#[test]
fn repeated_roles_reuse_live_rows_and_packed_text() -> Result<(), SourceEvidenceError> {
    for field in ["é".to_owned(), "é".repeat(MAX_RETAINED_KEY_BYTES)] {
        let sources = SourceUses::with_compact_coordinates();
        let scope = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
        let location = SourceLocation::DataForge {
            record_index: 7,
            field,
        };
        let held = scope.at(location, SourceUseRole::Payload)?;
        let selector = || scope.at_observed_location(&held, SourceUseRole::Selector);
        let first = selector()?;
        assert!(
            ptr::eq(first.description(), selector()?.description()),
            "a live duplicate shares its description"
        );
        let id = first.reference().clone();
        drop(first);
        sources.compact_record_uses(|| Ok::<_, SourceEvidenceError>(()))?;
        assert_eq!(sources.packed_use_count()?, 1, "only the selector is cold");
        let restored = selector()?;
        assert!(
            ptr::eq(restored.reference().as_str(), id.as_str()),
            "reactivation preserves the captured text allocation"
        );
        assert_eq!(
            restored.description().location(),
            held.description().location()
        );
        assert_eq!(sources.packed_use_count()?, 0, "the selector is live");
        assert_eq!(sources.registered_use_count()?, 2, "one row per role");
    }
    Ok(())
}
