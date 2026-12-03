// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use std::time::UNIX_EPOCH;

use p4kx_export::CatalogOptions;
use p4kx_export::catalog_queries::equipment::{
    AmmoBinding, ContainerAmmoSlots, WeaponSourceSnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, DataForgeEntry, FieldOrigin, SourceLocation};
use serde_json::Value;

use super::{AMMO_BINDINGS, TestResult};

const WEAPON_OWNER: u32 = 3;
const AMMO_ROWS: &str = "/definitions/ammoDefinitions/rows";

pub(super) fn normal(archive: &Archive, entry: &DataForgeEntry) -> TestResult<FixtureCatalogs> {
    FixtureCatalogs::build(archive, entry, CatalogOptions::new(UNIX_EPOCH))
}

pub(super) fn verify(
    archive: &Archive,
    entry: &DataForgeEntry,
    snapshot: &WeaponSourceSnapshot<'_>,
    catalog: &FixtureCatalogs,
) -> TestResult<()> {
    let slots = compare_bindings(snapshot, catalog)?;
    let session = CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    for (source, index, field) in [
        (slots.primary_ammo(), 0, "primaryAmmo"),
        (slots.secondary_ammo(), 1, "secondaryAmmo"),
    ] {
        let reference = source
            .value()
            .ok_or("the original authored Ammo Reference")?;
        assert_eq!(
            reference.resolved_index(),
            Some(index),
            "the actual authored slot points to its physical Ammo definition"
        );
        compare_origin(
            reference.guid().origin(),
            catalog,
            &format!("{AMMO_BINDINGS}/rows/1/value/{field}/value/guid"),
            WEAPON_OWNER,
        )?;
        session.with_ammo_definitions(
            CatalogRecordSelection::RecordIndex(index),
            None,
            |target| {
                let [ammo] = target.rows() else {
                    return Err("one original selected Ammo definition".into());
                };
                assert_eq!(
                    ammo.source().guid().value(),
                    reference.guid().value(),
                    "the indexed definition and original Reference identify the same GUID"
                );
                assert_marker_inventory(target.source_inventory());
                compare_definition(
                    &serde_json::to_value(ammo)?,
                    index,
                    ammo.speed().origin(),
                    catalog,
                )
            },
        )??;
    }
    Ok(())
}

fn compare_definition(
    sdk: &Value,
    index: u32,
    speed: &FieldOrigin,
    catalog: &FixtureCatalogs,
) -> TestResult<()> {
    let rows = catalog
        .markers
        .pointer(AMMO_ROWS)
        .and_then(Value::as_array)
        .ok_or("the canonical Ammo dataset")?;
    let (ordinal, canonical) = rows
        .iter()
        .enumerate()
        .find(|(_, row)| {
            row.pointer("/recordIndex/value").and_then(Value::as_u64) == Some(u64::from(index))
        })
        .ok_or("the producer admits the same physical Ammo definition")?;
    assert_eq!(
        sdk, canonical,
        "the indexed target retains the complete canonical row"
    );
    let path = format!("{AMMO_ROWS}/{ordinal}");
    catalog.assert_row_sources(&path)?;
    compare_origin(speed, catalog, &format!("{path}/speed"), index)
}

fn compare_bindings<'snapshot, 'source>(
    snapshot: &'snapshot WeaponSourceSnapshot<'source>,
    catalog: &FixtureCatalogs,
) -> TestResult<&'snapshot ContainerAmmoSlots<'source>> {
    let [owner] = snapshot.rows() else {
        return Err("one physical weapon Item in the selected scope".into());
    };
    let [
        AmmoBinding::WeaponMagazineSlots { .. },
        AmmoBinding::ContainerSlots { value },
    ] = owner.ammo_bindings.as_slice()
    else {
        return Err("the owner has the original weapon and container declarations".into());
    };
    assert_marker_inventory(snapshot.source_inventory());
    for ordinal in 0..owner.ammo_bindings.len() {
        catalog.assert_row_sources(&format!("{AMMO_BINDINGS}/rows/{ordinal}"))?;
    }
    let expected = catalog
        .markers
        .pointer(&format!("{AMMO_BINDINGS}/rows"))
        .ok_or("the canonical authored bindings")?;
    assert_eq!(
        &serde_json::to_value(&owner.ammo_bindings)?,
        expected,
        "both original binding rows retain their values, order and encryption markers"
    );
    Ok(value)
}

fn compare_origin(
    origin: &FieldOrigin,
    catalog: &FixtureCatalogs,
    path: &str,
    record: u32,
) -> TestResult<()> {
    assert_eq!(
        origin.contains_encrypted_source(),
        Some(true),
        "original encrypted field at {path}"
    );
    let contributors = catalog.contributors(path)?;
    assert!(
        contributors.iter().any(
            |used| matches!(used.location(), SourceLocation::Subresource { namespace, indices, .. }
            if namespace == "dataforgeValue" && indices.first() == Some(&u64::from(record)))
        ),
        "Full Catalog retains the original DataForge value from Record {record} at {path}"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use p4kx_export::catalog_queries::{
        CatalogLanguageSelection, CatalogQuerySession, DefinitionStatus,
    };
    use p4kx_extraction::{Archive, DataForgeEntry, SourceValueState};
    use p4kx_testkit::{ArchiveBuilder, TestEntry, test_key};

    use super::super::fixture;
    use super::{
        AMMO_BINDINGS, TestResult, WEAPON_OWNER, compare_bindings, compare_origin, normal,
    };

    fn open_encrypted(folder: &std::path::Path, case: fixture::Case) -> TestResult<Archive> {
        let path = folder.join(format!("binding-{case:?}.p4k"));
        ArchiveBuilder::new()
            .entry(TestEntry::stored("Data/Game2.dcb", fixture::build(case).build()).encrypted())
            .write_to(&path)?;
        Ok(Archive::open_with_key(path, Some(test_key()))?)
    }

    #[test]
    fn marked_dangling_ammo_and_null_preserve_their_original_slot() -> TestResult<()> {
        let folder = tempfile::tempdir()?;
        for case in [fixture::Case::DanglingAmmo, fixture::Case::MissingAmmo] {
            let archive = open_encrypted(folder.path(), case)?;
            let entry = DataForgeEntry::read(&archive)?;
            let catalog = normal(&archive, &entry)?;
            CatalogQuerySession::from_entry(
                &archive,
                &entry,
                CatalogLanguageSelection::Selected(&[]),
                None,
            )?
            .with_weapon_sources(
                WEAPON_OWNER,
                None,
                |snapshot| -> TestResult<()> {
                    let slots = compare_bindings(&snapshot, &catalog)?;
                    assert_eq!(
                        slots
                            .primary_ammo()
                            .value()
                            .and_then(|ammo| ammo.resolved_index()),
                        Some(0),
                        "the readable sibling retains its own physical target"
                    );
                    let secondary = slots.secondary_ammo();
                    if case == fixture::Case::DanglingAmmo {
                        let missing = secondary
                            .value()
                            .ok_or("the stored GUID still has a value")?;
                        assert!(
                            matches!(missing.status(), DefinitionStatus::Dangling)
                                && missing.resolved_index().is_none()
                                && missing.guid().value().is_some(),
                            "a dangling target retains its authored GUID without a physical index"
                        );
                        compare_origin(
                            missing.guid().origin(),
                            &catalog,
                            &format!("{AMMO_BINDINGS}/rows/1/value/secondaryAmmo/value/guid"),
                            WEAPON_OWNER,
                        )?;
                    } else {
                        assert_eq!(
                            secondary.state(),
                            SourceValueState::Null,
                            "the original explicit null stores no target"
                        );
                        compare_origin(
                            secondary.origin(),
                            &catalog,
                            &format!("{AMMO_BINDINGS}/rows/1/value/secondaryAmmo"),
                            WEAPON_OWNER,
                        )?;
                    }
                    Ok(())
                },
            )??;
        }
        Ok(())
    }
}
