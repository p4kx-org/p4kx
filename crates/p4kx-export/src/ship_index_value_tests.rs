// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{
    CatalogError, CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, Language,
    ParsedCatalogQueries, TAGS, TestCargoGridLayout, TestResult, cargo_grid_facility_database_for,
    database, open,
};
use crate::catalog_queries::ship_index::ShipIndexValues;
use crate::catalog_v3::resource_network_placements::LoadoutPosition;
use p4kx_extraction::{EvidenceMode, EvidenceStatus, Guid};

#[test]
fn values_preserve_aliases_and_translations_without_changing_later_checks() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = open(folder.path(), &database())?;
    let languages = CatalogLanguageSelection::Selected(&[Language::English]);
    let session = CatalogQuerySession::open(&archive, languages, None)?;
    let guid = "16000000-0000-4000-8000-000000000001".parse()?;
    let selected = CatalogRecordSelection::Guid(guid);
    session.with_localized_queries(None, |parsed| -> Result<_, CatalogError> {
        parsed
            .values_only()
            .with_ship_index(selected, None, |values| -> TestResult {
                check_names(&values, guid)?;
                parsed.with_ship_index(selected, None, |checked| {
                    assert_eq!(
                        checked.rows()[0].name().origin().evidence_mode(),
                        EvidenceMode::Checked,
                        "per-call scope"
                    );
                })?;
                Ok(())
            })
    })??;
    Ok(())
}

#[test]
fn cargo_values_match_checked_amounts_on_damaged_and_dedicated_grids() -> TestResult {
    use TestCargoGridLayout as Layout;
    for layout in [
        Layout::Invisible,
        Layout::MiningOnly,
        Layout::MissingStorage,
        Layout::DuplicateStorage,
        Layout::AmbiguousContainer,
        Layout::WrongContainerType,
        Layout::UnsupportedStorage,
        Layout::UnreadableStorage,
        Layout::InventoryOnly {
            always_open: true,
            exclude_cargo: true,
        },
        Layout::InventoryOnly {
            always_open: true,
            exclude_cargo: false,
        },
    ] {
        check_grid(layout)?;
    }
    Ok(())
}

fn check_source_grids(parsed: &ParsedCatalogQueries<'_>) -> TestResult {
    let all = CatalogRecordSelection::All;
    let (cargo, mounts) =
        parsed
            .values_only()
            .with_ship_sources(all, None, |snapshot| -> TestResult<_> {
                let mut rows = snapshot.rows.into_iter();
                let row = rows.next().ok_or("one Ship source value")?;
                assert!(rows.next().is_none(), "single source");
                Ok((row.cargo, row.mounts))
            })??;
    parsed.with_ship_sources(all, None, |snapshot| {
        let checked = snapshot.rows()[0].cargo();
        assert_eq!(
            cargo.has_unresolved_loadout,
            checked.has_unresolved_loadout(),
            "resolver signal"
        );
        assert_eq!(
            cargo.installed_scu.as_ref(),
            checked.scu().value(),
            "installed"
        );
        assert_eq!(mounts.len(), checked.mounts().len(), "mount count");
        let pairs = mounts.iter().zip(checked.mounts());
        for (grid, source) in pairs {
            assert_eq!(grid.port_path, source.port_path(), "display path");
            assert_eq!(
                Some(grid.position.port_ordinals()),
                source
                    .position()
                    .value()
                    .map(LoadoutPosition::port_ordinals),
                "port position"
            );
            assert_eq!(
                grid.target_record_index.as_ref(),
                source.attachment().target_record_index().value(),
                "grid identity"
            );
            assert_eq!(
                grid.inventory_record_index.as_ref(),
                source.inventory_record_index().value(),
                "storage identity"
            );
            assert_eq!(
                grid.capacity_scu.as_ref(),
                source.capacity_scu().value(),
                "capacity"
            );
            assert_eq!(grid.purpose.as_ref(), source.purpose().value(), "role");
        }
    })?;
    Ok(())
}

fn check_grid(layout: TestCargoGridLayout) -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = open(folder.path(), &cargo_grid_facility_database_for(layout))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    check_source_grids(&parsed)?;
    let (cargo, playability) =
        parsed
            .values_only()
            .with_ship_index(all, None, |index| -> TestResult<_> {
                let [row] = index.rows.as_slice() else {
                    return Err("one Ship value".into());
                };
                Ok((row.cargo, row.playability))
            })??;
    parsed.with_ship_index(all, None, |index| -> TestResult {
        let [row] = index.rows() else {
            return Err("one checked Ship".into());
        };
        let split = row.cargo_by_use();
        assert_eq!(
            cargo.installed_scu.as_ref(),
            row.cargo_scu().value(),
            "installed"
        );
        assert_eq!(
            cargo.freight_scu.as_ref(),
            split.freight_scu().value(),
            "freight"
        );
        assert_eq!(
            cargo.crafting_scu.as_ref(),
            split.crafting_scu().value(),
            "crafting"
        );
        assert_eq!(
            cargo.mining_scu.as_ref(),
            split.mining_scu().value(),
            "mining"
        );
        assert_eq!(
            Some(u64::try_from(cargo.grids_with_issue)?),
            row.cargo_grids_with_issue().value().copied(),
            "grids with issues"
        );
        assert_eq!(
            playability.as_ref(),
            row.playability().value(),
            "playability"
        );
        Ok(())
    })??;
    Ok(())
}

fn check_names(values: &ShipIndexValues<'_>, guid: Guid) -> TestResult {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "preview only"
    );
    assert!(values.failed_roots.is_empty(), "both roots resolved");
    let [first, second] = values.rows.as_slice() else {
        return Err("both physical aliases must survive".into());
    };
    assert_eq!(
        (first.record_index, second.record_index),
        (0, 1),
        "physical order"
    );
    assert_eq!((first.guid, second.guid), (guid, guid), "same GUID");
    assert!(
        matches!(first.evidence, EvidenceStatus::Unassessed),
        "row status"
    );
    assert_eq!(
        (first.class_name, second.class_name),
        ("IndexOne", "IndexTwo"),
        "classes"
    );
    assert_eq!(first.attachment_tags.value(), Some(&TAGS), "unsplit tags");
    assert_eq!(values.available_languages, [Language::English], "locales");
    let [name] = values.public_names.as_slice() else {
        return Err("one shared public name".into());
    };
    assert_eq!(
        first.name.value().ok_or("missing name")?.as_str(),
        name.id().value().ok_or("missing reference")?.as_str(),
        "name reference"
    );
    let translation = name
        .translations()
        .value()
        .and_then(|texts| texts.get(Language::English.code()))
        .ok_or("missing translation")?;
    assert_eq!(
        translation.source_text.value().map(AsRef::as_ref),
        Some("Freighter"),
        "text"
    );
    for origin in [
        first.name.origin(),
        first.manufacturer_guid.origin(),
        first.attachment_tags.origin(),
        name.id().origin(),
        translation.source_text.origin(),
    ] {
        assert_eq!(
            origin.evidence_mode(),
            EvidenceMode::ValuesOnly,
            "no field assessment"
        );
    }
    Ok(())
}
