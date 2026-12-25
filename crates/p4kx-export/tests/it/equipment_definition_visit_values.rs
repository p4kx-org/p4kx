// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::ItemDefinitionSelection;
use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_extraction::Language;

use super::{DcbOrigin, TestResult, common, fixture};

use crate::sdk_marker_values as markers;

#[test]
fn values_keep_item_aliases_missing_indices_and_selected_locales() -> TestResult {
    let (_folder, archive) = common::open(
        &fixture::database(fixture::Layout::Complete),
        DcbOrigin::Encrypted,
    )?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English, Language::German]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let mut owners = Vec::new();
    let result = parsed.values_only().visit_item_definitions(
        ItemDefinitionSelection::RecordIndices(&[91, 1, 2, 1, 0, 90, 91]),
        None,
        |index, values| -> TestResult {
            owners.push(index);
            let owner = ItemDefinitionSelection::RecordIndices(&[index]);
            let checked =
                parsed.visit_item_definitions(owner, None, |_, snapshot| -> TestResult {
                    markers::check(snapshot.rows(), &values.rows)?;
                    markers::check(snapshot.public_names(), &values.public_names)?;
                    markers::check(snapshot.game_texts(), &values.game_texts)?;
                    assert_eq!(
                        values.available_languages,
                        snapshot.available_languages(),
                        "locales"
                    );
                    Ok(())
                })?;
            assert_eq!(checked.owner_count(), 1, "selected owner");
            Ok(())
        },
    )?;
    assert_eq!(owners, [0, 1], "aliases in physical order");
    assert_eq!(
        result.missing_record_indices,
        [90, 91],
        "unique absent indices"
    );
    assert_eq!((result.owner_count, result.row_count), (2, 2), "totals");
    Ok(())
}
