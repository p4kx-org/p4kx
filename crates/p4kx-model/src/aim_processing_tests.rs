// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{TestResult, bones, image, walking};
use crate::bone_extend::rotate;
use crate::{AimDefinition, AimError, AimFrame, AimMotion, AimPose, AimTarget, BoneTransform};
use p4kx_testkit::aim::tracking_parameters;

#[test]
fn aim_binds_both_hands_after_unrelated_and_duplicate_limb_entries() -> TestResult {
    use std::fmt::Write as _;

    let mut skeleton = bones().to_vec();
    skeleton.last_mut().ok_or("tip")?.parent = Some(0);
    let mut joints = String::new();
    for side in ["left", "right"] {
        for name in ["shoulder", "arm", "elbow", "hand", "goal", "weight"] {
            let [mut bone, _] = bones();
            bone.name = format!("{side}_{name}");
            bone.controller_id = u32::try_from(skeleton.len())? + 1;
            bone.parent = Some(match name {
                "shoulder" | "goal" | "weight" => 1,
                _ => skeleton.len() - 1,
            });
            write!(
                joints,
                r#"<Joint JointName="{}" Rotation="Override" Position="Override"/>"#,
                bone.name
            )?;
            skeleton.push(bone);
        }
    }
    let limbs = r#"<LimbIK_Definition>
        <IK Solver="IK1P" Root="other" EndEffector="none" IKTarget="none"/>
        <IK Solver="IK1P" Root="left_shoulder" EndEffector="left_hand" IKTarget="left_goal"/>
        <IK Solver="IK1P" Root="left_shoulder" EndEffector="left_hand" IKTarget="left_goal"/>
        <IK Solver="IK1P" Root="right_shoulder" EndEffector="right_hand" IKTarget="right_goal"/>
        <IK Solver="3BAS" Root="left_shoulder" EndEffector="left_hand" Handle="other"/>
        <IK Solver="3BAS" Root="left_shoulder" EndEffector="left_hand" Handle="L"/>
        <IK Solver="3BAS" Root="right_shoulder" EndEffector="right_hand" Handle="R"/>
    </LimbIK_Definition>
    <Animation_Driven_IK_Targets>
        <ADIKTarget Handle="L" Target="left_goal" Weight="left_weight"/>
        <ADIKTarget Handle="R" Target="right_goal" Weight="right_weight"/>
    </Animation_Driven_IK_Targets>"#;
    let xml = tracking_parameters()
        .replace("</JointList>", &format!("{joints}</JointList>"))
        .replace("</IK_Definition>", &format!("{limbs}</IK_Definition>"));
    let definition = AimDefinition::read(xml.as_bytes(), &skeleton).ok_or("parameters")?;
    let rig = definition.rig.ok_or("rig")?;
    let [left, right] = rig.arms.as_slice() else {
        return Err("both hands expected".into());
    };
    assert_eq!(left.weight.controller, 8);
    assert_eq!(right.weight.controller, 14);
    Ok(())
}

#[test]
fn aim_subframe_damping_tracks_a_fast_turn_within_one_frame() -> TestResult {
    let pose = fixture()?;
    let mut walk = walking();
    walk.end_frame = 30;
    let mut target = AimTarget::new([0.0, 0.01, 0.0], Some([-10.0, 0.01, 0.0]));
    target.smooth_ms = 1;
    let mut frame = AimFrame::new(&pose, Some(&walk))?;
    frame.update(&pose, Some(&walk), AimMotion::Tracking(target), 1.0)?;
    let [yaw, _] = frame.sample().0.degrees();
    assert!(yaw > 88.0, "{yaw}");
    Ok(())
}

#[test]
fn aim_damping_transitions_between_distinct_rear_poses() -> TestResult {
    let pose = fixture()?;
    let walk = walking();
    let mut target = AimTarget::new([-0.01, -10.0, 0.0], Some([1.0, -10.0, 0.0]));
    target.smooth_ms = 200;
    let mut frame = AimFrame::new(&pose, Some(&walk))?;
    let mut previous = 180.0;
    for at in [0.0, 1.0, 2.0] {
        frame.update(&pose, Some(&walk), AimMotion::Tracking(target), at)?;
        let [yaw, _] = frame.sample().0.degrees();
        assert!(
            yaw < previous && previous - yaw < 60.0,
            "{previous} to {yaw}"
        );
        previous = yaw;
    }
    assert!(previous < 150.0);
    Ok(())
}

#[test]
fn aim_ik_bounds_the_spring_input_when_crossing_the_rear_seam() -> TestResult {
    let pose = fixture()?;
    let walk = walking();
    let mut target = AimTarget::new([-0.01, -10.0, 0.0], Some([1.0, -10.0, 0.0]));
    let mut frame = AimFrame::new(&pose, Some(&walk))?;
    target.smooth_ms = 200;
    let mut travel = |procedural| -> Result<f32, AimError> {
        target.procedural = procedural;
        let motion = AimMotion::Tracking(target);
        frame.update(&pose, Some(&walk), motion, 0.0)?;
        let [start, _] = frame.sample().0.degrees();
        frame.update(&pose, Some(&walk), motion, 1.0)?;
        let [end, _] = frame.sample().0.degrees();
        Ok(start - end)
    };
    let raw = travel(false)?;
    let bounded = travel(true)?;
    assert!(bounded > 0.0 && bounded < 0.55 * raw, "{bounded} vs {raw}");
    Ok(())
}

#[test]
fn aim_rear_crossing_is_continuous_between_source_frames() -> TestResult {
    let pose = fixture()?;
    let walk = walking();
    let mut target = AimTarget::new(
        [-0.75, -10.0, 0.0],
        Some([std::f32::consts::SQRT_2 + 0.25, -10.0, 0.0]),
    );
    let mut frame = AimFrame::new(&pose, Some(&walk))?;
    for time in [1, 200] {
        target.smooth_ms = time;
        let mut sample = |at| -> Result<f32, AimError> {
            frame.update(&pose, Some(&walk), AimMotion::Tracking(target), at)?;
            let [yaw, _] = frame.sample().0.degrees();
            Ok(yaw)
        };
        let before = sample(0.7499)?;
        let after = sample(0.7501)?;
        assert!(
            (before - after).abs() < 0.05,
            "{time} ms: {before} to {after}"
        );
        let middle = sample(0.5)?;
        assert!((middle - f32::midpoint(sample(0.0)?, sample(1.0)?)).abs() < 1e-4);
    }
    Ok(())
}

fn neutral_root() -> Result<AimPose, Box<dyn std::error::Error>> {
    let mut pose = fixture()?;
    // Isolate the target spring from the fixture's additive turn at the root.
    for sample in &mut pose.poses {
        *sample.rotations.first_mut().ok_or("root")? = BoneTransform::IDENTITY.rotation;
    }
    Ok(pose)
}

#[test]
fn aim_damping_preserves_a_target_at_the_sight() -> TestResult {
    let pose = neutral_root()?;
    let eps = f32::EPSILON;
    for [x, y, z] in [[0.0, -2.0, 0.0], [4.0 * eps, -6.0 * eps, 2.0]] {
        let mut walk = walking();
        let [root, tip, _] = walk.tracks.as_mut_slice() else {
            return Err("tracks".into());
        };
        root.translations
            .as_mut()
            .ok_or("root")?
            .values
            .fill([0.0; 3]);
        tip.translations
            .as_mut()
            .ok_or("tip")?
            .values
            .fill([x - 1.0, y, z]);
        let mut target = AimTarget::new([x, y, z], None);
        target.procedural = true;
        let direct = pose.bake(Some(&walk), AimMotion::Tracking(target))?;
        target.smooth_ms = 200;
        assert_eq!(pose.bake(Some(&walk), AimMotion::Tracking(target))?, direct);
    }
    Ok(())
}

#[test]
fn aim_ik_retains_the_filtered_ray_during_motion_and_seeking() -> TestResult {
    let pose = neutral_root()?;
    let walk = walking();
    let mut target = AimTarget::new([0.0, 100.0, 0.0], Some([5.0, 100.0, 5.0]));
    target.procedural = true;
    target.smooth_ms = 200;
    let motion = AimMotion::Tracking(target);
    let bake = pose.bake(Some(&walk), motion)?;
    let mut frame = AimFrame::new(&pose, Some(&walk))?;
    for at in [2_u16, 0, 1, 2] {
        let time = f32::from(at);
        frame.update(&pose, Some(&walk), motion, time)?;
        let (aim, overlay) = frame.sample();
        let [yaw, pitch] = aim.degrees();
        let root = bake
            .tracks
            .first()
            .ok_or("root")?
            .sample(time, BoneTransform::IDENTITY);
        let tip = bake
            .tracks
            .get(1)
            .ok_or("tip")?
            .sample(time, BoneTransform::IDENTITY);
        let preview = overlay
            .tracks
            .last()
            .ok_or("preview")?
            .sample(0.0, BoneTransform::IDENTITY);
        assert!(crate::track_sample::dot4(tip.rotation, preview.rotation).abs() > 0.99999);
        let camera = root.then(&tip);
        let [right, forward, up] = rotate(camera.rotation, [0.0, 1.0, 0.0]);
        let [ox, oy, oz] = camera.translation;
        let [tx, ty, tz] = motion.target(time / 2.0).ok_or("target")?;
        let [start, _, _] = root.translation;
        let range = (tx - start).hypot(ty).hypot(tz);
        let (left, front) = yaw.to_radians().sin_cos();
        let (down, flat) = pitch.to_radians().sin_cos();
        let dx = (-range * left).mul_add(flat, start - ox);
        let dy = (range * front).mul_add(flat, -oy);
        let dz = (-range).mul_add(down, -oz);
        let alignment = (right.mul_add(dx, forward.mul_add(dy, up * dz))) / dx.hypot(dy).hypot(dz);
        assert!(alignment > 0.99999, "frame {at} alignment {alignment}");
        if at == 2 {
            assert!(yaw.abs() < 1.0 && pitch.abs() < 1.0, "IK keeps the lag");
        }
    }
    Ok(())
}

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
