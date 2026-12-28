// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{TestResult, bones, image, walking};
use crate::bone_extend::rotate;
use crate::{AimDefinition, AimError, AimFrame, AimMotion, AimPose, AimTarget, BoneTransform};
use p4kx_testkit::aim::tracking_parameters;

fn fixture() -> Result<AimPose, Box<dyn std::error::Error>> {
    let [mut root, mut tip] = bones();
    root.relative = BoneTransform::IDENTITY;
    tip.parent = Some(0);
    tip.relative = BoneTransform::IDENTITY;
    let definition =
        AimDefinition::read(tracking_parameters().as_bytes(), &[root, tip]).ok_or("parameters")?;
    Ok(definition
        .poses(&image())
        .ok_or("image")?
        .pop()
        .ok_or("pose")?)
}

#[test]
fn aim_bakes_a_valid_direction_even_when_the_centre_is_degenerate() -> TestResult {
    let mut pose = fixture()?;
    let middle = pose.poses.get_mut(4).ok_or("middle")?;
    *middle.rotations.last_mut().ok_or("tip")? = [0.0; 4];
    assert!(pose.sample(crate::AimDirection::default()).is_none());
    let other = crate::AimDirection::new(22.5, 0.0).ok_or("direction")?;
    assert!(pose.sample(other).is_some());
    assert!(
        pose.bake(Some(&walking()), AimMotion::Angles(other))
            .is_ok()
    );
    Ok(())
}

#[test]
fn aim_damping_is_independent_of_seek_and_preview_frequency() -> TestResult {
    let pose = fixture()?;
    let walk = walking();
    let mut target = AimTarget::new([0.0, 10.0, 0.0], Some([-3.0, 10.0, 0.0]));
    let raw = AimMotion::Tracking(target);
    target.smooth_ms = 200;
    let filtered = AimMotion::Tracking(target);
    let bake = pose.bake(Some(&walk), filtered)?;
    let positions = &bake
        .tracks
        .get(1)
        .and_then(|track| track.translations.as_ref())
        .ok_or("tip")?
        .values;
    let mut frame = AimFrame::new(&pose, Some(&walk))?;
    frame.update(&pose, Some(&walk), raw, 2.0)?;
    let [direct, _] = frame.sample().0.degrees();
    for at in [0_u16, 1, 2, 1, 0, 2] {
        frame.update(&pose, Some(&walk), filtered, (f32::from(at) - 0.5).max(0.0))?;
        frame.update(&pose, Some(&walk), filtered, f32::from(at))?;
        let (direction, preview) = frame.sample();
        let [yaw, _] = direction.degrees();
        if at == 0 {
            assert!(yaw.abs() < 1e-5);
        } else {
            assert!(yaw > 0.0 && yaw < direct);
        }
        let shown = preview
            .tracks
            .last()
            .and_then(|track| track.translations.as_ref())
            .and_then(|keys| keys.values.first());
        assert_eq!(shown, positions.get(usize::from(at)), "frame {at}");
    }
    assert_eq!(pose.bake(None, filtered), Err(AimError::Base));
    Ok(())
}

#[test]
fn aim_correction_reduces_the_sight_error_and_keeps_the_anchor() -> TestResult {
    let pose = fixture()?;
    assert!(pose.can_correct());
    let mut target = AimTarget::new([0.0, 4.0, 0.0], None);
    let direct = pose.bake(None, AimMotion::Tracking(target))?;
    target.procedural = true;
    let adjusted = pose.bake(None, AimMotion::Tracking(target))?;
    assert_eq!(direct.tracks.first(), adjusted.tracks.first());
    let sight = |clip: &crate::Animation| {
        let root = clip.tracks.first()?.sample(0.0, BoneTransform::IDENTITY);
        let tip = clip.tracks.last()?.sample(0.0, BoneTransform::IDENTITY);
        let view = root.then(&tip);
        let [x, y, _] = rotate(view.rotation, [0.0, 1.0, 0.0]);
        let [ox, oy, _] = view.translation;
        Some(((-ox).atan2(4.0 - oy) - x.atan2(y)).abs())
    };
    let before = sight(&direct).ok_or("initial sight")?;
    let after = sight(&adjusted).ok_or("corrected sight")?;
    assert!(after < before / 2.0, "{before} to {after}");
    Ok(())
}

#[test]
fn aim_correction_rejects_an_invalid_chain_without_affecting_tracking() -> TestResult {
    let xml = tracking_parameters().replace("SpineLength=\"1\"", "SpineLength=\"99\"");
    let [root, mut tip] = bones();
    tip.parent = Some(0);
    let definition = AimDefinition::read(xml.as_bytes(), &[root, tip]).ok_or("parameters")?;
    let pose = definition
        .poses(&image())
        .ok_or("image")?
        .pop()
        .ok_or("pose")?;
    assert!(pose.can_track() && !pose.can_correct());
    let mut target = AimTarget::new([0.0, 4.0, 0.0], None);
    target.procedural = true;
    assert_eq!(
        pose.bake(None, AimMotion::Tracking(target)),
        Err(AimError::Rig)
    );
    Ok(())
}
