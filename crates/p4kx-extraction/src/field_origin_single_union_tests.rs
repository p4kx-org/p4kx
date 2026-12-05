// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use crate::{
    FieldOrigin, InputScope, ProvenanceMode, SourceEvidenceError, SourceInput, SourceUseRole,
    SourceUses, SourceValue, SourcedValue,
};

use super::{TestResult, archive_scope, evidence};

#[test]
fn one_origin_rebinds_without_copying_shared_references() -> TestResult {
    const SELECTORS: usize = 512;

    let folder = tempfile::tempdir()?;
    let sources = SourceUses::with_compact_coordinates();
    let clear = archive_scope(folder.path(), &sources, false)?;
    let encrypted = archive_scope(folder.path(), &sources, true)?;
    let selectors = (0..SELECTORS)
        .map(|index| {
            evidence(
                &clear,
                &format!("variant[{index}]"),
                SourceUseRole::Selector,
            )
        })
        .collect::<TestResult<Vec<_>>>()?;
    let shared = sources.shared_origin(&selectors, true);
    let used = evidence(&encrypted, "default", SourceUseRole::Payload)?;
    let operands = [used];
    let complete = sources.origin_with_shared(&shared, &operands, true)?;
    let incomplete = sources.origin_with_shared(&shared, &operands, false)?;
    drop(selectors);
    drop(operands);
    sources.compact_record_uses(|| Ok::<(), SourceEvidenceError>(()))?;
    assert_eq!(
        sources.packed_use_count()?,
        SELECTORS + 1,
        "the rebind checks actual packed observations"
    );

    let before = serde_json::to_vec(&sources.freeze()?)?;
    assert_rebind(&sources, &complete, SourceValue::Absent)?;
    assert_rebind(&sources, &incomplete, SourceValue::Unreadable)?;
    assert_eq!(
        serde_json::to_vec(&sources.freeze()?)?,
        before,
        "rebinding never changes or removes observed sources and uses"
    );
    Ok(())
}

fn assert_rebind(sources: &SourceUses, origin: &FieldOrigin, value: SourceValue<()>) -> TestResult {
    let expected = SourcedValue::new(value.clone(), sources.origin_with_origins([origin], true)?);
    let inherited = sources.value_with_origins(value, &[origin])?;
    assert_eq!(
        serde_json::to_vec(&inherited)?,
        serde_json::to_vec(&expected)?,
        "one origin retains the state and exact canonical Full wire bytes"
    );
    assert!(
        Arc::ptr_eq(&inherited.origin().fields, &origin.fields),
        "no independent array of contributor references is retained"
    );
    assert!(
        origin.fields.source_uses_refs.is_shared_unexpanded(),
        "rebinding and serialization both borrow the original shared IDs"
    );
    Ok(())
}

#[test]
fn one_origin_keeps_foreign_and_sealed_errors() -> TestResult {
    let sources = SourceUses::with_compact_use_refs();
    let foreign = SourceUses::with_compact_use_refs();
    let observe = |inventory: &SourceUses| -> TestResult<_> {
        let scope = inventory.observe(SourceInput::Unknown, InputScope::Payload)?;
        let used = evidence(&scope, "variant", SourceUseRole::Selector)?;
        Ok(inventory.origin(&[used], true))
    };
    let local_origin = observe(&sources)?;
    let foreign_origin = observe(&foreign)?;
    assert_eq!(
        local_origin, foreign_origin,
        "foreign authority carries the same locally minted IDs"
    );
    let decoded = FieldOrigin::from_wire(
        local_origin.contains_encrypted_source(),
        local_origin.source_uses_refs().to_vec(),
        true,
    )?;
    for origin in [&foreign_origin, &decoded] {
        assert_eq!(
            sources.value_with_origins(SourceValue::<()>::Absent, &[origin]),
            Err(SourceEvidenceError::ForeignEvidence),
            "equal wire values do not prove original capture authority"
        );
    }

    let empty = sources.origin(&[], true);
    sources.finish_with(|| Ok::<(), SourceEvidenceError>(()))?;
    for origin in [&local_origin, &empty, &foreign_origin] {
        assert_eq!(
            sources.value_with_origins(SourceValue::<()>::Absent, &[origin]),
            Err(SourceEvidenceError::SealedInventory),
            "sealed authority is rejected before resolving either origin or refs"
        );
    }
    Ok(())
}

#[test]
fn one_marker_origin_keeps_compact_profile() -> TestResult {
    let folder = tempfile::tempdir()?;
    let sources = SourceUses::with_provenance_mode(ProvenanceMode::MarkersOnly);
    let scope = archive_scope(folder.path(), &sources, true)?;
    let used = evidence(&scope, "variant", SourceUseRole::Selector)?;
    let origin = sources.origin(&[used], false);
    let expected = SourcedValue::new(
        SourceValue::<()>::Unreadable,
        sources.origin_with_origins([&origin], true)?,
    );
    let bound = sources.value_with_origins(SourceValue::<()>::Unreadable, &[&origin])?;
    assert_eq!(bound, expected, "marker binding preserves capture state");
    assert_eq!(
        serde_json::to_value(bound)?,
        serde_json::json!({"state": "unreadable", "value": null, "containsEncryptedSource": true}),
        "the marker profile emits encryption without detailed origins"
    );
    Ok(())
}
