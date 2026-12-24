// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use super::origin_pool::{BoundFields, OriginPool};
use super::refs::OriginRefs;
use crate::{EvidenceMode, FieldOrigin, ProvenanceMode, SourceUseRef, SourcedValue};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn cells_store_one_pointer_and_preserve_the_full_reference_layout() {
    let word = size_of::<usize>();
    assert_eq!(size_of::<FieldOrigin>(), word, "one origin handle");
    assert_eq!(size_of::<Option<FieldOrigin>>(), word, "nullable handle");
    assert_eq!(
        size_of::<BoundFields>(),
        size_of::<OriginRefs>() + word,
        "a unique contributor set retains a single state pointer"
    );
    assert_eq!(
        size_of::<SourcedValue<bool>>(),
        2 * word,
        "an ordinary small typed cell occupies two words"
    );
    assert_eq!(
        size_of::<SourcedValue<&str>>(),
        4 * word,
        "a borrowed text cell fits in four words"
    );
}

#[test]
fn equal_markers_require_their_issuing_inventory() -> TestResult {
    let pool = OriginPool::default();
    let other = OriginPool::default();
    let states = [
        (Some(true), true),
        (Some(true), false),
        (Some(false), true),
        (None, true),
        (None, false),
    ];
    let mut previous = Vec::new();
    for (encrypted, complete) in states {
        let local = FieldOrigin {
            fields: pool.markers(encrypted, complete),
        };
        let foreign = FieldOrigin {
            fields: other.markers(encrypted, complete),
        };
        assert_eq!(local, foreign, "equality considers the state");
        assert!(local.belongs_to(&pool), "authoritative marker");
        assert!(!foreign.belongs_to(&pool), "foreign marker");
        assert!(
            Arc::ptr_eq(&local.fields, &pool.markers(encrypted, complete)),
            "one marker allocation per state"
        );
        assert_eq!(local.evidence_mode(), EvidenceMode::Checked, "assessed");
        assert_eq!(
            local.provenance_mode(),
            ProvenanceMode::MarkersOnly,
            "profile"
        );
        assert_eq!(local.contains_encrypted_source(), encrypted, "marker");
        assert_eq!(local.source_set_complete(), complete, "completeness");
        assert_eq!(
            serde_json::to_value(&local)?,
            serde_json::json!({"containsEncryptedSource": encrypted}),
            "only the marker is published"
        );
        assert!(!previous.contains(&local), "distinct completion states");
        previous.push(local);
    }
    let raw = FieldOrigin::unassessed(&pool);
    assert!(
        !previous.contains(&raw),
        "skipping differs from an unknown marker"
    );
    assert!(raw.belongs_to(&pool), "local unassessed value");
    assert!(!raw.belongs_to(&other), "foreign unassessed value");
    assert!(
        Arc::ptr_eq(&raw.fields, &pool.unassessed()),
        "one raw state"
    );
    assert_eq!(
        serde_json::to_string(&raw)?,
        r#"{"evidence":"unassessed"}"#,
        "raw values omit all assessment fields"
    );
    Ok(())
}

#[test]
fn retained_full_origins_keep_only_their_own_references_and_summary() -> TestResult {
    let pool = Arc::new(OriginPool::default());
    let weak = Arc::downgrade(&pool);
    let bind = |name: &str| FieldOrigin {
        fields: pool.full(
            Some(true),
            false,
            OriginRefs::Single(SourceUseRef::decoded(name.into())),
        ),
    };
    let first = bind("a");
    let second = bind("b");
    assert_eq!(
        first.provenance_mode(),
        ProvenanceMode::Full,
        "full profile"
    );
    assert_ne!(first, second, "contributors stay distinct");
    assert!(
        Arc::ptr_eq(&first.fields.summary, &second.fields.summary),
        "different references share just the state"
    );
    let discarded = Arc::downgrade(&second.fields);
    drop(second);
    assert!(
        discarded.upgrade().is_none(),
        "no cache of contributor sets"
    );
    drop(pool);
    assert!(weak.upgrade().is_none(), "no inventory retention");
    let other = OriginPool::default();
    let wire = FieldOrigin::from_wire(Some(true), vec![SourceUseRef::decoded("a".into())], false)?;
    let issued = FieldOrigin {
        fields: other.full(
            Some(true),
            false,
            OriginRefs::Single(SourceUseRef::decoded("a".into())),
        ),
    };
    assert_eq!(wire, first, "matching decoded origin");
    assert_eq!(issued, first, "matching independently issued origin");
    assert!(
        !first.belongs_to(&other),
        "no authority transfer after drop"
    );
    assert!(!wire.belongs_to(&other), "no authority from wire");
    assert_eq!(
        serde_json::to_string(&first)?,
        r#"{"containsEncryptedSource":true,"sourceUsesRefs":["a"],"sourceSetComplete":false}"#,
        "canonical Full field order and exact bytes"
    );
    Ok(())
}
