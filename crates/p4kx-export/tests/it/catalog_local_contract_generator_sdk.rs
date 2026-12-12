// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogRecordSelection, ContractBoardAvailability, ContractGeneratorReferences,
    ContractLocationTagTerm, ContractLocationTags, DefinitionStatus, LocalContractGeneratorParams,
    with_contract_generator_facets,
};
use p4kx_extraction::SourceValueState;

use super::{DcbOrigin, IDENTITY_GUID, TAG_GUID, TestResult, database, fixture, guid};

#[test]
fn sdk_exposes_local_conditions_without_serializing_the_generator() -> TestResult {
    let (_folder, archive) = fixture::open(&database(), DcbOrigin::Encrypted)?;
    with_contract_generator_facets(
        &archive,
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            let [first, second] = snapshot.local_generators.as_slice() else {
                return Err("expected both original handlers".into());
            };
            assert_eq!(
                second.local_generator_params().state(),
                SourceValueState::Null
            );
            assert!(second.scope().is_none());
            let availability: &ContractBoardAvailability<'_> =
                second.default_availability().value().ok_or("defaults")?;
            let board = availability.mission_board_availability();
            assert_eq!(board.value(), Some(&"FixtureEverywhere"));
            assert!(std::ptr::eq(
                board,
                second.mission_board_availability().ok_or("board")?
            ));

            let params: &LocalContractGeneratorParams<'_> =
                first.local_generator_params().value().ok_or("params")?;
            assert_eq!(params.scope().value(), Some(&"FixturePlanet"));
            assert!(std::ptr::eq(params.scope(), first.scope().ok_or("scope")?));
            assert_eq!(
                params.scope().origin().contains_encrypted_source(),
                Some(true)
            );
            check_local_params(params)
        },
    )?
}

fn check_local_params(params: &LocalContractGeneratorParams<'_>) -> TestResult {
    let identities: &ContractGeneratorReferences<'_> = params.faction_identities();
    let [present, dangling, null] = identities.value().ok_or("identities")?.as_slice() else {
        return Err("expected all three faction slots".into());
    };
    let target = present.value().ok_or("identity")?;
    assert!(
        matches!(target.status(), DefinitionStatus::Present),
        "the first identity resolves"
    );
    assert_eq!(
        target.guid().value().ok_or("identity GUID")?.to_string(),
        guid(IDENTITY_GUID),
        "the resolved identity retains its authored GUID"
    );
    assert!(
        matches!(
            dangling.value().ok_or("dangling")?.status(),
            DefinitionStatus::Dangling
        ),
        "the absent identity target remains dangling"
    );
    assert_eq!(
        null.state(),
        SourceValueState::Null,
        "the empty identity slot remains null"
    );
    let tags: &ContractLocationTags<'_> = params
        .parent_location_general_tags()
        .value()
        .ok_or("tags")?;
    let [first, empty] = tags.terms().value().ok_or("terms")?.as_slice() else {
        return Err("expected both terms".into());
    };
    check_term(first.value().ok_or("first term")?)?;
    assert_eq!(
        empty
            .value()
            .ok_or("empty term")?
            .positive_tags()
            .value()
            .ok_or("empty list")?
            .len(),
        0,
        "a present empty term has no positive tags"
    );
    Ok(())
}

fn check_term(term: &ContractLocationTagTerm<'_>) -> TestResult {
    let positive = term.positive_tags().value().ok_or("positive tags")?;
    assert_eq!(
        positive.len(),
        2,
        "both occurrences of the positive tag survive"
    );
    for tag in positive {
        assert_eq!(
            tag.value()
                .ok_or("tag")?
                .guid()
                .value()
                .ok_or("tag GUID")?
                .to_string(),
            guid(TAG_GUID),
            "each occurrence points at the same tag"
        );
    }
    let [dangling, null] = term
        .negative_tags()
        .value()
        .ok_or("negative tags")?
        .as_slice()
    else {
        return Err("expected both negative slots".into());
    };
    assert!(
        matches!(
            dangling.value().ok_or("negative")?.status(),
            DefinitionStatus::Dangling
        ),
        "the absent negative tag target remains dangling"
    );
    assert_eq!(
        null.state(),
        SourceValueState::Null,
        "the empty negative tag slot remains null"
    );
    Ok(())
}
