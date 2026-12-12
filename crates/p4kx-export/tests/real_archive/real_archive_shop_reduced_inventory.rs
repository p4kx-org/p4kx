// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::shops::{
    InventoryLines, ShopInventoryDefinition, ShopInventoryDocument, ShopInventorySelection,
    ShopInventorySnapshot, ShopInventoryString, ShopInventoryToken, read_shop_inventories,
};
use p4kx_export::{ExportEntryCounts, catalog_queries::DatasetAvailability};
use p4kx_extraction::{Archive, DecimalU64, Entry, SourceValueState, SourcedValue};
use serde::Serialize;
use serde_json::Value;
use serde_json::value::RawValue;

use super::{Cell, OrderedRows, TestResult, check_sources, run};

const ROWS: usize = 119;
const EMPTY_DOCUMENTS: usize = 1;
const ROOT: &str = "data\\scripts\\shopinventories\\";

#[test]
#[ignore = "installed LIVE 13220821 Archive: verify selected reduced Shop inventory documents"]
fn installed_reduced_shop_inventory_documents_digest() -> TestResult {
    run("inventories", digest_inventories)
}

fn digest_inventories(archive: &Archive) -> TestResult<Value> {
    let snapshot = read_shop_inventories(archive, ShopInventorySelection::All, None)?;
    verify_coverage(archive, &snapshot)?;

    let mut admitted: Vec<_> = archive
        .entries()
        .iter()
        .filter_map(admitted_entry)
        .collect();
    admitted.sort_unstable_by(|(left, a), (right, b)| {
        left.cmp(right).then_with(|| a.index().cmp(&b.index()))
    });
    if admitted.len() != ROWS {
        return Err("the independently selected LIVE Shop inventory census has changed".into());
    }
    let mut witness = OrderedRows::default();
    let mut empty_documents = 0;
    for ((path, entry), row) in admitted.iter().zip(&snapshot.rows) {
        let identity = row.identity();
        let entry_index = u32::try_from(entry.index())?;
        if identity.entry_index() != entry_index
            || identity.normalized_path().value() != Some(path)
            || identity.source_path().value().map(String::as_str) != Some(entry.path())
            || !identity.normalized_path().origin().source_set_complete()
            || !identity.source_path().origin().source_set_complete()
        {
            return Err("the SDK row does not match the admitted physical inventory Entry".into());
        }

        let document = row.document();
        let zero_bytes = entry.uncompressed_size() == 0;
        if !document.origin().source_set_complete()
            || document.origin().contains_encrypted_source().is_none()
            || (zero_bytes && document.state() != SourceValueState::Absent)
            || (!zero_bytes && document.state() != SourceValueState::Present)
        {
            return Err("the inventory document does not match its verified source state".into());
        }
        if zero_bytes {
            empty_documents += 1;
        }
        witness.write(&(path, entry_index), &inventory_wire(row)?)?;
    }
    if empty_documents != EMPTY_DOCUMENTS {
        return Err("the exact LIVE empty inventory census has changed".into());
    }
    Ok(serde_json::json!({
        "rows": witness.finish_count(ROWS)?,
        "availability": snapshot.availability,
        "coverage": { "directoryComplete": true, "entries": snapshot.coverage.entries },
        "documentStates": { "present": ROWS - empty_documents, "absent": empty_documents },
    }))
}

fn verify_coverage(archive: &Archive, snapshot: &ShopInventorySnapshot) -> TestResult {
    let coverage = &snapshot.coverage;
    let expected = ExportEntryCounts {
        selected: ROWS,
        read_successful: ROWS,
        projected: ROWS,
        ..ExportEntryCounts::default()
    };
    if snapshot.build.as_ref() != archive.build()
        || !matches!(snapshot.availability, DatasetAvailability::Available)
        || !coverage.directory.source_set_complete()
        || coverage.entries != expected
        || !coverage.failures.is_empty()
        || snapshot.rows.len() != ROWS
    {
        return Err(
            "the inventory witness requires exact, complete LIVE directory and body coverage"
                .into(),
        );
    }
    check_sources(&snapshot.source_inventory, &coverage.entries)
}

fn admitted_entry(entry: &Entry) -> Option<(String, &Entry)> {
    let path = entry
        .path()
        .trim_start_matches(['/', '\\'])
        .replace('/', "\\")
        .to_ascii_lowercase();
    let stem = path.strip_prefix(ROOT)?.strip_suffix(".json")?;
    (!stem.is_empty() && !stem.contains('\\')).then_some((path, entry))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InventoryWire<'source> {
    entry_index: u32,
    source_path: Cell<&'source String>,
    normalized_path: Cell<&'source String>,
    document: Cell<Document<'source>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Document<'source> {
    shop_id: Cell<&'source ShopInventoryString>,
    inventory: Cell<Lines<'source>>,
    collection: Cell<Collection<'source>>,
}

#[derive(Serialize)]
struct Collection<'source> {
    inventory: Cell<Lines<'source>>,
}

type Lines<'source> = Vec<Cell<Line<'source>>>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Line<'source> {
    id: Cell<Identifier<'source>>,
    buy_price: Cell<&'source RawValue>,
    sell_price: Cell<&'source RawValue>,
    current_inventory: Cell<&'source RawValue>,
    max_inventory: Cell<&'source RawValue>,
}

#[derive(Serialize)]
struct Identifier<'source> {
    alternatives: Cell<Vec<Cell<&'source ShopInventoryString>>>,
}

fn inventory_wire(row: &ShopInventoryDefinition) -> TestResult<InventoryWire<'_>> {
    let identity = row.identity();
    Ok(InventoryWire {
        entry_index: identity.entry_index(),
        source_path: Cell::read(identity.source_path()),
        normalized_path: Cell::read(identity.normalized_path()),
        document: Cell::read(row.document()).try_project(|document| {
            let fields = document.fields();
            Ok(Document {
                shop_id: string_at(document, fields.shop_id())?,
                inventory: lines(document, fields.inventory())?,
                collection: Cell::read(fields.collection()).try_project(|collection| {
                    Ok(Collection {
                        inventory: lines(document, collection.inventory())?,
                    })
                })?,
            })
        })?,
    })
}

fn lines<'source>(
    document: &'source ShopInventoryDocument,
    inventory: &'source SourcedValue<InventoryLines>,
) -> TestResult<Cell<Lines<'source>>> {
    Cell::read(inventory).try_project(|rows| {
        rows.iter()
            .map(|row| {
                Cell::read(row).try_project(|line| {
                    let id = Cell::read(line.id()).try_project(|identifier| {
                        let alternatives =
                            Cell::read(identifier.alternatives()).try_project(|slots| {
                                slots.iter().map(|slot| string_at(document, slot)).collect()
                            })?;
                        Ok(Identifier { alternatives })
                    })?;
                    Ok(Line {
                        id,
                        buy_price: number_at(document, line.buy_price())?,
                        sell_price: number_at(document, line.sell_price())?,
                        current_inventory: number_at(document, line.current_inventory())?,
                        max_inventory: number_at(document, line.max_inventory())?,
                    })
                })
            })
            .collect()
    })
}

fn string_at<'source>(
    document: &'source ShopInventoryDocument,
    address: &SourcedValue<DecimalU64>,
) -> TestResult<Cell<&'source ShopInventoryString>> {
    resolve_token(document, address, |token| match token {
        ShopInventoryToken::String { value } => Ok(value),
        _ => Err("the selected inventory address does not contain a string".into()),
    })
}

fn number_at<'source>(
    document: &'source ShopInventoryDocument,
    address: &SourcedValue<DecimalU64>,
) -> TestResult<Cell<&'source RawValue>> {
    resolve_token(document, address, |value| match value {
        ShopInventoryToken::Number { token } => Ok(serde_json::from_str(token)?),
        _ => Err("the selected inventory address does not contain a number".into()),
    })
}

fn resolve_token<'source, T>(
    document: &'source ShopInventoryDocument,
    address: &SourcedValue<DecimalU64>,
    decode: impl FnOnce(&'source ShopInventoryToken) -> TestResult<T>,
) -> TestResult<Cell<T>> {
    let reference = Cell::read(address);
    let Some(index) = reference.value else {
        return Ok(Cell {
            state: reference.state,
            value: None,
            contains_encrypted_source: reference.contains_encrypted_source,
        });
    };
    let token = document
        .source()
        .values()
        .get(usize::try_from(index.get())?)
        .ok_or("the selected inventory address is outside the document")?;
    let value = token
        .value()
        .ok_or("the selected inventory address has no readable token")?;
    let sources = [
        reference.contains_encrypted_source,
        token.origin().contains_encrypted_source(),
    ];
    let marker = if sources.contains(&Some(true)) {
        Some(true)
    } else if sources == [Some(false); 2] {
        Some(false)
    } else {
        None
    };
    Ok(Cell {
        state: reference.state,
        value: Some(decode(value)?),
        contains_encrypted_source: marker,
    })
}
