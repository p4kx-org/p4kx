// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::game_modes::{
    self, ArenaLoadoutItemSlot, ArenaLoadoutLayer, ArenaLoadoutPreset, ArenaLoadoutSetup,
    ArenaSpawnLoadout, SpawnLoadoutPreset, SpawnLoadoutPresetsSnapshot,
};
use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogRecordSelection};
use p4kx_extraction::{Language, SourceValueState};

use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

#[path = "arena_loadout_presets_fixture.rs"]
mod fixture;

#[test]
fn arena_loadout_presets_retain_order_links_and_historical_absence() -> TestResult {
    for layout in [
        fixture::Layout::Historical,
        fixture::Layout::FlatCustomLoadout,
        fixture::Layout::InlineCustomLoadout,
    ] {
        let (_folder, archive) = common::open(&fixture::database(layout), DcbOrigin::Encrypted)?;
        game_modes::with_spawn_loadout_presets(
            &archive,
            CatalogRecordSelection::All,
            CatalogLanguageSelection::Selected(&[Language::English]),
            None,
            |snapshot| check_rows(&snapshot, layout),
        )??;
    }
    Ok(())
}

fn check_rows(snapshot: &SpawnLoadoutPresetsSnapshot<'_>, layout: fixture::Layout) -> TestResult {
    let [
        SpawnLoadoutPreset::Mode(mode),
        SpawnLoadoutPreset::Layer(layer),
    ] = snapshot.rows()
    else {
        return Err("one matching physical mode and one layer".into());
    };
    assert!(
        snapshot.coverage().incomplete_fields.is_empty(),
        "all supported source layouts project completely"
    );
    check_mode(snapshot, layout, mode, layer)?;
    check_layer(layer)
}

fn check_mode(
    snapshot: &SpawnLoadoutPresetsSnapshot<'_>,
    layout: fixture::Layout,
    mode: &ArenaSpawnLoadout<'_>,
    layer: &ArenaLoadoutLayer<'_>,
) -> TestResult {
    assert_eq!(
        mode.game_mode_id().value(),
        Some(&"FixtureFlight"),
        "authored game mode enum"
    );
    let setup = mode
        .spawning()
        .value()
        .and_then(|spawning| spawning.player_spawn_properties().value())
        .and_then(|properties| properties.loadout_setup().value())
        .ok_or("authored loadout setup")?;
    let forced = setup.forced_loadout().value().ok_or("forced layer")?;
    assert_eq!(
        forced.target_record_index().value(),
        layer.source().record_index().value(),
        "forced layer physical target"
    );
    assert_eq!(
        forced.guid().value(),
        layer.source().guid().value(),
        "forced layer stable identity"
    );
    check_custom_loadout(snapshot, layout, setup)
}

fn check_custom_loadout(
    snapshot: &SpawnLoadoutPresetsSnapshot<'_>,
    layout: fixture::Layout,
    setup: &ArenaLoadoutSetup<'_>,
) -> TestResult {
    let icon = setup.custom_loadout_icon();
    match layout {
        fixture::Layout::Historical => {
            assert_eq!(icon.state(), SourceValueState::Absent, "historical icon");
            assert_eq!(
                setup.custom_loadout_in_preset_selection().state(),
                SourceValueState::Absent,
                "historical selection rule"
            );
            assert_eq!(
                setup.custom_loadout_display_name().state(),
                SourceValueState::Absent,
                "historical custom display name"
            );
            assert_eq!(
                setup.custom_loadout().state(),
                SourceValueState::Absent,
                "historical layout has no inline preset"
            );
        }
        fixture::Layout::FlatCustomLoadout => {
            assert_eq!(icon.value(), Some(&"ui/fixture.tif"), "authored icon path");
            assert_eq!(
                icon.origin().contains_encrypted_source(),
                Some(true),
                "icon reference came from encrypted DataForge"
            );
            assert_eq!(
                setup.custom_loadout_in_preset_selection().value(),
                Some(&"Included"),
                "authored custom selection rule"
            );
            let display = setup
                .custom_loadout_display_name()
                .value()
                .ok_or("authored custom label")?;
            assert!(
                snapshot.game_texts().iter().any(|text| {
                    text.id().value() == Some(display) && text.key().value() == Some(&"@shared")
                }),
                "custom label resolves in the protected game-text table"
            );
            assert_eq!(
                setup.custom_loadout().state(),
                SourceValueState::Absent,
                "flat layout has no inline preset"
            );
        }
        fixture::Layout::InlineCustomLoadout => {
            return check_inline_custom_loadout(snapshot, setup);
        }
    }
    Ok(())
}

fn check_inline_custom_loadout(
    snapshot: &SpawnLoadoutPresetsSnapshot<'_>,
    setup: &ArenaLoadoutSetup<'_>,
) -> TestResult {
    assert_eq!(
        setup.custom_loadout_display_name().state(),
        SourceValueState::Absent,
        "inline layout has no flat display name"
    );
    assert_eq!(
        setup.custom_loadout_icon().state(),
        SourceValueState::Absent,
        "inline layout has no flat icon"
    );
    assert_eq!(
        setup.custom_loadout_in_preset_selection().value(),
        Some(&"IncludedAsDefault"),
        "inline layout retains the authored selection policy"
    );
    let preset = setup
        .custom_loadout()
        .value()
        .ok_or("inline custom preset")?;
    assert_eq!(preset.icon().value(), Some(&"ui/custom.tif"), "inline icon");
    assert_eq!(
        preset.icon().origin().contains_encrypted_source(),
        Some(true),
        "inline icon came from encrypted DataForge"
    );
    let display = preset.display_name().value().ok_or("inline display name")?;
    assert!(
        snapshot.game_texts().iter().any(|entry| {
            entry.id().value() == Some(display) && entry.key().value() == Some(&"@shared")
        }),
        "inline display name resolves in the protected game-text table"
    );
    check_preset_items(preset)
}

fn check_layer(layer: &ArenaLoadoutLayer<'_>) -> TestResult {
    let [preset] = layer
        .shared_loadouts()
        .value()
        .ok_or("shared presets")?
        .as_slice()
    else {
        return Err("one authored preset".into());
    };
    let preset = preset.value().ok_or("readable preset")?;
    assert!(
        layer.team_loadouts().value().is_some_and(Vec::is_empty),
        "the authored empty team list is present"
    );
    check_preset_items(preset)
}

fn check_preset_items(preset: &ArenaLoadoutPreset<'_>) -> TestResult {
    let [first, second] = preset
        .item_slots()
        .value()
        .ok_or("preset item slots")?
        .as_slice()
    else {
        return Err("two ordered preset slots".into());
    };
    let first = first.value().ok_or("first item slot")?;
    let second = second.value().ok_or("second item slot")?;
    assert_eq!(
        first.slot().value(),
        Some(&"FixtureHelmet"),
        "first slot label"
    );
    assert_eq!(
        second.slot().value(),
        Some(&"FixtureUndersuit"),
        "second slot label"
    );
    assert_eq!(
        second.item().state(),
        SourceValueState::Null,
        "empty item reference retains its authored slot"
    );
    check_item(first)
}

fn check_item(first: &ArenaLoadoutItemSlot<'_>) -> TestResult {
    let [attachment] = first
        .attachments()
        .value()
        .ok_or("attachment array")?
        .as_slice()
    else {
        return Err("one original attachment".into());
    };
    let attachment = attachment.value().ok_or("attachment")?;
    assert_eq!(
        attachment.attachment_slot().value(),
        Some(&"FixtureAttachment"),
        "the attachment keeps its original slot label"
    );
    assert_eq!(
        attachment
            .attachment_class()
            .value()
            .and_then(|reference| reference.resolved_index()),
        first
            .item()
            .value()
            .and_then(|reference| reference.resolved_index()),
        "the attachment link resolves to the same physical fixture item"
    );
    let [explicit] = first
        .explicit_items()
        .value()
        .ok_or("explicit bindings")?
        .as_slice()
    else {
        return Err("one original explicit binding".into());
    };
    assert_eq!(
        explicit
            .value()
            .ok_or("explicit binding")?
            .item_port()
            .value(),
        Some(&"helmet"),
        "explicit binding keeps its authored item port"
    );
    Ok(())
}
