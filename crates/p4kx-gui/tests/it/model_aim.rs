// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui_kittest::kittest::Queryable;
use p4kx_extraction::model::{AimDirection, AimMotion};
use p4kx_gui::{Control, Language};
use p4kx_testkit::{TestChunkFile, TestEntry, TestSkeleton, aim, check_glb};

use crate::glb_exporting::{finished, start};
use crate::headless::ready;
use crate::viewing::{Site, TestResult, opened_at, select};

pub(crate) fn site() -> Site {
    let chr = TestChunkFile::ivo()
        .chunk(0xC201_1111, 1, TestSkeleton::two_bones().compiled_bones_2())
        .bytes();
    Site {
        entries: vec![
            TestEntry::zstd("Data/Objects/actor.chr", chr),
            TestEntry::zstd(
                "Data/Objects/actor.chrparams",
                aim::tracking_parameters().as_bytes(),
            ),
            TestEntry::zstd("Data/Animations/DirectionalBlends.img", aim::image()),
        ],
        installation: false,
        key: false,
    }
}

#[test]
fn aim_preview_exports_the_selected_direction_without_timed_clips() -> TestResult {
    let (folder, mut harness) =
        opened_at(Language::BritishEnglish, ready(), site(), |builder| builder)?;
    select(&mut harness, "actor.chr")?;
    harness.get_by_label("test_aimposes.aim").click();
    harness.run_steps(3);
    for label in ["Yaw (+left)", "Pitch (+down)"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    assert!(harness.query_by_label("Play").is_none());
    let playback = harness
        .state_mut()
        .viewer_playback_mut()
        .ok_or("no playback")?;
    assert!(playback.shows_skeleton());
    assert!(!playback.can_play());
    let direction = AimDirection::new(11.25, 11.25).ok_or("direction")?;
    playback.apply(Control::Aim(direction));
    let (shown, clip) = playback.sampled_aim().ok_or("missing selected pose")?;
    assert_eq!(shown, direction);
    let name = clip.name.clone();
    let [x, y, z, w] = *clip
        .tracks
        .first()
        .and_then(|track| track.rotations.as_ref())
        .and_then(|keys| keys.values.first())
        .ok_or("preview rotation")?;
    let file = folder.path().join("pose.glb");
    assert!(start(&mut harness, &file)?);
    finished(&mut harness)?;
    let glb = check_glb(&std::fs::read(file)?)?;
    assert_eq!(glb.document.animations().count(), 1);
    let pose = glb.document.animations().next().ok_or("no written pose")?;
    assert_eq!(pose.name(), Some(name.as_str()));
    assert_eq!(pose.channels().count(), 3);
    let root = pose
        .channels()
        .find(|channel| channel.target().node().name() == Some("root"))
        .ok_or("root rotation")?;
    let rotation = glb.floats(&root.sampler().output());
    assert_eq!(rotation.len(), 4);
    for (actual, expected) in rotation.into_iter().zip([x, z, -y, w]) {
        assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
    }
    for channel in pose.channels() {
        assert_eq!(channel.sampler().input().count(), 1);
    }
    Ok(())
}

pub(crate) fn walk(path: &str) -> TestEntry {
    let id = TestSkeleton::controller_id(0);
    let clip = p4kx_testkit::TestAnimation::new("walk.caf", 30).track(
        p4kx_testkit::TestTrack::new(id).positions(&[(0, [0.0; 3]), (30, [0.25, 0.0, 0.0])]),
    );
    TestEntry::zstd(path, clip.caf())
}

pub(crate) fn moving() -> Site {
    let mut scene = site();
    scene.entries.push(walk("Data/Objects/walk.caf"));
    scene
}

#[test]
fn aim_overlay_preserves_time_and_exports_the_complete_motion() -> TestResult {
    let (folder, mut harness) =
        opened_at(Language::BritishEnglish, ready(), moving(), |builder| {
            builder
        })?;
    select(&mut harness, "actor.chr")?;
    harness.get_by_label("walk").click();
    harness.run_steps(3);
    harness.get_by_label("Pause").click();
    harness.run_steps(3);
    let playback = harness.state_mut().viewer_playback_mut().ok_or("clip")?;
    playback.apply(Control::Seek(0.5));
    for label in ["test_aimposes.aim", "Track target", "Move"] {
        harness.get_by_label(label).click();
        harness.run_steps(3);
    }
    for label in ["Play", "X", "Y", "Z", "Edit end"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    let playback = harness.state_mut().viewer_playback_mut().ok_or("overlay")?;
    assert!(!playback.is_playing());
    assert!((playback.fraction() - 0.5).abs() < 1e-5);
    let end = [1.25 - std::f32::consts::SQRT_2, 1.0, 0.0];
    playback.apply(Control::Target([0.0, 1.0, 0.0], Some(end)));
    let [midpoint, ..] = *playback
        .sampled_aim()
        .ok_or("preview")?
        .1
        .tracks
        .last()
        .and_then(|track| track.translations.as_ref())
        .and_then(|keys| keys.values.first())
        .ok_or("tip position")?;
    let file = folder.path().join("aim-motion.glb");
    assert!(start(&mut harness, &file)?);
    let playback = harness.state_mut().viewer_playback_mut().ok_or("running")?;
    playback.apply(Control::ClearAim);
    assert!(playback.sampled_aim().is_none());
    assert!((playback.fraction() - 0.5).abs() < 1e-5);
    finished(&mut harness)?;
    check_motion(&file, midpoint)
}

fn check_motion(file: &std::path::Path, midpoint: f32) -> TestResult {
    let glb = check_glb(&std::fs::read(file)?)?;
    let mixed = glb
        .document
        .animations()
        .find(|clip| clip.name() == Some("walk + test_aimposes"))
        .ok_or("combined")?;
    let tip = mixed
        .channels()
        .find(|channel| {
            channel.target().node().name() == Some("tip")
                && glb.floats(&channel.sampler().output()).len() == 31 * 3
        })
        .ok_or("tip")?;
    let times = glb.floats(&tip.sampler().input());
    assert!(
        (times.last().ok_or("time")? - 1.0).abs() < 1e-5,
        "the exported clip spans one second"
    );
    let values = glb.floats(&tip.sampler().output());
    // The signed grid adds one metre at zero yaw and two at 22.5 degrees.
    for (offset, expected) in [(0, 1.0), (15 * 3, midpoint), (30 * 3, 2.0)] {
        let actual = *values.get(offset).ok_or("sample")?;
        assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
    }
    Ok(())
}

#[test]
fn aim_processed_target_is_captured_at_export_and_matches_the_paused_frame() -> TestResult {
    let (folder, mut harness) =
        opened_at(Language::BritishEnglish, ready(), moving(), |builder| {
            builder
        })?;
    select(&mut harness, "actor.chr")?;
    for label in [
        "walk",
        "Pause",
        "test_aimposes.aim",
        "Track target",
        "Smooth (200 ms)",
        "AIM IK",
        "Move",
    ] {
        harness.get_by_label(label).click();
        harness.run_steps(3);
    }
    let player = harness.state_mut().viewer_playback_mut().ok_or("clip")?;
    let path = player
        .aim_motion()
        .and_then(AimMotion::tracking)
        .ok_or("path")?;
    assert!(path.procedural && path.smooth_ms == 200 && path.end.is_some());
    player.apply(Control::Seek(0.5));
    player.tick(0.0);
    let [x, y, z, w] = *player
        .sampled_aim()
        .ok_or("preview")?
        .1
        .tracks
        .last()
        .and_then(|track| track.rotations.as_ref())
        .and_then(|keys| keys.values.first())
        .ok_or("tip")?;
    assert!(x.abs() + y.abs() + z.abs() > 0.001);
    let file = folder.path().join("processed.glb");
    assert!(start(&mut harness, &file)?);
    harness
        .state_mut()
        .viewer_playback_mut()
        .ok_or("clip")?
        .apply(Control::ClearAim);
    finished(&mut harness)?;
    check_processed_export(&file, [x, y, z, w])
}

fn check_processed_export(file: &std::path::Path, [x, y, z, w]: [f32; 4]) -> TestResult {
    let glb = check_glb(&std::fs::read(file)?)?;
    let mixed = glb
        .document
        .animations()
        .find(|clip| clip.name() == Some("walk + test_aimposes"))
        .ok_or("combined")?;
    let rotation = mixed
        .channels()
        .find(|channel| {
            channel.target().node().name() == Some("tip")
                && glb.floats(&channel.sampler().output()).len() == 31 * 4
        })
        .ok_or("rotation")?;
    let values = glb.floats(&rotation.sampler().output());
    for (got, expected) in values
        .get(60..64)
        .ok_or("midpoint")?
        .iter()
        .zip([x, z, -y, w])
    {
        assert!((got - expected).abs() < 1e-5, "{got} vs {expected}");
    }
    Ok(())
}
