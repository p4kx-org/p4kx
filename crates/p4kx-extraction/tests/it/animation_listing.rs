// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Listing the animations next to a model from their headers.

#[path = "animation_listing_fixture.rs"]
mod fixture;

use std::error::Error;

use p4kx_extraction::animation_headers::AnimationSourceHeaders;
use p4kx_extraction::model_info;
use p4kx_extraction::{
    AnimationChoice, AnimationListing, AnimationSet, Archive, ArchiveAnimationRead,
    ArchiveAnimationValues, ArchivePositionedAnimation, ConversionError, EvidenceStatus,
    FieldOrigin, FieldOrigins, PathIndex, SourceInventory, SourceLocation, SourceUses,
};
use p4kx_testkit::{ArchiveBuilder, TestAnimation, TestDba, TestEntry, TestTrack};

use fixture::{MODEL, animation, archive, unknown_format};

type TestResult = Result<(), Box<dyn Error>>;

#[test]
fn owned_headers_preserve_the_record_and_its_versioned_timing_intervals() -> TestResult {
    let database = TestDba::new().animation(animation("door.caf"));
    for (path, bytes, length, end_offset) in [
        ("door.caf", animation("door.caf").caf(), 48, 16),
        ("door.dba", database.bytes(), 48, 16),
        ("door.dba", database.compact_metadata().bytes(), 44, 12),
    ] {
        let headers = AnimationSourceHeaders::read(path, &bytes)?;
        let clip = headers.clips.first().ok_or("clip")?;
        let start = clip.metadata_range.start;
        assert_eq!(clip.metadata_range.end, start + length);
        let range = usize::try_from(start)?..usize::try_from(start + length)?;
        assert_eq!(bytes.get(range), Some(clip.metadata_bytes.as_ref()));
        assert_eq!(clip.timing_coordinates.flags(), start..start + 4);
        assert_eq!(clip.timing_coordinates.frame_rate(), start + 4..start + 6);
        let end = start + end_offset;
        assert_eq!(clip.timing_coordinates.end_frame(), end..end + 4);
        assert_eq!(clip.timing.as_ref().map(|timing| timing.end_frame), Ok(30));
    }
    Ok(())
}

#[test]
fn the_listing_finds_what_reading_in_full_finds() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = archive(&dir)?;
    let index = PathIndex::new(&archive);

    let listing = AnimationListing::from_archive(&index, MODEL, &[])?;
    let set = AnimationSet::from_archive(&index, MODEL, &AnimationChoice::All, &[])?;

    assert_eq!(listing.files, set.files, "files");
    assert_eq!(listing.origins, set.origins, "origins");
    assert_eq!(listing.unread, set.unread, "additive and unreadable ones");
    assert_eq!(listing.animations.len(), set.animations.len(), "count");
    for (header, full) in listing.animations.iter().zip(&set.animations) {
        assert_eq!(header.name, full.name, "name");
        assert_eq!(header.keys, full.key_count(), "keys of {}", full.name);
        assert_eq!(
            header.end_frame, full.end_frame,
            "end frame of {}",
            full.name
        );
        assert_eq!(header.controller_ids.len(), full.tracks.len(), "tracks");
    }
    Ok(())
}

#[test]
fn the_listing_reports_an_additive_animation_and_a_broken_file_as_unread() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = archive(&dir)?;
    let index = PathIndex::new(&archive);

    let listing = AnimationListing::from_archive(&index, MODEL, &[])?;

    let names: Vec<&str> = listing
        .animations
        .iter()
        .map(|header| header.name.as_str())
        .collect();
    assert_eq!(names, ["open", "open"], "the plain ones");
    let unread: Vec<&str> = listing
        .unread
        .iter()
        .map(|unread| unread.name.as_deref().unwrap_or(unread.source.as_str()))
        .collect();
    assert!(
        unread.contains(&"close"),
        "the additive one of the database: {unread:?}"
    );
    assert!(
        unread.contains(&"lift_add"),
        "the additive file: {unread:?}"
    );
    assert!(
        unread.contains(&"Data\\Objects\\broken.caf"),
        "the broken file: {unread:?}"
    );
    Ok(())
}

#[test]
fn a_source_that_does_not_exist_is_an_error() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = archive(&dir)?;
    let index = PathIndex::new(&archive);

    let result = AnimationListing::from_archive(&index, MODEL, &["Data\\none.caf".to_owned()]);

    assert!(
        matches!(result, Err(ConversionError::UnknownEntry(_))),
        "{result:?}"
    );
    Ok(())
}

#[test]
fn a_caf_named_as_a_source_is_decoded_and_a_refused_key_format_is_an_error() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = archive(&dir)?;
    let index = PathIndex::new(&archive);

    let result =
        AnimationListing::from_archive(&index, MODEL, &["Data\\Other\\badkeys.caf".to_owned()]);

    assert!(
        matches!(result, Err(ConversionError::Animation { .. })),
        "{result:?}"
    );
    Ok(())
}

#[test]
fn a_database_named_as_a_source_is_decoded_and_a_refused_animation_is_unread() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = archive(&dir)?;
    let index = PathIndex::new(&archive);

    let listing =
        AnimationListing::from_archive(&index, MODEL, &["Data\\Other\\badpack.dba".to_owned()])?;

    let names: Vec<&str> = listing
        .animations
        .iter()
        .filter(|header| header.name == "good" || header.name == "bad")
        .map(|header| header.name.as_str())
        .collect();
    assert_eq!(names, ["good"], "the readable one is listed");
    assert!(
        listing
            .unread
            .iter()
            .any(|unread| unread.name.as_deref() == Some("bad")),
        "the refused one is unread: {:?}",
        listing.unread
    );
    Ok(())
}

#[test]
fn the_selected_physical_animation_keeps_its_clip_and_controller_ordinals() -> TestResult {
    let dir = tempfile::tempdir()?;
    for caf_first in [false, true] {
        let path = dir.path().join("Data.p4k");
        let caf = if caf_first {
            "Data\\Animations\\a\\extend.caf"
        } else {
            "Data\\Animations\\z\\extend.caf"
        };
        let dba = "Data\\Animations\\m\\pack.dba";
        let clip = || {
            TestAnimation::new("extend.caf", 30)
                .track(TestTrack::new(17))
                .track(TestTrack::new(17).positions(&[(0, [0.0; 3]), (30, [3.0; 3])]))
        };
        let database = TestDba::new()
            .animation(unknown_format())
            .animation(clip().additive())
            .animation(clip());
        ArchiveBuilder::new()
            .entry(TestEntry::stored(caf, clip().caf()))
            .entry(TestEntry::stored(dba, database.bytes()).encrypted())
            .write_to(&path)?;
        let archive = Archive::open_with_key(&path, Some(p4kx_testkit::test_key()))?;
        let index = PathIndex::new(&archive);
        let extra = [dba.to_owned(), caf.to_owned()];
        let observed =
            ArchivePositionedAnimation::read_first_non_additive(&index, "extend.caf", &extra)?
                .ok_or("the admitted clip")?;
        assert_positioned(&index, &observed, &extra, if caf_first { caf } else { dba })?;
        assert_eq!(
            observed.animation().clip_ordinal(),
            if caf_first { 0 } else { 2 },
            "physical clip ordinal includes skipped and losing clips"
        );
    }
    Ok(())
}

fn assert_positioned(
    index: &PathIndex<'_>,
    observed: &ArchivePositionedAnimation,
    extra: &[String],
    chosen: &str,
) -> TestResult {
    let actual = index
        .find(chosen)
        .and_then(|entry| index.archive().entry_origin(entry))
        .ok_or("the original selected physical Entry")?;
    assert_eq!(
        observed
            .origin()
            .ok_or("the selected Entry origin")?
            .binding(),
        actual.binding(),
        "only the actual selected Archive Entry supplies the clip"
    );
    let choice = AnimationChoice::Named(vec!["extend.caf".to_owned()]);
    let baseline = AnimationSet::from_folders(index, &[], &choice, extra)?
        .animations
        .into_iter()
        .find(|animation| !animation.additive)
        .ok_or("normal selected animation")?;
    let positioned = observed.animation();
    assert_eq!(
        positioned.animation(),
        &baseline,
        "the ordinary decoder result"
    );
    assert_eq!(
        positioned.controller_ordinal(0),
        Some(1),
        "the admitted track retains the original controller after an empty one"
    );
    assert_eq!(
        positioned.controller_ordinal(1),
        None,
        "no decoded second track"
    );
    Ok(())
}

#[test]
fn selected_database_fields_retain_the_physical_clip_ordinal() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = archive(&dir)?;
    let index = PathIndex::new(&archive);
    let choice = AnimationChoice::Named(vec!["close".to_owned()]);
    let found = ArchiveAnimationRead::for_model(&index, MODEL, &choice, &[])?;
    assert_eq!(
        found.set().animations.len(),
        1,
        "only the second DBA clip is selected"
    );

    let full = SourceUses::new();
    let fields = found
        .clip_field_origins(0, &full)?
        .ok_or("selected clip fields")?;
    let inventory = full.freeze()?;
    for (field, origin) in [
        ("databasePath", &fields.name),
        ("additive", &fields.additive),
        ("frames_per_second", &fields.duration_seconds),
        ("end_frame", &fields.duration_seconds),
    ] {
        let indices =
            coordinates_of(&inventory, origin, field).ok_or("original field coordinates")?;
        assert!(
            matches!(indices, [1, _, start, end] if start < end),
            "original DBA ordinal and half-open {field} range: {indices:?}"
        );
    }
    let name_only = SourceUses::new();
    let name = found
        .clip_name_origin(0, &name_only)?
        .ok_or("selected clip name")?;
    let inventory = name_only.freeze()?;
    assert!(
        coordinates_of(&inventory, &name, "databasePath").is_some(),
        "name-only proof retains the original name"
    );
    assert!(
        inventory.iter_uses().all(|site| {
            !matches!(
                site.location(),
                SourceLocation::Subresource { namespace, field, .. }
                    if namespace == "cryEngineAnimation" && field != "databasePath"
            )
        }),
        "name-only proof does not register authored timing or flags"
    );
    Ok(())
}

fn coordinates_of<'inventory>(
    inventory: &'inventory SourceInventory,
    origin: &FieldOrigin,
    field: &str,
) -> Option<&'inventory [u64]> {
    inventory
        .iter_uses()
        .filter(|site| origin.source_uses_refs().contains(site.id()))
        .find_map(|site| match site.location() {
            SourceLocation::Subresource {
                namespace,
                indices,
                field: actual,
            } if namespace == "cryEngineAnimation" && actual == field => Some(indices.as_slice()),
            _ => None,
        })
}

#[test]
fn folder_values_keep_the_selected_clips_and_reject_unknown_names() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = archive(&dir)?;
    let index = PathIndex::new(&archive);
    let folders = &["Data/Objects"];
    let all = AnimationChoice::All;
    let values = ArchiveAnimationValues::from_folders(&index, folders, &all, &[])?;
    let checked = AnimationSet::from_folders_with_archive_sources(&index, folders, &all, &[])?;
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "explicit status"
    );
    assert_eq!(
        &values.set,
        checked.set(),
        "same clips, labels and failures"
    );
    assert!(
        checked.archive_source(0).is_some(),
        "checked Entry preserved"
    );
    let choice = AnimationChoice::Named(vec!["missing".to_owned()]);
    assert!(
        matches!(
            ArchiveAnimationValues::from_folders(&index, folders, &choice, &[]),
            Err(ConversionError::UnknownAnimations { .. })
        ),
        "unresolved names remain errors"
    );
    Ok(())
}

#[test]
fn absent_clip_coordinates_stay_incomplete_and_detached_bindings_are_rejected() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = archive(&dir)?;
    let index = PathIndex::new(&archive);
    let plain = AnimationSet::from_folders_with_archive_sources(
        &index,
        &["Data/Objects"],
        &AnimationChoice::Named(vec!["close".to_owned()]),
        &[],
    )?;
    let uses = SourceUses::new();
    let fields = plain
        .clip_field_origins(0, &uses)?
        .ok_or("valid selected clip")?;
    let name = plain
        .clip_name_origin(0, &uses)?
        .ok_or("valid selected clip name")?;
    for origin in [fields.name, fields.additive, fields.duration_seconds, name] {
        assert!(
            !origin.source_set_complete(),
            "absent coordinates cannot prove the field"
        );
        assert!(
            origin.source_uses_refs().is_empty(),
            "no guessed original source positions"
        );
    }
    assert!(
        plain.clip_field_origins(1, &uses)?.is_none(),
        "out-of-range full projection"
    );
    assert!(
        plain.clip_name_origin(1, &uses)?.is_none(),
        "out-of-range name projection"
    );

    let empty = ArchiveAnimationRead::default();
    let detached = AnimationSet::default();
    let foreign = model_info::write_glb_animation_origins(
        Some(&empty),
        &detached,
        &[],
        &uses,
        &mut FieldOrigins::new(),
    );
    assert!(
        matches!(foreign, Err(error) if error.kind() == std::io::ErrorKind::InvalidData),
        "standalone export rejects an unrelated identically shaped selected set"
    );
    Ok(())
}
