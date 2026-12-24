// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::convert;

use p4kx_extraction::SourceEvidenceError;
use p4kx_testkit::TestEntry;

use super::{TestResult, fixture};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::equipment::EquipmentFailureStage;
use crate::catalog_queries::equipment::weapon_animation;
use crate::catalog_queries::equipment::weapon_animation_sources::{
    MannequinAssetState, WeaponAnimationSourceValues,
};
use crate::catalog_queries::{CatalogRecordSelection, DatasetAvailability};
use crate::catalog_query_session::CatalogQuerySource;
use crate::catalog_read::loose_archive_path::Resolver;
use crate::catalog_read::original::{EntryCapture, EntryRead, EntryReceipt, EntrySourceXml};
use crate::{CatalogError, ExportAccountingError};

#[test]
fn candidate_values_only_materialize_option_selectors() -> TestResult {
    super::with_archive(
        fixture::database(),
        fixture::documents(),
        |archive, entry, parsed| {
            let forge = entry.open()?;
            let source = CatalogQuerySource::markers(entry);
            let origins = source.record_values(archive)?;
            let input = OriginalCatalogInput::new(&forge, &origins);
            let (rows, visit) =
                weapon_animation::collect_selected(archive, &input, fixture::WEAPON, None)?;
            assert_eq!(rows.len(), 2, "both matches survive the reduced projection");
            let databases = &visit.projected.sources.databases;
            let mut count = 0;
            for database in databases {
                for option in &database.options {
                    count += 1;
                    assert!(
                        option.elements.is_empty(),
                        "candidate selection skips playback layers"
                    );
                    let [attribute] = option.attributes.as_slice() else {
                        return Err("only the option tag attribute is needed for matching".into());
                    };
                    assert_eq!(
                        attribute.name().value().map(String::as_str),
                        Some("Tags"),
                        "only authored tag selectors remain"
                    );
                }
            }
            assert_eq!(count, 3, "the unmatched database is still reached");
            parsed
                .values_only()
                .with_player_weapon_animation_sources(None, |result| {
                    let mut options = result
                        .sources
                        .databases
                        .iter()
                        .flat_map(|database| &database.options);
                    assert!(
                        options.any(
                            |option| option.elements.len() == 5 && option.attributes.len() == 3
                        ),
                        "the full graph includes playback layers and unrelated option attributes"
                    );
                })?;
            Ok(())
        },
    )
}

#[test]
fn malformed_nested_option_still_fails_the_database_read() -> TestResult {
    let candidate = fixture::CANDIDATE.replacen("</AnimLayer>", "</WrongLayer>", 1);
    let documents = fixture::documents_with_candidate(&candidate);
    super::with_archive(fixture::database(), documents, |_, _, parsed| {
        let checked = parsed.with_weapon_animation_candidates(fixture::WEAPON, None, |result| {
            result.dependency_coverage.failed_entries().to_vec()
        })?;
        let values = parsed.values_only().with_weapon_animation_candidates(
            fixture::WEAPON,
            None,
            convert::identity,
        )?;
        let [failure] = values.failed_entries.as_slice() else {
            return Err("one malformed physical candidate database".into());
        };
        assert_eq!(
            failure.stage(),
            EquipmentFailureStage::Projection,
            "the complete XML must parse"
        );
        assert_eq!(
            values.failed_entries, checked,
            "both paths report the same physical failure"
        );
        assert!(
            values.rows.is_empty(),
            "no partial match from a malformed option"
        );
        Ok(())
    })
}

#[test]
fn corrupt_and_malformed_documents_retain_physical_failure_stages() -> TestResult {
    let documents = [
        TestEntry::stored("Data/Animations/TestController.xml", "<ControllerDef/>").with_crc32c(1),
        TestEntry::stored("Data/Animations/TestRoot.adb", "<AnimDB>"),
    ];
    super::with_archive(fixture::database(), documents, |_, _, parsed| {
        let checked = parsed.with_player_weapon_animation_sources(None, |snapshot| {
            snapshot.dependency_coverage.failed_entries().to_vec()
        })?;
        let [controller, database] = checked.as_slice() else {
            return Err("one verified read failure and one malformed XML document".into());
        };
        assert_eq!(
            controller.stage(),
            EquipmentFailureStage::SourceRead,
            "corrupt payload"
        );
        assert_eq!(
            database.stage(),
            EquipmentFailureStage::Projection,
            "invalid XML"
        );
        let values = parsed.values_only();
        values.with_player_weapon_animation_sources(None, |result| -> TestResult {
            assert_eq!(
                result.failed_entries, checked,
                "same physical graph failures"
            );
            check_actor(&result)
        })??;
        values.with_weapon_animation_candidates(fixture::WEAPON, None, |result| {
            assert_eq!(
                result.failed_entries, checked,
                "same physical candidate failures"
            );
            assert!(
                result.rows.is_empty(),
                "unreadable graph supplies no options"
            );
            assert!(
                matches!(result.availability, DatasetAvailability::Unavailable),
                "unreadable database"
            );
        })?;
        let summary =
            values.visit_weapon_animation_candidates(CatalogRecordSelection::All, None, |_| {
                Ok::<_, CatalogError>(())
            })?;
        assert_eq!(
            summary.failed_entries, checked,
            "same physical visitor failures"
        );
        Ok(())
    })
}

fn check_actor(result: &WeaponAnimationSourceValues<'_>) -> TestResult {
    let [actor] = result.sources.actor_bindings.as_slice() else {
        return Err("one physical Player binding".into());
    };
    assert!(
        matches!(
            actor.controller.state.value(),
            Some(MannequinAssetState::Unreadable)
        ),
        "integrity check"
    );
    assert!(
        matches!(
            actor.database.state.value(),
            Some(MannequinAssetState::MalformedXml)
        ),
        "parser check"
    );
    Ok(())
}

#[test]
fn xml_checks_ownership_inventory_and_publication_even_without_origins() -> TestResult {
    super::with_archive(
        fixture::database(),
        fixture::documents(),
        |archive, entry, _| {
            let forge = entry.open()?;
            let source = CatalogQuerySource::markers(entry);
            let local = source.record_values(archive)?;
            let other = source.record_values(archive)?;
            let input = OriginalCatalogInput::new(&forge, &local);
            let foreign = OriginalCatalogInput::new(&forge, &other);
            let capture = EntryCapture::for_input(&input);
            let another = EntryCapture::for_input(&foreign);
            let controller = archive
                .entries()
                .iter()
                .find(|entry| entry.path().ends_with("TestController.xml"))
                .ok_or("controller")?;
            let read = || {
                let receipt = EntryReceipt::outer(&capture, archive, controller)?;
                EntryRead::read_verified(receipt, archive, controller, None)
            };
            let first = read()??;
            let second = read()??;
            let xml = EntrySourceXml::parse(&first, &capture)??;
            let sibling = EntrySourceXml::parse(&second, &capture)??;
            check_ownership(&first, &another, &xml, &sibling);
            let path = xml.identity()?;
            let mut resolver = Resolver::new(archive, &another, None);
            assert!(
                matches!(
                    resolver.resolve(path.normalized_path(), |_| true),
                    Err(CatalogError::SourceEvidence(
                        SourceEvidenceError::ForeignEvidence
                    ))
                ),
                "equal directory coordinates cannot cross inventories"
            );
            assert!(
                local.uses.registered_use_count()? > 0,
                "mandatory read attempt"
            );
            assert!(
                matches!(
                    local.uses.freeze(),
                    Err(SourceEvidenceError::UnassessedInventory)
                ),
                "no publication evidence"
            );
            Ok(())
        },
    )
}

fn check_ownership(
    read: &EntryRead,
    foreign: &EntryCapture<'_>,
    xml: &EntrySourceXml<'_>,
    sibling: &EntrySourceXml<'_>,
) {
    assert!(
        matches!(
            EntrySourceXml::parse(read, foreign),
            Err(CatalogError::Accounting(
                ExportAccountingError::ConflictingSourceDatum
            ))
        ),
        "cannot rebind a verified read"
    );
    assert!(xml.name(sibling.root()).is_err(), "foreign element name");
    assert!(
        xml.position(sibling.root()).is_err(),
        "foreign element position"
    );
    assert!(
        xml.attributes(sibling.root()).is_err(),
        "foreign element attributes"
    );
    assert!(
        xml.attributes_matching(sibling.root(), |_| false).is_err(),
        "a filtered read must check ownership before dropping attributes"
    );
}
