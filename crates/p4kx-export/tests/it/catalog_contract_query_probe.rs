// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ContractQueryCoverage,
    ContractSnapshot,
};
use p4kx_extraction::Language;
use serde_json::Value;

use super::{TestResult, full_catalog, markers};
use crate::commodity_v3_fixture::{self, DcbOrigin};
use crate::health_origin_assertions as proof;
use crate::sdk_fixture_catalogs::assert_marker_inventory;

#[path = "catalog_contract_query_probe_fixture.rs"]
mod fixture;

#[test]
fn contract_sdk_dependency_probes_publish_only_complete_owner_transactions() -> TestResult {
    let (_folder, archive) =
        commodity_v3_fixture::open_bytes(fixture::database(None), DcbOrigin::Plain)?;
    let catalog = full_catalog(&archive)?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let selection = CatalogRecordSelection::RecordIndex(0);
    let (identities, texts) =
        parsed.with_contracts(selection, None, |snapshot| -> TestResult<(Value, Value)> {
            assert_marker_inventory(&snapshot.source_inventory);
            verify_text_origins(&snapshot, &catalog)?;
            verify_property_sets(&snapshot, &catalog)?;
            verify(&snapshot)?;
            let identities = snapshot
                .rows
                .iter()
                .map(|row| (&row.base.guid, &row.base.sub_contract_guid))
                .collect::<Vec<_>>();
            Ok((
                serde_json::to_value(identities)?,
                serde_json::to_value(&snapshot.game_texts)?,
            ))
        })??;
    parsed.with_contract_summaries(selection, None, |summary| -> TestResult {
        assert_marker_inventory(&summary.source_inventory);
        verify_coverage(&summary.coverage);
        let actual = summary
            .rows
            .iter()
            .map(|row| (&row.guid, &row.sub_contract_guid))
            .collect::<Vec<_>>();
        assert_eq!(
            serde_json::to_value(actual)?,
            identities,
            "only committed identities and their markers appear, in the same order"
        );
        assert_eq!(
            serde_json::to_value(&summary.game_texts)?,
            texts,
            "only the final text registrations and their markers survive retries"
        );
        Ok(())
    })??;
    Ok(())
}

fn verify(snapshot: &ContractSnapshot<'_>) -> TestResult {
    verify_coverage(&snapshot.coverage);
    assert_eq!(
        snapshot.rows.len(),
        3,
        "partial attempts never append duplicate contract rows"
    );
    verify_intro(snapshot)?;
    verify_texts(snapshot)
}

fn verify_coverage(coverage: &ContractQueryCoverage<'_>) {
    assert_eq!(
        coverage.dependencies.forward_records,
        [1, 2],
        "only the two actual typed dependency bodies are read"
    );
    assert!(
        coverage.dependencies.forward_failures.is_empty()
            && coverage.projection_failures.is_empty(),
        "a preparation demand never becomes a CIG source or projection error"
    );
    assert!(
        coverage.diagnostics.is_empty(),
        "private demand probes do not publish diagnostics"
    );
}

fn verify_property_sets(snapshot: &ContractSnapshot<'_>, catalog: &Value) -> TestResult {
    let expected = proof::rows(catalog, "/missionPropertySets")?
        .iter()
        .map(markers)
        .collect::<TestResult<Vec<_>>>()?;
    assert_eq!(
        expected.len(),
        3,
        "the fixture authors one set for each contract"
    );
    assert_eq!(
        serde_json::to_value(&snapshot.mission_property_sets)?,
        Value::Array(expected),
        "dependency retries publish the same ordered property declarations as the full catalog"
    );
    for row in &snapshot.rows {
        let [guid] = row.base.property_set_guids.as_slice() else {
            return Err("one property link per contract".into());
        };
        assert!(
            snapshot
                .mission_property_sets
                .iter()
                .any(|set| set.guid == *guid),
            "each final contract links to its retained property set"
        );
    }
    Ok(())
}

fn verify_intro(snapshot: &ContractSnapshot<'_>) -> TestResult {
    let consumer = snapshot
        .rows
        .iter()
        .find(|row| {
            row.base.guid.value().is_some_and(|guid| {
                guid.get().to_string() == commodity_v3_fixture::guid(fixture::CONSUMER)
            })
        })
        .ok_or("the final consumer contract")?;
    let [group] = consumer
        .completion_requirements
        .value()
        .ok_or("groups")?
        .as_slice()
    else {
        return Err("one completion group".into());
    };
    assert_eq!(
        consumer.completion_selection_complete.value(),
        Some(&true),
        "all prerequisite types were readable"
    );
    for state in [
        group.excluded_completed_contract_tags.state(),
        group.required_count_value.state(),
        group.excluded_count_value.state(),
        group.include_prerequisite_when_sharing.state(),
    ] {
        assert_eq!(
            state,
            p4kx_extraction::SourceValueState::Absent,
            "undeclared group fields remain absent"
        );
    }
    let [required] = consumer
        .required_intros
        .value()
        .ok_or("the completion-tag prerequisite")?
        .as_slice()
    else {
        return Err("one required completion tag".into());
    };
    let [intro] = required
        .intro_contracts
        .value()
        .ok_or("the completed intro join")?
        .as_slice()
    else {
        return Err("exactly one intro grant after all preparation attempts".into());
    };
    assert_eq!(
        intro
            .value()
            .ok_or("the source-backed intro identity")?
            .get()
            .to_string(),
        commodity_v3_fixture::guid(fixture::INTRO),
        "only the successful physical intro grant is joined"
    );
    Ok(())
}

fn verify_texts(snapshot: &ContractSnapshot<'_>) -> TestResult {
    let actual: std::collections::BTreeSet<_> = snapshot
        .game_texts
        .iter()
        .map(|text| {
            text.key()
                .value()
                .copied()
                .ok_or("an authored final text key")
        })
        .collect::<Result<_, _>>()?;
    assert_eq!(
        actual,
        std::collections::BTreeSet::from(["@shared", "@later_name"]),
        "only the final retained authored text definitions are published"
    );
    assert_eq!(
        snapshot.mission_titles.len(),
        3,
        "private probes cannot duplicate title projections"
    );
    for titles in &snapshot.mission_titles {
        let title = titles
            .title
            .translations
            .get(Language::English.code())
            .ok_or("the requested actual English title")?;
        assert!(
            title
                .value()
                .is_some_and(|text| text == "Shared text" || text == "Later name"),
            "the final projection uses the real locale text"
        );
        assert_eq!(
            title.origin().contains_encrypted_source(),
            Some(true),
            "the retained output carries the actual encrypted locale input"
        );
    }
    Ok(())
}

fn verify_text_origins(snapshot: &ContractSnapshot<'_>, catalog: &Value) -> TestResult {
    let texts = proof::rows(catalog, "/texts/gameTexts")?;
    for actual in &snapshot.game_texts {
        let value = serde_json::to_value(actual)?;
        let id = proof::at(&value, "/id/value")?;
        let expected = texts
            .iter()
            .find(|text| text.pointer("/id/value") == Some(id))
            .ok_or("the independently published text")?;
        for field in ["/id", "/key", "/translations/value/en"] {
            assert_eq!(
                proof::at(&value, field)?,
                &markers(proof::at(expected, field)?)?,
                "the committed key and requested English markers match the Full producer"
            );
        }
        let references = proof::uses(catalog, proof::at(expected, "/key")?)?;
        assert_eq!(
            proof::at(expected, "/key/state")?.as_str(),
            Some("present"),
            "the Full published key is a resolved original occurrence"
        );
        assert!(
            !references.is_empty(),
            "the Full published key retains original inputs"
        );
        for used in references {
            proof::source(catalog, used)?;
        }
    }
    Ok(())
}
