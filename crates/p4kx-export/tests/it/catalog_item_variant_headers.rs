// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::ItemSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_export::{CatalogPublicationMode, build_catalog};
use p4kx_extraction::{
    Archive, DataForge, DataForgeError, SourceInventory, SourceLocation, SourceUseDescription,
    SourceUseRole, SourceValueState,
};
use p4kx_testkit::{TestRecord, TestStruct, TestType};
use serde_json::{Value, json};

use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as proof;
use crate::sdk_fixture_catalogs::assert_marker_inventory;
use crate::variants_fixture::item_rank as fixture;

#[path = "catalog_fleet_headers.rs"]
mod fleet_headers;

const CANDIDATE_INDEX: u32 = 5;
const CANDIDATE_GUID: u128 = 0x2000_0000_0000_4000_8000_0000_0000_0110;
const NON_ITEM: &str = "FixtureVariantNonItem";
const ENTITY: &str = "EntityClassDefinition";
const ITEM_PATH: &str = "libs/foundry/records/entities/scitem/fixture_header.xml";
const OUTSIDE_PATH: &str = "fixture/variant_header.xml";

#[derive(Clone, Copy)]
enum Fault {
    FileName,
    SourceType,
}

impl Fault {
    const fn field(self) -> &'static str {
        match self {
            Self::FileName => "fileName",
            Self::SourceType => "sourceType",
        }
    }
}

#[derive(Clone, Copy)]
enum Scope {
    PossibleItem,
    Excluded,
}

#[test]
fn disjoint_headers_cannot_make_a_known_item_variant_incomplete() -> TestResult {
    for fault in [Fault::FileName, Fault::SourceType] {
        let bytes = fixture_bytes(fault, Scope::Excluded)?;
        let (_folder, archive) = common::open_bytes(bytes, DcbOrigin::Encrypted)?;
        verify_full_header(&archive, fault, Scope::Excluded)?;
        for selection in [
            CatalogRecordSelection::RecordIndex(fixture::SELECTED_RECORD_INDEX),
            CatalogRecordSelection::All,
        ] {
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?
                .with_items(selection, None, |snapshot| check_exclusion(&snapshot))??;
        }
    }
    Ok(())
}

fn check_exclusion(snapshot: &ItemSnapshot<'_>) -> TestResult {
    assert!(
        snapshot.coverage().unreadable_headers.is_empty()
            && snapshot.coverage().incomplete_fields.is_empty(),
        "a disproved Item candidate cannot affect Item query coverage"
    );
    let row = selected(snapshot)?;
    let variant = row.variant_of();
    let base = variant.value().ok_or("known Item variant base")?;
    assert_eq!(
        base.target_record_index().value(),
        Some(&fixture::BASE_RECORD_INDEX),
        "the original complete cohort retains its physical winner"
    );
    assert_marker_inventory(snapshot.source_inventory());
    Ok(())
}

#[test]
fn relevant_header_failures_keep_their_original_attempts_and_no_variant_winner() -> TestResult {
    for fault in [Fault::FileName, Fault::SourceType] {
        let bytes = fixture_bytes(fault, Scope::PossibleItem)?;
        let (_folder, archive) = common::open_bytes(bytes, DcbOrigin::Encrypted)?;
        verify_full_header(&archive, fault, Scope::PossibleItem)?;
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?
            .with_items(
                CatalogRecordSelection::RecordIndex(fixture::SELECTED_RECORD_INDEX),
                None,
                |snapshot| check_relevant_failure(&snapshot),
            )??;
    }
    Ok(())
}

#[test]
fn item_values_distinguish_disjoint_headers_from_undecidable_admission() -> TestResult {
    for (scope, expected) in [
        (Scope::PossibleItem, SourceValueState::Unreadable),
        (Scope::Excluded, SourceValueState::Present),
    ] {
        let (_folder, archive) =
            common::open_bytes(fixture_bytes(Fault::FileName, scope)?, DcbOrigin::Encrypted)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let selection = CatalogRecordSelection::RecordIndex(fixture::SELECTED_RECORD_INDEX);
        parsed
            .values_only()
            .with_items(selection, None, |result| -> TestResult {
                let [item] = result.rows.as_slice() else {
                    return Err("selected variant".into());
                };
                assert_eq!(
                    item.variant_of().state(),
                    expected,
                    "candidate eligibility controls the decision"
                );
                assert_eq!(
                    item.variant_of().origin().contains_encrypted_source(),
                    None,
                    "unassessed decision"
                );
                Ok(())
            })??;
    }
    Ok(())
}

#[test]
fn canonical_item_visit_preserves_header_failure_and_incomplete_variant() -> TestResult {
    let bytes = fixture_bytes(Fault::FileName, Scope::PossibleItem)?;
    let (_folder, archive) = common::open_bytes(bytes, DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let selection = CatalogRecordSelection::RecordIndex(fixture::SELECTED_RECORD_INDEX);
    let summary = session.visit_items(selection, None, |index, item| -> TestResult {
        assert_eq!(
            index,
            fixture::SELECTED_RECORD_INDEX,
            "the incomplete owner remains in the output"
        );
        assert_eq!(
            item.variant_of().state(),
            SourceValueState::Unreadable,
            "a competing unreadable header prevents a variant winner"
        );
        assert!(
            item.variant_failed_source_uses().is_empty()
                && item.variant_source_use_set_ref().is_none()
                && item.variant_of().origin().source_uses_refs().is_empty(),
            "an unreadable public variant has no physical evidence handles"
        );
        Ok(())
    })?;
    assert_eq!(
        summary.coverage.incomplete_fields,
        [fixture::SELECTED_RECORD_INDEX],
        "the selected physical owner carries the incomplete variant"
    );
    assert_eq!(summary.provenance.inventory().use_count(), 0, "marker uses");
    Ok(())
}

fn check_relevant_failure(snapshot: &ItemSnapshot<'_>) -> TestResult {
    let row = selected(snapshot)?;
    let variant = row.variant_of();
    assert_eq!(
        variant.state(),
        SourceValueState::Unreadable,
        "the unreadable original header can hide a competing Item"
    );
    assert!(
        variant.value().is_none() && !variant.origin().source_set_complete(),
        "an undecidable admission cannot support a complete winner"
    );
    assert_eq!(
        snapshot.coverage().incomplete_fields.as_slice(),
        &[fixture::SELECTED_RECORD_INDEX],
        "the selected original Item retains its partial derivation coverage"
    );
    assert_marker_inventory(snapshot.source_inventory());
    assert_eq!(
        row.variant_failed_source_uses(),
        [],
        "the SDK delivers no failed-use handles"
    );
    Ok(())
}

fn verify_full_header(archive: &Archive, fault: Fault, scope: Scope) -> TestResult {
    let mut options = common::options();
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let built = build_catalog(archive, options.with_full_provenance())?;
    let catalog: Value = serde_json::from_slice(built.json())?;
    let decision = proof::rows(&catalog, "/items")?
        .iter()
        .find(|row| {
            row.pointer("/recordIndex/value").and_then(Value::as_u64)
                == Some(u64::from(fixture::SELECTED_RECORD_INDEX))
        })
        .and_then(|row| row.get("variantOf"))
        .ok_or("the selected original decision")?;
    let inventory = built.summary().source_inventory();
    let attempted = header_use(inventory, fault.field(), SourceUseRole::Attempted);
    let failed = proof::rows(decision, "/failedSourceUseRefs")?;
    let uses = proof::rows(decision, "/sourceUsesRefs")?;
    if matches!(scope, Scope::PossibleItem) {
        let attempted = attempted.ok_or("the failed physical header read")?;
        let reference = json!(attempted.id());
        assert_eq!(
            failed,
            std::slice::from_ref(&reference),
            "only the relevant failed header"
        );
        assert!(
            !uses.contains(&reference),
            "attempted reads remain separate"
        );
        assert_eq!(
            decision.get("sourceSetComplete"),
            Some(&Value::Bool(false)),
            "no complete winner"
        );
    } else {
        assert_eq!(
            failed,
            [] as [Value; 0],
            "the exclusion supplies no failed decision input"
        );
        assert_eq!(
            decision.get("sourceSetComplete"),
            Some(&Value::Bool(true)),
            "complete physical cohort"
        );
        verify_exclusion(&catalog, decision, inventory, fault, attempted)?;
    }
    proof::closure(&catalog)
}

fn verify_exclusion(
    catalog: &Value,
    decision: &Value,
    inventory: &SourceInventory,
    fault: Fault,
    attempted: Option<&SourceUseDescription>,
) -> TestResult {
    let set_id = decision
        .get("sourceUseSetRef")
        .ok_or("shared cohort use set")?;
    let shared = proof::rows(catalog, "/provenance/variantSourceUseSets")?
        .iter()
        .find(|set| set.get("id") == Some(set_id))
        .ok_or("the original shared cohort use set")?;
    let local_uses = proof::rows(decision, "/sourceUsesRefs")?;
    let shared_uses = proof::rows(shared, "/sourceUsesRefs")?;
    match fault {
        Fault::FileName => {
            assert!(attempted.is_some(), "the filename read was attempted");
            let exclusion = header_use(inventory, "sourceType", SourceUseRole::Selector)
                .ok_or("the original non-Item type selector")?;
            let reference = json!(exclusion.id());
            assert!(
                local_uses.contains(&reference) || shared_uses.contains(&reference),
                "the exact readable type proves exclusion from the family"
            );
        }
        Fault::SourceType => {
            if let Some(attempted) = attempted {
                let reference = json!(attempted.id());
                assert!(
                    !local_uses.contains(&reference) && !shared_uses.contains(&reference),
                    "the outside-path exclusion keeps the global type attempt out of the Item cohort"
                );
            }
        }
    }
    Ok(())
}

fn selected<'snapshot, 'source>(
    snapshot: &'snapshot ItemSnapshot<'source>,
) -> TestResult<&'snapshot p4kx_export::Item<'source>> {
    snapshot
        .rows()
        .iter()
        .find(|row| {
            row.source().source().record_index().value() == Some(&fixture::SELECTED_RECORD_INDEX)
        })
        .ok_or_else(|| "selected physical Item".into())
}

fn header_use<'snapshot>(
    inventory: &'snapshot SourceInventory,
    expected_field: &str,
    expected_role: SourceUseRole,
) -> Option<&'snapshot SourceUseDescription> {
    inventory.iter_uses().find(|used| {
        used.role() == expected_role
            && matches!(
                used.location(),
                SourceLocation::Subresource { namespace, indices, field }
                    if namespace == "dataforgeRecordHeader"
                        && indices.as_slice() == [u64::from(CANDIDATE_INDEX)]
                        && field == expected_field
            )
    })
}

fn fixture_bytes(fault: Fault, scope: Scope) -> TestResult<Vec<u8>> {
    let (source_type, path) = match (fault, scope) {
        (Fault::FileName, Scope::PossibleItem) => (ENTITY, ITEM_PATH),
        (Fault::SourceType, Scope::PossibleItem) => (NON_ITEM, ITEM_PATH),
        (_, Scope::Excluded) => (NON_ITEM, OUTSIDE_PATH),
    };
    damaged_header(fault, source_type, path)
}

fn damaged_header(fault: Fault, source_type: &str, path: &str) -> TestResult<Vec<u8>> {
    let mut bytes = fixture::database()
        .structure(TestStruct::new(NON_ITEM).field("flag", TestType::Bool))
        .record(TestRecord::new(
            CANDIDATE_GUID,
            source_type,
            "NewHeader",
            path,
        ))
        .build();
    let byte = {
        let forge = DataForge::open(&bytes)?;
        let candidate = forge
            .record(CANDIDATE_INDEX)
            .ok_or("original fixture Record")?;
        let text = match fault {
            Fault::FileName => candidate.stored_file_name()?,
            Fault::SourceType => candidate.type_name()?,
        };
        text.as_ptr()
            .addr()
            .checked_sub(bytes.as_ptr().addr())
            .ok_or("the exact original header string lies inside DataForge")?
    };
    *bytes
        .get_mut(byte)
        .ok_or("physical byte of the header string")? = 0xff;
    verify_source_pair(&bytes, fault, source_type, path)?;
    Ok(bytes)
}

fn verify_source_pair(bytes: &[u8], fault: Fault, source_type: &str, path: &str) -> TestResult {
    let forge = DataForge::open(bytes)?;
    let candidate = forge
        .record(CANDIDATE_INDEX)
        .ok_or("physical fixture Record after damage")?;
    let failure = match fault {
        Fault::FileName => {
            assert_eq!(
                candidate.type_name()?,
                source_type,
                "the fixture retains its independently readable type"
            );
            candidate.record_path()
        }
        Fault::SourceType => {
            assert_eq!(
                candidate.stored_file_name()?,
                path,
                "the fixture retains its independently readable path"
            );
            candidate.type_name()
        }
    };
    assert!(
        matches!(failure, Err(DataForgeError::InvalidString { .. })),
        "the fixture damages exactly the intended physical header field"
    );
    Ok(())
}
