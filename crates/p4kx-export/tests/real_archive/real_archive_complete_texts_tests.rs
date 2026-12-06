// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_export::{CatalogOptions, CatalogPublicationMode};
use serde::de::DeserializeSeed as _;
use serde_json::{Value, json};

use super::{TestResult, Texts, owners};
use crate::commodity_v3_fixture::{self as source, DcbOrigin};
use crate::consumable_fixture;

fn cell(value: &Value) -> Value {
    json!({"state": "present", "value": value, "containsEncryptedSource": false})
}

fn text(prefix: &str, key: &str) -> Value {
    let id = format!("{prefix}:{}:{key}", key.len());
    let forms = json!({
        "sourceText": cell(&json!("raw")),
        "displayText": cell(&json!("display")),
    });
    json!({
        "id": cell(&json!(id)),
        "key": cell(&json!(key)),
        "translations": cell(&json!({"en": forms, "de": forms})),
    })
}

fn full(mut row: Value) -> Value {
    fn attach(value: &mut Value) {
        if let Some(fields) = value.as_object_mut() {
            if let Some(marker) = fields.get("containsEncryptedSource") {
                fields.insert(
                    "sourceSetComplete".to_owned(),
                    Value::Bool(!marker.is_null()),
                );
                fields.insert("sourceUsesRefs".to_owned(), json!(["fixture"]));
            }
            for child in fields.values_mut() {
                attach(child);
            }
        }
    }
    attach(&mut row);
    row
}

#[test]
fn component_texts_match_full_subtype_names_and_effect_descriptions() -> TestResult {
    let (_folder, archive) = source::open(&consumable_fixture::database(), DcbOrigin::Encrypted)?;
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..source::options()
    };
    let built = p4kx_export::build_catalog(&archive, options.with_full_provenance())?;
    let mut catalog: Value = serde_json::from_slice(built.json())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let mut texts = Texts::new();
    owners::component_texts(&session.parsed(None)?, &mut texts)?;
    for (rows, key) in [
        (&texts.public, "@resource_name"),
        (&texts.game, "@own_description"),
    ] {
        assert!(rows.by_key.contains_key(key), "missing subtype key {key}");
        let full = catalog.pointer_mut(rows.path).ok_or("Full text array")?;
        rows.deserialize(full.take())?;
    }
    Ok(())
}

#[test]
fn overlapping_snapshots_merge_each_marker_in_either_order() -> TestResult {
    let mut first = text("text", "Ä");
    first["translations"]["value"]["en"]["displayText"]["containsEncryptedSource"] = Value::Null;
    first["translations"]["value"]["de"]["sourceText"]["containsEncryptedSource"] = Value::Null;
    let mut second = text("text", "Ä");
    second["translations"]["value"]["de"]["sourceText"]["containsEncryptedSource"] =
        Value::Bool(true);
    second["id"]["containsEncryptedSource"] = Value::Bool(true);
    let mut merged = second.clone();
    merged["translations"]["value"]["en"]["displayText"]["containsEncryptedSource"] = Value::Null;
    for pair in [[&first, &second], [&second, &first]] {
        let mut texts = Texts::new();
        for row in pair {
            texts.game.add(&[row])?;
        }
        texts.public.add(&[text("name", "Ä")])?;
        assert_eq!(
            texts.game.deserialize(json!([full(merged.clone())]))?,
            1,
            "one shared game text"
        );
        assert_eq!(
            texts.public.deserialize(json!([full(text("name", "Ä"))]))?,
            1,
            "separate public name"
        );
        assert!(
            texts
                .game
                .deserialize(json!([full(second.clone())]))
                .is_err(),
            "unknown nested marker must survive"
        );
    }
    Ok(())
}

#[test]
fn rejects_conflicting_snapshots_and_invalid_identity() -> TestResult {
    let first = text("text", "A");
    for (path, value) in [
        ("/translations/value/en/displayText/state", json!("absent")),
        (
            "/translations/value/en/sourceText/value",
            json!("different"),
        ),
        ("/translations/value", json!({})),
        ("/id/value", json!("name:1:A")),
    ] {
        let mut texts = Texts::new();
        texts.game.add(&[&first])?;
        let mut conflict = first.clone();
        *conflict.pointer_mut(path).ok_or("fixture path")? = value;
        assert!(texts.game.add(&[conflict]).is_err(), "conflict at {path}");
    }
    assert!(
        Texts::new().game.add(&[&first, &first]).is_err(),
        "duplicate in one snapshot"
    );
    assert!(
        Texts::new().game.add(&[text("text", "B"), first]).is_err(),
        "unordered snapshot"
    );
    assert!(
        Texts::new().game.add(&[text("name", "A")]).is_err(),
        "wrong domain"
    );
    Ok(())
}

#[test]
fn retained_arrays_require_exact_order_full_origins_and_every_row() -> TestResult {
    let mut texts = Texts::new();
    let a = text("name", "A");
    let b = text("name", "a");
    texts.public.add(&[&a, &b])?;
    let first = full(a.clone());
    let last = full(b);
    assert_eq!(
        texts.public.deserialize(json!([first, last]))?,
        2,
        "case-sensitive keys"
    );
    let mut changed = last.clone();
    changed["translations"]["value"]["de"]["sourceText"]["value"] = json!("different");
    let mut missing = last.clone();
    missing["translations"]["value"]["de"]["displayText"]
        .as_object_mut()
        .ok_or("fixture cell")?
        .remove("containsEncryptedSource");
    for rows in [
        json!([first]),
        json!([first, last, last]),
        json!([last, first]),
        json!([first, first]),
        json!([first, changed]),
        json!([first, missing]),
        json!([a, last]),
    ] {
        assert!(
            texts.public.deserialize(rows).is_err(),
            "incomplete or different Full rows must fail"
        );
    }
    Ok(())
}
