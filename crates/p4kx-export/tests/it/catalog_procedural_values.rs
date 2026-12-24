// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_extraction::{CancelToken, EvidenceMode, SourcedValue};

use super::{RECOIL, fixture, procedural_fixture};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

#[path = "../support/sdk_component_parity.rs"]
mod parity;

fn check_setup_order<'source, T>(
    setups: &SourcedValue<Vec<SourcedValue<T>>>,
    name: impl Fn(&T) -> Option<&'source str>,
    expected: [&str; 2],
) -> TestResult {
    let slots = setups.value().ok_or("authored setup slots")?;
    let actual = slots.iter().map(|slot| slot.value().and_then(&name));
    assert!(
        actual.eq(expected.map(Some)),
        "authored filter order {expected:?}"
    );
    Ok(())
}

#[test]
fn recoil_values_keep_action_settings_aliases_and_modifier_fields() -> TestResult {
    const UNREADABLE: u32 = fixture::ACTOR_RECOIL_ALIAS_INDEX + 1;
    let database = fixture::database_with_actor_recoil()
        .record(fixture::actor_recoil_record("Unreadable").with_instance_index(u16::MAX));
    let (_folder, archive) = common::open(&database, DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let action = CatalogRecordSelection::RecordIndex(RECOIL);
    values.with_weapon_recoil_definitions(action, None, |result| -> TestResult {
        let [row] = result.rows.as_slice() else {
            return Err("one action recoil definition".into());
        };
        assert_eq!(
            row.aim().origin().evidence_mode(),
            EvidenceMode::ValuesOnly,
            "a nested recoil block retains no encryption marker"
        );
        parsed.with_weapon_recoil_definitions(action, None, |checked| {
            let [original] = checked.rows() else {
                return Err("one checked action recoil definition".into());
            };
            assert_eq!(
                original.aim().origin().contains_encrypted_source(),
                Some(true),
                "checked mode remains local to the nested call"
            );
            parity::check(&checked, &result)
        })?
    })??;
    let guid = CatalogRecordSelection::Guid(common::guid(fixture::ACTOR_RECOIL_GUID).parse()?);
    parsed.with_actor_procedural_recoil_configs(guid, None, |checked| {
        values.with_actor_procedural_recoil_configs(guid, None, |result| {
            let [original, _] = result.rows.as_slice() else {
                return Err("both readable actor aliases".into());
            };
            check_setup_order(
                original.setups(),
                |setup| setup.filter().name.value().copied(),
                ["FixtureRecoil", "FixtureBrace"],
            )?;
            assert_eq!(
                result.selection.unreadable_bodies,
                [UNREADABLE],
                "a broken alias must stay visible"
            );
            parity::check(&checked, &result)
        })?
    })??;
    let modifier = CatalogRecordSelection::RecordIndex(fixture::ACTOR_MODIFIER_INDEX);
    parsed.with_actor_procedural_recoil_modifiers(modifier, None, |checked| {
        values.with_actor_procedural_recoil_modifiers(modifier, None, |result| {
            assert_eq!(result.rows.len(), 1, "selected modifier");
            parity::check(&checked, &result)
        })?
    })??;
    Ok(())
}

#[test]
fn animation_values_keep_ordered_setups_and_resolved_clip_links() -> TestResult {
    let (_folder, archive) = common::open(&procedural_fixture::database(), DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let all = CatalogRecordSelection::All;
    parsed.with_weapon_procedural_animations(all, None, |checked| {
        values.with_weapon_procedural_animations(all, None, |result| {
            let [original, _] = result.rows.as_slice() else {
                return Err("both physical animations".into());
            };
            check_setup_order(
                original.setups(),
                |setup| setup.filter().name.value().copied(),
                ["FixtureAim", "FixtureAction"],
            )?;
            parity::check(&checked, &result)
        })?
    })??;
    let clip = CatalogRecordSelection::RecordIndex(procedural_fixture::CLIP_INDEX);
    parsed.with_weapon_procedural_clips(clip, None, |checked| {
        values.with_weapon_procedural_clips(clip, None, |result| {
            assert_eq!(result.rows.len(), 1, "selected clip");
            parity::check(&checked, &result)
        })?
    })??;
    Ok(())
}

#[test]
fn resolved_clip_link_does_not_require_a_readable_target_body() -> TestResult {
    let clip = procedural_fixture::clip().with_instance_index(u16::MAX);
    let database = procedural_fixture::database_with_clip(clip);
    let (_folder, archive) = common::open(&database, DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let animation = CatalogRecordSelection::RecordIndex(procedural_fixture::ANIMATION_INDEX);
    let index = values.with_weapon_procedural_animations(
        animation,
        None,
        |result| -> TestResult<u32> {
            assert!(
                result.selection.unreadable_bodies.is_empty(),
                "a linked clip lies outside the animation selection"
            );
            let [row] = result.rows.as_slice() else {
                return Err("one selected animation".into());
            };
            let slots = row.setups().value().ok_or("authored setup slots")?;
            let first = slots
                .first()
                .ok_or("first slot")?
                .value()
                .ok_or("first setup")?;
            let [link] = first
                .clips()
                .value()
                .ok_or("authored clip array")?
                .as_slice()
            else {
                return Err("one linked clip".into());
            };
            let index = link
                .value()
                .and_then(|clip| clip.resolved_index())
                .ok_or("resolved clip")?;
            assert_eq!(
                index,
                procedural_fixture::CLIP_INDEX,
                "physical clip header"
            );
            Ok(index)
        },
    )??;
    values.with_weapon_procedural_clips(
        CatalogRecordSelection::RecordIndex(index),
        None,
        |result| {
            assert!(result.rows.is_empty(), "the broken clip cannot yield a row");
            assert_eq!(
                result.selection.unreadable_bodies,
                [index],
                "the clip read reports its own failure"
            );
        },
    )?;
    Ok(())
}

#[test]
fn empty_values_distinguish_declarations_and_respect_cancellation() -> TestResult {
    let (_folder, archive) = common::open(&fixture::database(), DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let all = CatalogRecordSelection::All;
    values.with_actor_procedural_recoil_configs(all, None, |result| {
        assert!(result.rows.is_empty(), "no matching Records");
        assert!(
            matches!(result.availability, DatasetAvailability::Available),
            "the configuration type is declared"
        );
    })?;
    values.with_actor_procedural_recoil_modifiers(all, None, |result| {
        assert!(result.rows.is_empty(), "no matching declaration");
        assert!(
            matches!(result.availability, DatasetAvailability::Absent),
            "the modifier type is absent"
        );
    })?;
    let cancel = CancelToken::new();
    cancel.cancel();
    let mut visited = false;
    let stopped = values.with_weapon_recoil_definitions(all, Some(&cancel), |_| visited = true);
    assert!(
        matches!(stopped, Err(CatalogError::Cancelled)),
        "pre-cancelled definition query"
    );
    assert!(!visited, "a cancelled read cannot supply a result");
    Ok(())
}
