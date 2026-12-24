// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_export::{CatalogError, CatalogPublicationMode};
use p4kx_extraction::{
    Archive, CancelToken, DataForgeEntry, DataForgeOrigin, EvidenceStatus, InputScope,
    PhysicalSourceKind, SourceLocation,
};

use serde_json::{Value, json};

use super::{
    COMPOSITION, ENTITY, HARVESTABLE, PARAMS, PRESET_PLACED, RESOURCE, TestResult, build, entry,
    guid, write_archive,
};
use crate::commodity_v3_fixture;
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

const PROVIDERS: &str = "harvestableProviderPresets";

#[test]
fn provider_queries_match_the_canonical_source_link_and_skip_placements() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive =
        Archive::open_with_key(write_archive(dir.path())?, Some(p4kx_testkit::test_key()))?;
    let decoded = DataForgeEntry::read(&archive)?;
    let mut options = commodity_v3_fixture::options();
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let catalog = FixtureCatalogs::build(&archive, &decoded, options)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &decoded,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    let all = session.read_harvestable_provider_presets(CatalogRecordSelection::All, None)?;
    assert_marker_inventory(&all.source_inventory);
    let parsed = session.parsed(None)?;
    let values = parsed
        .values_only()
        .read_harvestable_provider_presets(CatalogRecordSelection::All, None)?;
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "provider reads are unassessed"
    );
    crate::sdk_marker_values::check(&all.rows, &values.rows)?;
    assert_eq!(
        values.selection.unreadable_headers, all.coverage.unreadable_headers,
        "header failures"
    );
    assert_eq!(
        values.selection.unreadable_bodies, all.coverage.unreadable_bodies,
        "body failures"
    );
    assert_eq!(
        values.selection.skipped_leftovers, all.coverage.skipped_leftovers,
        "excluded leftovers"
    );
    let expected = catalog.markers[PROVIDERS]
        .as_array()
        .ok_or("provider rows in Catalog")?;
    let actual = all
        .rows
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(
        actual.as_slice(),
        expected,
        "every provider has the same canonical fields"
    );
    verify_original_inputs(&catalog, &decoded, expected.len())?;
    let selected = entry(&catalog.markers, PROVIDERS, PRESET_PLACED)?;
    let position = expected
        .iter()
        .position(|row| row == selected)
        .ok_or("selected provider row")?;
    verify_original_group(&catalog, selected, position)?;
    verify_selected_providers(&session, selected)
}

fn verify_original_inputs(
    catalog: &FixtureCatalogs,
    decoded: &DataForgeEntry,
    rows: usize,
) -> TestResult {
    let DataForgeOrigin::Archive(original) = decoded.origin() else {
        return Err("the synthetic provider input must be an Archive Entry".into());
    };
    let expected = original.entry().index();
    for position in 0..rows {
        let sources = catalog.row_sources(&format!("/{PROVIDERS}/{position}"))?;
        let [source] = sources.as_slice() else {
            return Err("only DataForge supplies canonical provider evidence".into());
        };
        let entry = match source.kind() {
            PhysicalSourceKind::ArchiveEntry(entry) => entry.entry_index(),
            PhysicalSourceKind::ArchiveEntryProof(entry) => {
                usize::try_from(entry.entry_index().get())?
            }
            _ => return Err("a non-Entry supplied canonical provider evidence".into()),
        };
        assert_eq!(
            entry, expected,
            "the provider cites the original DataForge Entry"
        );
    }
    Ok(())
}

fn verify_original_group(
    catalog: &FixtureCatalogs,
    selected: &Value,
    position: usize,
) -> TestResult {
    let owner = selected
        .pointer("/recordIndex/value")
        .and_then(Value::as_u64)
        .ok_or("original provider owner")?;
    assert!(
        catalog
            .contributors(&format!("/{PROVIDERS}/{position}/groups"))?
            .iter()
            .any(|used| {
                used.scope() == InputScope::Payload
                    && matches!(used.location(),
            SourceLocation::Subresource { namespace, indices, .. }
                if namespace == "dataforgeValue" && indices.first() == Some(&owner))
            }),
        "the authored groups cite their actual provider Record"
    );
    Ok(())
}

fn verify_selected_providers(session: &CatalogQuerySession<'_>, expected: &Value) -> TestResult {
    let guid = guid(PRESET_PLACED).parse()?;
    let position = expected
        .pointer("/recordIndex/value")
        .and_then(Value::as_u64)
        .ok_or("provider position")?;
    for selection in [
        CatalogRecordSelection::Guid(guid),
        CatalogRecordSelection::RecordIndex(u32::try_from(position)?),
    ] {
        let selected = session.read_harvestable_provider_presets(selection, None)?;
        assert_marker_inventory(&selected.source_inventory);
        let values = session
            .parsed(None)?
            .values_only()
            .read_harvestable_provider_presets(selection, None)?;
        crate::sdk_marker_values::check(&selected.rows, &values.rows)?;
        let [row] = selected.rows.as_slice() else {
            return Err("one selected provider".into());
        };
        assert_eq!(
            &serde_json::to_value(row)?,
            expected,
            "selected values and markers agree"
        );
        assert!(
            row.groups.origin().source_uses_refs().is_empty(),
            "the selected groups retain only their markers"
        );
    }

    let parsed = session.parsed(None)?;
    let cancel = CancelToken::default();
    cancel.cancel();
    assert!(
        matches!(
            parsed
                .values_only()
                .read_harvestable_provider_presets(CatalogRecordSelection::All, Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "cancelled provider values are discarded"
    );
    assert!(
        matches!(
            session.read_harvestable_provider_presets(
                CatalogRecordSelection::Guid(guid),
                Some(&cancel)
            ),
            Err(CatalogError::Cancelled)
        ),
        "a cancelled request publishes no partial result"
    );
    Ok(())
}

#[test]
fn a_provider_preset_follows_each_harvestable_to_its_composition() -> TestResult {
    let (_, catalog) = build(None)?;
    let preset = entry(&catalog, "harvestableProviderPresets", PRESET_PLACED)?;
    assert_eq!(preset["className"]["value"], "HPP_Placed");
    let group = &preset["groups"]["value"][0]["value"];
    assert_eq!(group["groupName"]["value"], "SpaceShip_Mineables");
    let elements = &group["harvestables"]["value"];
    let from_preset = &elements[0]["value"];
    let from_entity = &elements[1]["value"];
    assert_eq!(
        from_preset["harvestable"]["value"]["guid"]["value"],
        guid(HARVESTABLE)
    );
    assert_eq!(from_preset["relativeProbability"]["value"]["finite"], 22.0);
    assert_eq!(
        from_preset.pointer("/geometries/value/0/value/tag/value/guid/value"),
        Some(&json!(guid(RESOURCE)))
    );
    assert_eq!(
        from_preset["spawn"]["presetClassName"]["value"],
        "Mining_Iron"
    );
    assert_eq!(
        from_preset["spawn"]["entitySelection"]["value"],
        "presetFallback"
    );
    assert_eq!(from_entity["spawn"]["entitySelection"]["value"], "override");
    assert_eq!(from_entity["harvestable"]["state"], "null");
    assert_eq!(from_entity["spawn"]["presetEntityClass"], Value::Null);
    for element in [from_preset, from_entity] {
        let entity = &element["spawn"]["entity"]["value"];
        assert_eq!(entity["guid"]["value"], guid(ENTITY));
        let mining = &entity["miningParams"]["value"];
        assert_eq!(
            mining["composition"]["value"]["guid"]["value"],
            guid(COMPOSITION)
        );
        assert_eq!(
            mining["globalParams"]["value"]["guid"]["value"],
            guid(PARAMS)
        );
        assert_eq!(mining["composition"]["sourceSetComplete"], true);
        assert!(
            mining["composition"]["sourceUsesRefs"]
                .as_array()
                .is_some_and(|refs| !refs.is_empty())
        );
    }
    verify_provider_area(preset)
}

fn verify_provider_area(preset: &Value) -> TestResult {
    let area = preset
        .pointer("/areas/value/0/value")
        .ok_or("authored provider area")?;
    assert_eq!(
        area.pointer("/name/value"),
        Some(&json!("Acidic")),
        "authored area name"
    );
    assert_eq!(
        area.pointer("/globalModifier/value/finite"),
        Some(&json!(1.0)),
        "authored global modifier"
    );
    assert_eq!(
        area.pointer("/areaType/value/objectPresetPaths/value/0/value"),
        Some(&json!(
            "Libs/ObjectPresets/PU/system/stanton/hurston/acidic_pools_01.opr"
        )),
        "authored object preset path"
    );
    verify_provider_modifier(preset, area)
}

fn verify_provider_modifier(preset: &Value, area: &Value) -> TestResult {
    let modifier = area
        .pointer("/modifiers/value/0/value")
        .ok_or("authored area modifier")?;
    assert_eq!(
        modifier.pointer("/modifier/value/finite"),
        Some(&json!(0.0)),
        "zero remains an authored value"
    );
    let target = modifier
        .pointer("/harvestableElement/value")
        .ok_or("area modifier target")?;
    assert_eq!(
        target.get("type"),
        Some(&json!("instance")),
        "target kind is an owned instance"
    );
    assert_eq!(
        target.pointer("/reference/recordGuid/value"),
        Some(&json!(guid(PRESET_PLACED))),
        "target retains the provider GUID"
    );
    let source_index = preset
        .pointer("/recordIndex/value")
        .ok_or("provider Record index")?;
    assert_eq!(
        target.pointer("/reference/targetRecordIndex/value"),
        Some(source_index),
        "target retains the physical Record position"
    );
    let slot = target
        .pointer("/reference/providerSlot/value")
        .ok_or("same-provider slot")?;
    assert_eq!(
        slot.pointer("/groupIndex/value"),
        Some(&json!(0)),
        "authored group index"
    );
    assert_eq!(
        slot.pointer("/harvestableIndex/value"),
        Some(&json!(0)),
        "authored element index"
    );
    Ok(())
}
