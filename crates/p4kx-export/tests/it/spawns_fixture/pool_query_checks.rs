// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;
use std::error::Error;

use crate::sdk_fixture_catalogs::FixtureCatalogs;
use p4kx_export::catalog_queries::{CanonicalText, GameTextRef, PublishedNpcPool};
use p4kx_extraction::SourceLocation;
use serde::Serialize;
use serde_json::Value;

pub(super) fn registered_pool_rows<'catalog>(
    catalog: &'catalog Value,
    contexts: &[Value],
    path: &str,
    kind: &str,
) -> Result<Vec<&'catalog Value>, Box<dyn Error>> {
    let member = if kind == "location" { "query" } else { "pool" };
    let mut ids = BTreeSet::new();
    for context in contexts {
        let registrations = context["spawnPools"]
            .as_array()
            .ok_or("producer pool registrations")?;
        for registration in registrations {
            let result = &registration["result"];
            if result["type"].as_str() == Some(kind) && result["empty"] != true {
                let id = result[member]["value"]
                    .as_str()
                    .ok_or("producer pool GUID")?;
                ids.insert(id);
            }
        }
    }
    let rows = catalog
        .pointer(path)
        .and_then(Value::as_array)
        .ok_or("producer pool rows")?;
    Ok(rows
        .iter()
        .filter(|row| row["guid"].as_str().is_some_and(|id| ids.contains(id)))
        .collect())
}

pub(super) fn check_npc_name(
    catalogs: &FixtureCatalogs,
    pools: &[PublishedNpcPool],
    texts: &[CanonicalText<'_, GameTextRef>],
    winner: u32,
) -> Result<(), Box<dyn Error>> {
    let [pool] = pools else {
        return Err("one selected NPC pool".into());
    };
    let name = pool
        .groups
        .first()
        .and_then(|group| group.options.first())
        .and_then(|option| option.embedded_name.as_ref())
        .ok_or("selected authored NPC name")?;
    let reference = name
        .given_name
        .value()
        .ok_or("protected NPC name reference")?;
    let row = texts
        .iter()
        .find(|row| row.id().value() == Some(reference))
        .ok_or("protected name in the same query")?;
    check_game_text(&catalogs.markers, row)?;
    let origin = name.given_name.origin();
    assert_eq!(
        origin.contains_encrypted_source(),
        Some(true),
        "protected NPC name marked encrypted"
    );
    assert!(
        origin.source_uses_refs().is_empty(),
        "marker name excludes detailed source IDs"
    );
    assert_selected_name_owner(catalogs, &serde_json::to_value(pool.guid)?, winner)
}

fn assert_selected_name_owner(
    catalogs: &FixtureCatalogs,
    guid: &Value,
    winner: u32,
) -> Result<(), Box<dyn Error>> {
    let expected = catalogs
        .markers
        .pointer("/contractNpcSpawns")
        .and_then(Value::as_array)
        .ok_or("canonical NPC pools")?;
    let position = expected
        .iter()
        .position(|row| row.get("guid") == Some(guid))
        .ok_or("selected NPC pool in producer")?;
    let field = format!("/contractNpcSpawns/{position}/groups/0/options/0/embeddedName/givenName");
    let mut observed = false;
    for used in catalogs.contributors(&field)? {
        if let SourceLocation::Subresource {
            namespace, indices, ..
        } = used.location()
            && namespace == "dataforgeValue"
        {
            assert_eq!(
                indices.first(),
                Some(&u64::from(winner)),
                "the canonical physical owner supplied the selected name"
            );
            observed = true;
        }
    }
    assert!(
        observed,
        "the selected name has a physical DataForge contributor"
    );
    Ok(())
}

fn check_game_text(catalog: &Value, actual: &impl Serialize) -> Result<(), Box<dyn Error>> {
    let encoded = serde_json::to_value(actual)?;
    let id = encoded
        .pointer("/id/value")
        .and_then(Value::as_str)
        .ok_or("SDK protected name ID")?;
    let catalog_texts = catalog["texts"]["gameTexts"]
        .as_array()
        .ok_or("producer game texts")?;
    let producer = catalog_texts
        .iter()
        .find(|row| row.pointer("/id/value").and_then(Value::as_str) == Some(id))
        .ok_or("matching producer protected name")?;
    assert_eq!(
        encoded.pointer("/key/value"),
        producer.pointer("/key/value")
    );
    let local = encoded
        .pointer("/translations/value")
        .and_then(Value::as_object)
        .ok_or("SDK protected name languages")?;
    let expected = producer
        .pointer("/translations/value")
        .and_then(Value::as_object)
        .ok_or("producer protected name languages")?;
    assert_eq!(local.len(), expected.len());
    for (language, forms) in local {
        let expected_forms = expected.get(language).ok_or("producer locale")?;
        for path in ["/sourceText/value", "/displayText/value"] {
            assert_eq!(forms.pointer(path), expected_forms.pointer(path));
        }
    }
    Ok(())
}
