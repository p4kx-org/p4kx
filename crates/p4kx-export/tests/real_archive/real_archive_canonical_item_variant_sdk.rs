// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;

use p4kx_export::catalog_queries::equipment::ItemSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, Checksum, DataForge, DataForgeEntry, Guid, SourceValueState};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::equipment_input::{dataforge, with_archive};
#[path = "canonical_item_producer_proof.rs"]
mod producer;
use super::{complete, literal_filter};
use crate::real_archive_catalog_table_parity::{TestResult, wire_row};
use crate::real_archive_verification::print_line;

const TABLE: &str = "/items";

struct Selection {
    owner: u32,
    owner_path: String,
    base: u32,
    base_path: String,
}

impl Selection {
    fn configured() -> TestResult<Self> {
        let owner = original_index("P4KX_ITEM_VARIANT_RECORD")?;
        let owner_path = original_path("P4KX_ITEM_VARIANT_RECORD_PATH")?;
        let base = original_index("P4KX_ITEM_VARIANT_BASE_RECORD")?;
        let base_path = original_path("P4KX_ITEM_VARIANT_BASE_RECORD_PATH")?;
        if owner == base || owner_path == base_path {
            return Err(
                "the selected Item and its external base must be physically distinct".into(),
            );
        }
        Ok(Self {
            owner,
            owner_path,
            base,
            base_path,
        })
    }

    fn authenticate(&self, input: &DataForgeEntry) -> TestResult<OriginalGuids> {
        let forge = input.open().map_err(|_| "parse the bound Item DataForge")?;
        let owner = bind(&forge, self.owner, &self.owner_path)?;
        let base = bind(&forge, self.base, &self.base_path)?;
        if owner == base {
            return Err("an Item and its external base must have distinct GUIDs".into());
        }
        Ok(OriginalGuids { owner, base })
    }
}

fn original_index(variable: &str) -> TestResult<u32> {
    env::var(variable)
        .ok()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| "configure the private physical Item and base indices".into())
}

fn original_path(variable: &str) -> TestResult<String> {
    let path = env::var(variable).map_err(|_| "configure the two original Item paths")?;
    if path.is_empty() || path.contains(['*', '?']) {
        return Err("the nominated original Item paths must be literal".into());
    }
    Ok(path)
}

fn bind(forge: &DataForge<'_>, index: u32, path: &str) -> TestResult<Guid> {
    let record = forge
        .record(index)
        .ok_or("a nominated physical Item Record is absent")?;
    let found = record
        .record_path()
        .map_err(|_| "a nominated physical Item path is unreadable")?;
    if found != path
        || record.type_name().ok() != Some(p4kx_assembly::ENTITY_TYPE)
        || !forge
            .records_at_path(path)
            .map(|original| original.index())
            .eq([index])
    {
        return Err("a nominated Item path does not bind to one exact physical Entity".into());
    }
    Ok(record.guid())
}

struct OriginalGuids {
    owner: Guid,
    base: Guid,
}

#[test]
#[ignore = "real Archive: run one physical Item variant cold in its own measured process"]
fn installed_canonical_item_variant_cold_query() -> TestResult {
    with_archive(|archive| {
        let selection = Selection::configured()?;
        let input = dataforge(archive)?;
        let selected = query(archive, &input, &selection)?;
        report("cold", &selected)
    })
}

#[test]
#[ignore = "real Archive: compare one physical Item variant with its exact Normal scope"]
fn installed_canonical_item_variant_matches_exact_scoped_normal_producer() -> TestResult {
    with_archive(|archive| {
        let selection = Selection::configured()?;
        let input = dataforge(archive)?;
        let expected = query(archive, &input, &selection)?;
        let filter = literal_filter(&input, selection.owner)?;
        producer::verify(archive, &input, &filter, &expected, selection.base)?;
        report("parity", &expected)
    })
}

fn query(archive: &Archive, input: &DataForgeEntry, selection: &Selection) -> TestResult<Value> {
    let guids = selection.authenticate(input)?;
    let session = CatalogQuerySession::from_entry(
        archive,
        input,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let selected = session
        .with_items(
            CatalogRecordSelection::RecordIndex(selection.owner),
            None,
            |snapshot| take_snapshot(archive, selection, &guids, &snapshot),
        )
        .map_err(|_| "the canonical Item query did not complete")??;
    Ok(selected)
}

fn take_snapshot(
    archive: &Archive,
    selection: &Selection,
    guids: &OriginalGuids,
    snapshot: &ItemSnapshot<'_>,
) -> TestResult<Value> {
    if snapshot.build() != archive.build()
        || !complete(snapshot.coverage())
        || !snapshot.requested_languages().is_empty()
        || !snapshot.available_languages().is_empty()
        || !snapshot.localization_notes().is_empty()
        || !snapshot.public_names().is_empty()
        || !snapshot.game_texts().is_empty()
    {
        return Err(
            "canonical Item requires complete same-Build coverage and no presentation text".into(),
        );
    }
    let [item] = snapshot.rows() else {
        return Err("exactly one nominated physical Item is required".into());
    };
    let header = item.source().source();
    if header.record_index().value() != Some(&selection.owner)
        || header.record_path().value().copied() != Some(selection.owner_path.as_str())
        || header.guid().value() != Some(&guids.owner)
    {
        return Err("the selected Item differs from the retained physical Record".into());
    }
    let target = item
        .variant_of()
        .value()
        .ok_or("present original Item variant")?;
    if item.variant_of().state() != SourceValueState::Present
        || !item.variant_of().origin().source_set_complete()
        || target.target_record_index().value() != Some(&selection.base)
        || target.guid().value() != Some(&guids.base)
    {
        return Err("the Item marker does not bind the exact external base".into());
    }
    let proof = snapshot.provenance();
    if proof.inventory().use_count() != 0
        || proof.inventory().source_count() != 0
        || !proof.variant_source_use_sets().is_empty()
        || item.variant_source_use_set_ref().is_some()
        || !item.variant_failed_source_uses().is_empty()
    {
        return Err("the public Item query retained detailed provenance".into());
    }
    wire_row(item)
}

fn report(phase: &str, item: &Value) -> TestResult {
    let wire = serde_json::to_vec(item)?;
    let digest = Checksum::Sha256(Sha256::digest(wire).into()).hex();
    print_line(&format!(
        "Canonical Item {phase} rows=1 variant=present digest={digest}"
    ));
    Ok(())
}
