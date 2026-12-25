// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use serde_json::Value;

use crate::{
    InputScope, SourceEvidenceError, SourceInput, SourceInventory, SourceInventorySelection,
    SourceLocation, SourceScope, SourceUse, SourceUseRef, SourceUseRole, SourceUses,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn selected_live_and_packed_uses_preserve_wire_order_without_expanding_inventory() -> TestResult {
    let sources = SourceUses::with_compact_coordinates();
    let scope = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
    let packed = observe(&scope, 1)?;
    let live = observe(&scope, 2)?;
    observe(&scope, 3)?;
    let packed_ref = packed.reference().clone();
    let live_ref = live.reference().clone();
    let mut expected = [
        (
            packed_ref.as_str(),
            serde_json::to_value(packed.description())?,
        ),
        (live_ref.as_str(), serde_json::to_value(live.description())?),
    ];
    expected.sort_by_key(|(reference, _)| *reference);
    let expected = Value::Array(expected.into_iter().map(|(_, row)| row).collect());
    drop(packed);
    sources.compact_record_uses(|| Ok::<(), SourceEvidenceError>(()))?;
    assert_eq!(
        sources.packed_use_count()?,
        2,
        "packed includes the unselected control"
    );
    let snapshot = sources.freeze()?;
    let sealed = sources.finish_with(|| Ok::<(), SourceEvidenceError>(()))?;
    for inventory in [&snapshot, &sealed] {
        let chosen = inventory.select_uses([&live_ref, &packed_ref, &live_ref])?;
        let wire = serde_json::to_value(&chosen)?;
        assert_eq!(
            wire.get("uses"),
            Some(&expected),
            "ordered selected wire uses"
        );
        assert_eq!(
            chosen.iter_sources().len(),
            1,
            "only the selected physical source"
        );
        assert_eq!(
            chosen.iter_uses().len(),
            2,
            "repeated requests reuse the same use"
        );
        assert!(
            inventory.uses.0.expanded.get().is_none()
                && inventory.uses.0.contiguous.get().is_none(),
            "a keyed selection never expands unrelated packed rows",
        );
    }
    Ok(())
}

#[test]
fn visiting_packed_and_live_uses_preserves_order_without_expanding() -> TestResult {
    let sources = SourceUses::with_compact_coordinates();
    let scope = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
    let observations = [
        observe(&scope, 1)?,
        observe(&scope, 2)?,
        observe(&scope, 3)?,
    ];
    let mut ordered = observations.iter().collect::<Vec<_>>();
    ordered.sort_unstable_by(|left, right| left.reference().cmp(right.reference()));
    let mut expected = Vec::new();
    for used in ordered {
        expected.push(serde_json::to_value(used.description())?);
    }
    let [first, live, last] = observations;
    drop([first, last]);
    sources.compact_record_uses(|| Ok::<(), SourceEvidenceError>(()))?;
    assert_eq!(
        sources.packed_use_count()?,
        2,
        "the fixture has one live use between two packed uses"
    );
    let snapshot = sources.freeze()?;
    let sealed = sources.finish_with(|| Ok::<(), SourceEvidenceError>(()))?;
    drop(live);
    for inventory in [&snapshot, &sealed] {
        assert_visit(inventory, &expected)?;
    }
    Ok(())
}

fn assert_visit(inventory: &SourceInventory, expected: &[Value]) -> TestResult {
    let mut actual = Vec::new();
    inventory.visit_uses(|used| -> Result<(), serde_json::Error> {
        actual.push(serde_json::to_value(used)?);
        Ok(())
    })?;
    assert_eq!(
        actual, expected,
        "the transient rows are the exact ordered wire evidence"
    );
    let mut calls = 0;
    let stopped = inventory.visit_uses(|_| {
        calls += 1;
        Err("stop")
    });
    assert_eq!(
        stopped,
        Err("stop"),
        "the visitor's error is returned unchanged"
    );
    assert_eq!(calls, 1, "an error prevents a visit to later source uses");
    assert!(
        inventory.uses.0.expanded.get().is_none() && inventory.uses.0.contiguous.get().is_none(),
        "callback visitation never fills either owning materialization cache"
    );
    Ok(())
}

#[test]
fn foreign_use_with_the_same_text_is_rejected_even_after_a_valid_reference() -> TestResult {
    let sources = SourceUses::with_compact_coordinates();
    let scope = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
    let actual = observe(&scope, 7)?;
    let foreign = SourceUses::with_compact_coordinates();
    let foreign_scope = foreign.observe(SourceInput::Unknown, InputScope::Payload)?;
    let forged = observe(&foreign_scope, 7)?;
    assert_eq!(
        actual.reference(),
        forged.reference(),
        "the authorities reuse the same wire text"
    );
    let actual_ref = actual.reference().clone();
    drop(actual);
    let inventory = sources.finish_with(|| Ok::<(), SourceEvidenceError>(()))?;
    assert!(
        matches!(
            inventory.select_uses([&actual_ref, forged.reference()]),
            Err(SourceEvidenceError::ForeignEvidence)
        ),
        "deduplication cannot admit a foreign use with the same wire ID",
    );
    Ok(())
}

#[test]
fn selection_borrows_packed_rows_until_iteration() -> TestResult {
    let sources = SourceUses::with_compact_coordinates();
    let scope = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
    let first = observe(&scope, 1)?;
    let live = observe(&scope, 2)?;
    let last = observe(&scope, 3)?;
    let omitted = observe(&scope, 4)?;
    let references = [first.reference().clone(), last.reference().clone()];
    let omitted_id = omitted.reference().clone();
    drop([first, last, omitted]);
    sources.compact_record_uses(|| Ok::<(), SourceEvidenceError>(()))?;
    let snapshot = sources.freeze()?;
    let sealed = sources.finish_with(|| Ok::<(), SourceEvidenceError>(()))?;
    assert_eq!(
        snapshot.uses.0.packed.len(),
        3,
        "all but the live control are packed"
    );
    let [first, last] = &references;
    let selected_id = first
        .registered_text()
        .ok_or("registered packed reference")?;
    let other_id = omitted_id
        .registered_text()
        .ok_or("unselected packed reference")?;
    for inventory in [&snapshot, &sealed] {
        let before = Arc::strong_count(selected_id);
        let other = Arc::strong_count(other_id);
        let selected = inventory.select_uses([last, live.reference(), first, last])?;
        assert_eq!(
            Arc::strong_count(selected_id),
            before,
            "selection borrows packed IDs"
        );
        let wire = serde_json::to_vec(&selected)?;
        assert_selected_companion(&selected, &wire)?;
        assert_eq!(
            Arc::strong_count(selected_id),
            before,
            "serialization drops transient rows"
        );
        assert_selected_rows(&selected, &references, &live)?;
        assert_eq!(
            Arc::strong_count(other_id),
            other,
            "unselected rows stay packed"
        );
        assert_eq!(
            serde_json::to_vec(&selected)?,
            wire,
            "iteration leaves the wire unchanged"
        );
    }
    Ok(())
}

fn assert_selected_companion(selected: &SourceInventorySelection<'_>, wire: &[u8]) -> TestResult {
    use crate::OriginArtifactBinding;
    use crate::origin_companion;

    let mut bytes = Vec::new();
    origin_companion::write_selected_origin_companion(
        &mut bytes,
        &OriginArtifactBinding::Directory,
        selected,
        [],
    )?;
    let rows = serde_json::Deserializer::from_slice(&bytes)
        .into_iter::<Value>()
        .collect::<Result<Vec<_>, _>>()?;
    let footer = rows.last().ok_or("missing companion footer")?;
    assert_eq!(
        footer.get("sourceUses").and_then(Value::as_str),
        Some("3"),
        "three selected uses"
    );
    let uses = Value::Array(
        rows.iter()
            .filter_map(|row| row.get("sourceUse").cloned())
            .collect(),
    );
    let expected: Value = serde_json::from_slice(wire)?;
    assert_eq!(
        expected.get("uses"),
        Some(&uses),
        "mixed rows preserve wire order"
    );
    Ok(())
}

fn assert_selected_rows(
    selected: &SourceInventorySelection<'_>,
    [first, last]: &[SourceUseRef; 2],
    live: &SourceUse,
) -> TestResult {
    let mut rows = selected.iter_uses();
    assert_eq!(rows.len(), 3, "the selection contains distinct IDs");
    let head = rows.next().ok_or("first packed row")?;
    assert_eq!(head.id(), first, "first packed ID");
    assert_eq!(rows.len(), 2, "the exact length follows consumption");
    let retained = rows.next().ok_or("live row")?;
    assert!(
        std::ptr::eq(retained, live.description()),
        "the live row stays borrowed"
    );
    assert_eq!(
        rows.next().ok_or("last packed row")?.id(),
        last,
        "last packed ID"
    );
    assert!(rows.next().is_none(), "no extra rows");
    let repeated = selected.iter_uses().next().ok_or("repeated packed row")?;
    assert!(
        std::ptr::eq(head, repeated),
        "iteration reuses the cached description"
    );
    Ok(())
}

#[test]
fn selection_rejects_decoded_ids_even_after_matching_live_and_packed_ids() -> TestResult {
    let sources = SourceUses::with_compact_coordinates();
    let scope = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
    let packed = observe(&scope, 1)?;
    let live = observe(&scope, 2)?;
    let packed_id = packed.reference().clone();
    drop(packed);
    let inventory = sources.finish_with(|| Ok::<(), SourceEvidenceError>(()))?;
    for id in [&packed_id, live.reference()] {
        let decoded = SourceUseRef::decoded(id.as_str().into());
        assert!(
            matches!(
                inventory.select_uses([id, &decoded]),
                Err(SourceEvidenceError::ForeignEvidence)
            ),
            "a decoded duplicate has no original allocation"
        );
    }
    Ok(())
}

fn observe(scope: &SourceScope, record_index: u32) -> Result<SourceUse, SourceEvidenceError> {
    scope.at(
        SourceLocation::DataForge {
            record_index,
            field: "field".into(),
        },
        SourceUseRole::Payload,
    )
}
