// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui_kittest::kittest::Queryable;
use p4kx_extraction::model::AimDirection;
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
            TestEntry::zstd("Data/Objects/actor.chrparams", aim::PARAMETERS.as_bytes()),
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
