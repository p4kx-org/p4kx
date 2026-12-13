// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::{ShipSnapshot, ShipSource, with_ships};
use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogRecordSelection};
use p4kx_export::{
    CatalogError, CatalogOptions, CatalogPublicationMode, ExportDiagnosticCode, Kind, build_catalog,
};
use p4kx_extraction::{Archive, Filter, SourceValueState};
use serde_json::Value;

use super::physical_fixture::{
    self, PATCH_BASE_CLASS, PATCH_OWNER_CLASS, PATCH_PEERS, PATCH_VARIANT_CLASS,
};
use super::{EXPORTED_AT, UNIX_EPOCH};
use crate::commodity_v3_fixture::TestResult;
use crate::health_origin_assertions as proof;
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;
use crate::variants_fixture::{self, read_rows};

const SELECTED: &str = "ACAS_Alpha_Edition";
const BASE: &str = "ACAS_Alpha";

#[test]
fn filtered_ship_and_sdk_keep_the_same_original_base_and_sources() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        variants_fixture::write_archive(dir.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let full = normal(&archive, None)?;
    let intended = read_rows::entry(&full, "ships", SELECTED)?;
    let physical = proof::at(intended, "/recordIndex/value")?
        .as_u64()
        .ok_or("the original selected Record index")?;
    let base = read_rows::entry(&full, "ships", BASE)?;
    let base_index = proof::at(base, "/recordIndex/value")?
        .as_u64()
        .ok_or("the original base Record index")?;
    let filter = Filter::new("acas_alpha_edition");
    let filtered = normal(&archive, Some(&filter))?;
    let [selected] = proof::rows(&filtered, "/ships")? else {
        return Err("the path filter should emit only the selected ship".into());
    };
    let full_proof = canonical_variant(&full, intended)?;
    let filtered_proof = canonical_variant(&filtered, selected)?;
    assert_eq!(
        filtered_proof, full_proof,
        "a path filter preserves the complete physical decision and its source receipts"
    );
    let markers = marker_variant(intended)?;
    with_ships(
        &archive,
        CatalogRecordSelection::RecordIndex(u32::try_from(physical)?),
        CatalogLanguageSelection::Selected(&[]),
        None,
        |snapshot| check_sdk(&snapshot, &markers, base_index),
    )?
}

#[test]
fn proved_missing_explicit_patch_excludes_only_its_original_ship() -> TestResult {
    let (_folder, archive) = physical_fixture::open_explicit_patch(None)?;
    let filter = Filter::new(PATCH_PEERS);
    let built = build_catalog(
        &archive,
        CatalogOptions {
            filter: Some(&filter),
            ..CatalogOptions::new(UNIX_EPOCH + EXPORTED_AT)
        }
        .with_full_provenance(),
    )?;
    let catalog: Value = serde_json::from_slice(built.json())?;
    assert_eq!(
        proof::rows(&catalog, "/ships")?.len(),
        2,
        "only healthy peers are emitted"
    );
    let base = read_rows::entry(&catalog, "ships", PATCH_BASE_CLASS)?;
    let base_index = proof::at(base, "/recordIndex/value")?
        .as_u64()
        .ok_or("the physical base Record index")?;
    let variant = read_rows::entry(&catalog, "ships", PATCH_VARIANT_CLASS)?;
    let expected = marker_variant(variant)?;

    verify_original_patch_absence(&archive)?;
    with_ships(
        &archive,
        CatalogRecordSelection::All,
        CatalogLanguageSelection::Selected(&[]),
        None,
        |snapshot| {
            let omitted = sdk_ship(&snapshot, PATCH_OWNER_CLASS)?;
            let decision = omitted.variant_of().ok_or("the excluded Ship decision")?;
            assert_eq!(
                decision.state(),
                SourceValueState::Absent,
                "the exact authored patch is absent"
            );
            assert!(
                decision.origin().source_set_complete(),
                "the exclusion has closed source evidence"
            );
            assert!(
                omitted.variant_failed_source_uses().is_empty(),
                "verified absence is not a failed payload read"
            );
            assert!(
                decision.origin().source_uses_refs().is_empty(),
                "the SDK retains only the original absence marker"
            );
            let variant = sdk_ship(&snapshot, PATCH_VARIANT_CLASS)?;
            check_sdk_row(&snapshot, variant, &expected, base_index)
        },
    )?
}

fn verify_original_patch_absence(archive: &Archive) -> TestResult {
    let full = normal(archive, None)?;
    let owner = read_rows::entry(&full, "ships", PATCH_OWNER_CLASS)?;
    let decision = proof::at(owner, "/variantOf")?;
    assert!(
        proof::uses(&full, decision)?.iter().any(|source| {
            source["role"] == "selector"
                && source.pointer("/location/type").and_then(Value::as_str)
                    == Some("archiveDirectoryPaths")
        }),
        "the original directory provides the negative lookup evidence"
    );
    Ok(())
}

#[test]
fn malformed_explicit_patch_keeps_the_original_cohort_unreadable() -> TestResult {
    let (_folder, archive) = physical_fixture::open_explicit_patch(Some(b"CryXmlB\0not really"))?;
    verify_normal_refusal(&archive)?;
    verify_original_patch_attempt(&archive)?;

    with_ships(
        &archive,
        CatalogRecordSelection::All,
        CatalogLanguageSelection::Selected(&[]),
        None,
        |snapshot| {
            let selected = sdk_ship(&snapshot, PATCH_OWNER_CLASS)?;
            let decision = selected.variant_of().ok_or("the malformed Ship decision")?;
            assert_eq!(
                decision.state(),
                SourceValueState::Unreadable,
                "an attempted malformed patch cannot prove absence"
            );
            assert!(
                !decision.origin().source_set_complete(),
                "the failed payload leaves the sources incomplete"
            );
            assert!(
                selected.variant_failed_source_uses().is_empty()
                    && decision.origin().source_uses_refs().is_empty(),
                "the public Ship marker omits detailed failure references"
            );
            assert_eq!(
                decision.origin().contains_encrypted_source(),
                None,
                "incomplete original scope"
            );
            assert_eq!(
                snapshot.sources().source_inventory().use_count(),
                0,
                "marker inventory"
            );
            Ok(())
        },
    )?
}

fn verify_normal_refusal(archive: &Archive) -> TestResult {
    let filter = Filter::new(PATCH_PEERS);
    let Err(CatalogError::IncompleteExport(refusal)) = build_catalog(
        archive,
        CatalogOptions {
            filter: Some(&filter),
            ..CatalogOptions::new(UNIX_EPOCH + EXPORTED_AT)
        }
        .with_full_provenance(),
    ) else {
        return Err(
            "Normal publication must refuse an unresolved same-definition candidate".into(),
        );
    };
    assert!(
        refusal
            .health()
            .diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.kind == Some(Kind::Ships)
                && diagnostic.code == ExportDiagnosticCode::DerivedProjectionFailure
                && diagnostic
                    .examples()
                    .iter()
                    .any(|example| example.field_text().value() == Some("variantOf"))),
        "the healthy output scope refuses the unresolved variant decision"
    );
    Ok(())
}

fn verify_original_patch_attempt(archive: &Archive) -> TestResult {
    let full = normal(archive, None)?;
    let owner = read_rows::entry(&full, "ships", PATCH_OWNER_CLASS)?;
    let failed = proof::rows(owner, "/variantOf/failedSourceUseRefs")?;
    let inventory = proof::rows(&full, "/provenance/uses")?;
    for id in failed {
        let observation = inventory
            .iter()
            .find(|row| row.get("id") == Some(id))
            .ok_or("the failed original use must resolve in the Full Catalog")?;
        let source = proof::source(&full, observation)?;
        let path = source.pointer("/path/value").and_then(Value::as_str);
        if observation["role"] == "attempted"
            && path.is_some_and(|path| {
                path.replace('\\', "/")
                    .eq_ignore_ascii_case(physical_fixture::PATCH_XML)
            })
        {
            return Ok(());
        }
    }
    Err("the unreadable Full Ship decision must name its actual malformed patch".into())
}

fn sdk_ship<'snapshot, 'source>(
    snapshot: &'snapshot ShipSnapshot<'source>,
    class: &str,
) -> TestResult<&'snapshot ShipSource<'source>> {
    snapshot
        .rows()
        .iter()
        .find(|ship| ship.source().class_name().value().copied() == Some(class))
        .ok_or_else(|| format!("missing physical Ship {class}").into())
}

fn normal(archive: &Archive, filter: Option<&Filter>) -> TestResult<Value> {
    let built = build_catalog(
        archive,
        CatalogOptions {
            filter,
            publication_mode: CatalogPublicationMode::DiagnosticPartial,
            ..CatalogOptions::new(UNIX_EPOCH + EXPORTED_AT)
        }
        .with_full_provenance(),
    )?;
    Ok(serde_json::from_slice(built.json())?)
}

fn canonical_variant(catalog: &Value, row: &Value) -> TestResult<Value> {
    let mut decision = proof::at(row, "/variantOf")?.clone();
    let object = decision
        .as_object_mut()
        .ok_or("the original decision envelope")?;
    let set = object
        .remove("sourceUseSetRef")
        .and_then(|value| value.as_u64())
        .ok_or("the original pooled physical comparison")?;
    object.remove("failedSourceUseRefs");
    let expected = proof::rows(catalog, "/provenance/variantSourceUseSets")?
        .iter()
        .find(|row| row.get("id").and_then(Value::as_u64) == Some(set))
        .ok_or("the selected decision's pooled evidence")?;
    let refs = object
        .get_mut("sourceUsesRefs")
        .and_then(Value::as_array_mut)
        .ok_or("the local original refs")?;
    refs.extend(
        proof::at(expected, "/sourceUsesRefs")?
            .as_array()
            .ok_or("the pooled original refs")?
            .iter()
            .cloned(),
    );
    refs.sort_by(|left, right| left.as_str().cmp(&right.as_str()));
    proof::with_origins(decision, catalog)
}

fn marker_variant(row: &Value) -> TestResult<Value> {
    let mut decision = proof::at(row, "/variantOf")?.clone();
    let object = decision
        .as_object_mut()
        .ok_or("the original decision envelope")?;
    object.remove("sourceUseSetRef");
    object.remove("failedSourceUseRefs");
    project_full_value(&mut decision)?;
    Ok(decision)
}

fn check_sdk(snapshot: &ShipSnapshot<'_>, expected: &Value, base_index: u64) -> TestResult {
    let [ship] = snapshot.rows() else {
        return Err("one selected physical Ship SDK row".into());
    };
    check_sdk_row(snapshot, ship, expected, base_index)
}

fn check_sdk_row(
    snapshot: &ShipSnapshot<'_>,
    ship: &ShipSource<'_>,
    expected: &Value,
    base_index: u64,
) -> TestResult {
    let decision = ship
        .variant_of()
        .ok_or("the canonical Ship route compares variants")?;
    assert_eq!(
        decision.state(),
        SourceValueState::Present,
        "the SDK locates the true unfiltered winner"
    );
    let target = decision.value().ok_or("the physical base source")?;
    assert_eq!(
        target.target_record_index().value().copied().map(u64::from),
        Some(base_index),
        "the winner is the physical Record outside the requested output"
    );
    assert!(
        ship.variant_failed_source_uses().is_empty(),
        "complete winning input scope contains no failed accesses"
    );
    assert_marker_inventory(snapshot.sources().source_inventory());
    let actual = serde_json::to_value(decision)?;
    assert_eq!(
        actual, *expected,
        "the SDK returns the same resolved variant, physical owner and marker"
    );
    Ok(())
}
