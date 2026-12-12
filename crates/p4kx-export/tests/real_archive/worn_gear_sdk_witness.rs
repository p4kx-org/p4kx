// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::worn_gear::{Clothing, ItemRadar, SuitArmor};
use p4kx_export::catalog_queries::equipment::{ComponentOwner, EquipmentSnapshot};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, ArchiveWatch, DataForgeEntry, StructValue};
use p4kx_testkit::{real_archive_key, real_archive_path};
use serde::Serialize;
use serde_json::Value;

use super::{CLOTHING, RADAR, SUIT, TestResult, compare_values, count_macro_values, macro_link};
use crate::authored_component_witness::CatalogComponentEvidence;
use crate::real_archive_definition_sdk::DefinitionEvidence;
use crate::real_archive_item_durability::{self as proof, Trace};
use crate::real_archive_verification::print_line;

#[path = "worn_gear_sdk_witness_selection.rs"]
mod selection;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and run this test with --ignored"]
fn installed_worn_gear_sdk_matches_original_component_values_and_macro() -> TestResult {
    let archive = Archive::open_with_key(real_archive_path()?, real_archive_key().ok())
        .map_err(|_| "open the installed Archive")?;
    let build = archive
        .build()
        .ok_or("the installed Archive needs an exact Build")?;
    let identity = [
        build.branch(),
        build.version(),
        build.change_number(),
        build.build_id(),
    ];
    assert!(
        identity.iter().all(|part| !part.trim().is_empty()),
        "the worn gear SDK witness requires all four Build identity fields"
    );
    let watch = ArchiveWatch::new(&archive);
    watch
        .check()
        .map_err(|_| "verify Archive before opening the DataForge")?;
    let entry = DataForgeEntry::read(&archive).map_err(|_| "read the installed DataForge")?;
    let original = entry.open().map_err(|_| "open the installed DataForge")?;
    let selected = selection::discover(&original, &watch)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )
    .map_err(|_| "prepare the worn gear SDK session from the decoded DataForge")?;
    let sdk = session
        .parsed(None)
        .map_err(|_| "reuse the parsed worn gear SDK session")?;
    let components = CatalogComponentEvidence::new(&archive, &entry, &original, build)?;
    let definitions = DefinitionEvidence::new(&archive, &entry, &original, build)?;
    check(&sdk, &components, &definitions, selected)?;
    watch
        .check()
        .map_err(|_| "verify Archive after the worn gear SDK proof")?;
    print_line(&format!(
        "Worn gear SDK source witness: {}; three selected component families and one linked macro",
        identity.join(" ")
    ));
    Ok(())
}

fn check(
    sdk: &ParsedCatalogQueries<'_>,
    components: &CatalogComponentEvidence<'_>,
    definitions: &DefinitionEvidence<'_, '_>,
    [suit, clothing, radar]: [u32; 3],
) -> TestResult {
    let target = sdk.with_suit_armor(
        CatalogRecordSelection::RecordIndex(suit),
        None,
        |snapshot| verify_suit(components, &snapshot, suit),
    )??;
    sdk.with_clothing(
        CatalogRecordSelection::RecordIndex(clothing),
        None,
        |snapshot| {
            verify_component(
                components,
                &snapshot,
                clothing,
                CLOTHING,
                "/configurations/clothing/rows",
                Clothing::owner,
            )
        },
    )??;
    sdk.with_item_radars(
        CatalogRecordSelection::RecordIndex(radar),
        None,
        |snapshot| {
            verify_component(
                components,
                &snapshot,
                radar,
                RADAR,
                "/configurations/itemRadars/rows",
                ItemRadar::owner,
            )
        },
    )??;
    sdk.with_damage_resistance_macros(
        CatalogRecordSelection::RecordIndex(target),
        None,
        |snapshot| {
            definitions.verify_resistance(&snapshot, target, |full, tree, trace| {
                assert!(
                    count_macro_values(full, tree, trace)? > 0,
                    "the original macro contributes typed values"
                );
                Ok(())
            })
        },
    )?
}

fn verify_suit(
    components: &CatalogComponentEvidence<'_>,
    snapshot: &EquipmentSnapshot<'_, SuitArmor<'_>>,
    suit: u32,
) -> TestResult<u32> {
    let mut first_target = None;
    let mut checked = 0;
    components.verify(
        snapshot,
        suit,
        &[SUIT],
        "/configurations/suitArmor/rows",
        SuitArmor::owner,
        |row, full, raw, trace| {
            checked += check_fields(full, raw, trace, SUIT)?;
            let target = macro_link(full, raw, trace)?;
            assert!(
                row.damage_resistance()
                    .value()
                    .and_then(|link| link.resolved_index())
                    == Some(target),
                "the typed suit link retains the exact target"
            );
            first_target.get_or_insert(target);
            Ok(())
        },
    )?;
    assert!(
        checked > 0,
        "one or more original typed suit cells were checked"
    );
    first_target.ok_or_else(|| "the selected suit must resolve an original resistance macro".into())
}

fn verify_component<Row: Serialize>(
    components: &CatalogComponentEvidence<'_>,
    snapshot: &EquipmentSnapshot<'_, Row>,
    index: u32,
    kind: &str,
    rows: &str,
    owner: impl Fn(&Row) -> &ComponentOwner,
) -> TestResult {
    let mut checked = 0;
    components.verify(
        snapshot,
        index,
        &[kind],
        rows,
        owner,
        |_, full, raw, trace| {
            checked += check_fields(full, raw, trace, kind)?;
            Ok(())
        },
    )?;
    assert!(checked > 0, "one or more original typed cells were checked");
    Ok(())
}

fn check_fields<'source>(
    full: &Value,
    component: &StructValue<'source>,
    trace: &Trace<'_, 'source>,
    kind: &str,
) -> TestResult<usize> {
    assert!(
        proof::text(full, "/sourceType/value")? == kind,
        "same original concrete component declaration"
    );
    compare_values(full, component, trace, kind)
}
