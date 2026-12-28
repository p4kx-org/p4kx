// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::animation_support::{self, IDENTITY, SKIN, SKIN_GEOMETRY, glb_of};
use p4kx_testkit::{ArchiveBuilder, TestAnimation, TestEntry, TestModel, TestTrack, check_glb};
use serde_json::Value;
use std::fs;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn aim_bakes_one_direction_beside_a_timed_clip() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = dir.path().join("Data.p4k");
    let out = dir.path().join("skin.glb");
    let skin = TestModel::two_bone_skin();
    let wave = TestAnimation::new("wave.caf", 30).track(
        TestTrack::new(animation_support::tip()).rotations(&[(0, IDENTITY), (30, IDENTITY)]),
    );
    ArchiveBuilder::new()
        .entry(TestEntry::zstd(SKIN, skin.cgf()))
        .entry(TestEntry::zstd(SKIN_GEOMETRY, skin.cgfm()))
        .entry(TestEntry::zstd(animation_support::WAVE, wave.caf()))
        .entry(TestEntry::zstd(
            "Data/Objects/Test/skin.chrparams",
            p4kx_testkit::aim::tracking_parameters().as_bytes(),
        ))
        .entry(TestEntry::zstd(
            "Data/Animations/DirectionalBlends.img",
            p4kx_testkit::aim::image(),
        ))
        .write_to(&archive)?;
    let output = glb_of(
        &archive,
        &out,
        &[
            "--json",
            "--anim",
            "wave",
            "--aim",
            "TEST_aimposes",
            "--aim-yaw",
            "22.5",
            "--aim-pitch",
            "-5",
        ],
    )?;
    assert!(output.status.success(), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout)?;
    let clips = report
        .get("animations")
        .and_then(Value::as_array)
        .ok_or("report")?;
    assert_eq!(clips.len(), 2);
    let checked = check_glb(&fs::read(&out)?)?;
    let clip = checked.document.animations().nth(1).ok_or("AIM")?;
    assert_eq!(clip.name(), Some("test_aimposes [yaw 22.5, pitch -5]"));
    assert_eq!(clip.channels().count(), 3);
    check_overlay(&archive, dir.path())?;
    check_invalid(&archive, dir.path())
}

fn check_invalid(archive: &std::path::Path, dir: &std::path::Path) -> TestResult {
    let rejected = dir.join("rejected.glb");
    for extra in [
        &["--aim", "unknown"][..],
        &["--aim", "test_aimposes", "--aim-yaw", "181"],
        &["--aim-pitch", "-45"],
        &["--aim", "test_aimposes", "--aim-ik"],
        &[
            "--aim",
            "test_aimposes",
            "--aim-target",
            "0,1,1",
            "--aim-smooth-ms",
            "200",
        ],
        &["--aim", "test_aimposes", "--aim-overlay"],
        &[
            "--aim",
            "test_aimposes",
            "--aim-target",
            "0,1,0",
            "--aim-yaw",
            "30",
        ],
        &["--aim", "test_aimposes", "--aim-target", "0,NaN,1"],
    ] {
        let output = glb_of(archive, &rejected, extra)?;
        assert_eq!(output.status.code(), Some(2), "{extra:?}");
        assert!(
            !rejected.exists(),
            "invalid selection wrote a file for {extra:?}"
        );
    }
    Ok(())
}

fn check_overlay(archive: &std::path::Path, dir: &std::path::Path) -> TestResult {
    let layered = dir.join("layer.glb");
    let output = glb_of(
        archive,
        &layered,
        &[
            "--json",
            "--anim",
            "wave",
            "--aim",
            "test_aimposes",
            "--aim-overlay",
            "--aim-target",
            "0,1,0",
            "--aim-ik",
            "--aim-smooth-ms",
            "200",
            "--aim-target-end",
            "-0.41421356,1,0",
        ],
    )?;
    assert!(output.status.success(), "{output:?}");
    let glb = check_glb(&fs::read(layered)?)?;
    let mixed = glb.document.animations().nth(1).ok_or("overlay")?;
    assert_eq!(mixed.name(), Some("wave + test_aimposes"), "combined name");
    for channel in mixed.channels() {
        assert_eq!(
            channel.sampler().input().count(),
            31,
            "both endpoints at 30 fps"
        );
    }
    Ok(())
}
