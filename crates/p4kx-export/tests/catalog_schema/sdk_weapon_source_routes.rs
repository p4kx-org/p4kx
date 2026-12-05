// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use p4kx_export::catalog_queries::equipment::WeaponSourceSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{ArchiveBuilder, TestEntry, test_key};

use super::super::{AMMO_BINDINGS, Route, TestResult, WEAPON_ACTIONS, WEAPON_RECOIL};

use super::projectile_ammo_fixture as fixture;

#[path = "sdk_ammo_binding_witness.rs"]
mod ammo_binding_witness;
#[path = "sdk_ammo_container_witness.rs"]
mod ammo_container_witness;

pub(super) fn read_recoil(archive: &Archive) -> TestResult<Route> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?.with_weapon_recoil_definitions(CatalogRecordSelection::All, None, |snapshot| {
        assert_marker_inventory(snapshot.source_inventory());
        Route::queried_rows(
            WEAPON_RECOIL,
            snapshot.rows(),
            "physical definition selection available; installed and complete producer parity open",
        )
    })?
}

pub(super) fn read() -> TestResult<[Route; 3]> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("sdk_weapon_sources.p4k");
    let database = fixture::build(fixture::Case::Unique);
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let mut owners = forge.records().filter(|record| {
        record
            .type_name()
            .is_ok_and(|source| source == "EntityClassDefinition")
    });
    let (Some(owner), None) = (owners.next(), owners.next()) else {
        return Err("the fixture requires one physical weapon owner".into());
    };
    let catalog = ammo_binding_witness::normal(&archive, &entry)?;
    let mut routes = None;
    let summary = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?
    .visit_weapon_sources(
        CatalogRecordSelection::All,
        None,
        |index, snapshot| -> TestResult<()> {
            assert_eq!(
                index,
                owner.index(),
                "the visitor retains the original weapon owner"
            );
            ammo_binding_witness::verify(&archive, &entry, &snapshot, &catalog)?;
            routes = Some(verify(&snapshot, index, &catalog)?);
            Ok(())
        },
    )?;
    assert_eq!(
        summary.owner_count(),
        1,
        "the fixture admits exactly one weapon owner"
    );
    let [actions, bindings] = routes.ok_or("expected the canonical weapon owner")?;
    Ok([actions, ammo_container_witness::read()?, bindings])
}

fn verify(
    snapshot: &WeaponSourceSnapshot<'_>,
    record_index: u32,
    catalog: &FixtureCatalogs,
) -> TestResult<[Route; 2]> {
    let [owner] = snapshot.rows() else {
        return Err("the scoped query must return one physical Item".into());
    };
    let [weapon] = owner.weapon_actions.as_slice() else {
        return Err("the physical Item has one original weapon component".into());
    };
    let [container] = owner.ammo_containers.as_slice() else {
        return Err("the physical Item has one original ammo container".into());
    };
    if weapon.owner().record_index().value() != Some(&record_index)
        || container.owner().record_index().value() != Some(&record_index)
        || weapon.owner().component_ordinal().value() != Some(&1)
        || container.owner().component_ordinal().value() != Some(&2)
        || owner.ammo_bindings.len() != 2
        || owner
            .ammo_bindings
            .iter()
            .any(|binding| binding.owner().record_index().value() != Some(&record_index))
    {
        return Err("the original weapon, container and binding occurrences must agree".into());
    }
    assert_marker_inventory(snapshot.source_inventory());
    let capacity = container.max_ammo_count();
    if capacity.value() != Some(&3) || capacity.origin().contains_encrypted_source() != Some(true) {
        return Err(
            "the original container capacity retains its value and encryption marker".into(),
        );
    }
    catalog.assert_payload("/configurations/ammoContainers/rows/0/maxAmmoCount")?;
    let actions = catalog
        .markers
        .pointer(&format!("{WEAPON_ACTIONS}/rows"))
        .ok_or("canonical physical weapon actions")?;
    assert_eq!(
        &serde_json::to_value(&owner.weapon_actions)?,
        actions,
        "all weapon action values and markers"
    );
    catalog.assert_row_sources(&format!("{WEAPON_ACTIONS}/rows/0"))?;
    Ok([
        Route::queried_rows(WEAPON_ACTIONS, &owner.weapon_actions, None)?,
        Route::queried_rows(AMMO_BINDINGS, &owner.ammo_bindings, None)?,
    ])
}
