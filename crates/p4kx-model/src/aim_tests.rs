// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_testkit::aim::{PARAMETERS, PATH, image};

use crate::{AimDefinition, AimDirection, Bone, BoneTransform};

type TestResult = Result<(), Box<dyn Error>>;

fn bones() -> [Bone; 2] {
    let bone = |name: &str, id| Bone {
        name: name.to_owned(),
        controller_id: id,
        parent: None,
        node: None,
        relative: BoneTransform {
            translation: [2.0, 3.0, 4.0],
            ..BoneTransform::IDENTITY
        },
        world: BoneTransform::IDENTITY,
    };
    [bone("root", 1), bone("tip", 2)]
}

#[test]
fn signed_weights_and_bilinear_interpolation_are_relative_to_the_centre_pose() -> TestResult {
    let definition = AimDefinition::read(PARAMETERS.as_bytes(), &bones()).ok_or("parameters")?;
    let poses = definition.poses(&image()).ok_or("image")?;
    let [pose] = poses.as_slice() else {
        return Err("one pose expected".into());
    };
    assert_eq!(pose.path(), PATH);
    for (yaw, pitch, expected) in [
        (0.0, 0.0, 3.0),
        (22.5, 0.0, 4.0),
        (0.0, 22.5, 5.0),
        (11.25, 11.25, 4.5),
        (-180.0, -90.0, 3.0),
        (180.0, 90.0, 3.0),
    ] {
        let clip = pose
            .sample(AimDirection::new(yaw, pitch).ok_or("angles")?)
            .ok_or("sample")?;
        let [root, tip] = clip.tracks.as_slice() else {
            return Err("two tracks expected".into());
        };
        assert!(root.translations.is_none());
        let keys = tip.translations.as_ref().ok_or("tip position")?;
        assert_eq!(keys.frames, [0]);
        let [x, y, z] = *keys.values.first().ok_or("key")?;
        assert!((x - expected).abs() < 1e-5, "{yaw} {pitch}: {x}");
        assert!((y - 3.0).abs() < 1e-5 && (z - 4.0).abs() < 1e-5);
        let rotation = root
            .rotations
            .as_ref()
            .and_then(|keys| keys.values.first())
            .ok_or("rotation")?;
        assert!((rotation.iter().map(|q| q * q).sum::<f32>() - 1.0).abs() < 1e-5);
    }
    Ok(())
}

#[test]
fn invalid_indices_and_mismatched_lists_do_not_supply_a_pose() -> TestResult {
    let definition = AimDefinition::read(PARAMETERS.as_bytes(), &bones()).ok_or("parameters")?;
    let mut invalid = image();
    let start = invalid
        .windows(PATH.len())
        .position(|field| field == PATH.as_bytes())
        .ok_or("path")?;
    *invalid.get_mut(start + 320).ok_or("grid")? = u8::MAX;
    assert!(definition.poses(&invalid).ok_or("framing")?.is_empty());
    assert!(
        definition
            .poses(invalid.get(..start).ok_or("header")?)
            .is_none()
    );
    let other = PARAMETERS.replace("Animations/Actor", "Animations/Other");
    let other = AimDefinition::read(other.as_bytes(), &bones()).ok_or("other")?;
    assert!(other.poses(&image()).ok_or("other image")?.is_empty());
    assert!(AimDefinition::read(PARAMETERS.as_bytes(), &[]).is_none());
    assert!(AimDirection::new(0.0, f32::NAN).is_none());
    assert!(AimDirection::new(180.1, 0.0).is_none());
    Ok(())
}

#[test]
fn masks_and_look_exclusions_keep_the_original_slot_numbers() -> TestResult {
    let definition = AimDefinition::read(PARAMETERS.as_bytes(), &bones()).ok_or("parameters")?;
    for (mask, token, controller) in [(2, "aimposes", 2), (3, "lookposes", 1)] {
        let mut bytes = image();
        let start = bytes
            .windows(PATH.len())
            .position(|field| field == PATH.as_bytes())
            .ok_or("path")?;
        *bytes.get_mut(start + 272).ok_or("mask")? = mask;
        bytes
            .get_mut(start + 264..start + 268)
            .ok_or("token")?
            .copy_from_slice(&crc32fast::hash(token.as_bytes()).to_le_bytes());
        let poses = definition.poses(&bytes).ok_or("image")?;
        let clip = poses
            .first()
            .ok_or("pose")?
            .sample(AimDirection::default())
            .ok_or("sample")?;
        let [track] = clip.tracks.as_slice() else {
            return Err("one track expected".into());
        };
        assert_eq!(track.controller_id, controller);
    }
    Ok(())
}

#[test]
fn additive_rotation_preserves_signed_weights_and_multiplies_on_the_right() -> TestResult {
    let mut skeleton = bones();
    let [root, _] = &mut skeleton;
    let half = std::f32::consts::FRAC_1_SQRT_2;
    root.relative.rotation = [half, 0.0, 0.0, half];
    let definition = AimDefinition::read(PARAMETERS.as_bytes(), &skeleton).ok_or("parameters")?;
    let mut poses = definition.poses(&image()).ok_or("image")?;
    let pose = poses.first_mut().ok_or("pose")?;
    // Opposite signs on the X axis distinguish the signed blend from a shortest-arc blend.
    for (index, sign) in [(0, -1.0), (8, 1.0)] {
        let q = pose
            .poses
            .get_mut(index)
            .and_then(|sample| sample.rotations.first_mut())
            .ok_or("outer rotation")?;
        *q = [sign, 0.0, 0.0, 0.0];
    }
    let clip = pose.sample(AimDirection::default()).ok_or("sample")?;
    let rotation = clip
        .tracks
        .first()
        .and_then(|track| track.rotations.as_ref())
        .and_then(|keys| keys.values.first())
        .ok_or("rotation")?;
    // Removing the middle Z rotation from the blend yields (1/8, −√3/8, 0, 1) before scaling.
    let scale = half / 0.25_f32.hypot(1.0);
    let side = -scale * 3.0_f32.sqrt() / 8.0;
    for (&actual, expected) in rotation
        .iter()
        .zip([1.125 * scale, side, side, 0.875 * scale])
    {
        assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
    }
    Ok(())
}

#[test]
fn registered_directions_follow_animation_list_scope_and_wildcards() -> TestResult {
    let (prefix, contents) = PARAMETERS.split_once("<AnimationList>").ok_or("list")?;
    let (_, suffix) = contents.split_once("</AnimationList>").ok_or("end")?;
    let scope = r##"<Animation Name="#Filepath" Path="Data/Animations/Actor/poses"/>"##;
    let relative = r#"<Animation name="ready" path="test_aimposes.aim"/>"#;
    let reset = r##"<Animation name="#filepath"/>"##;
    for (entries, expected) in [
        (format!(r#"<Animation name="ready" path="{PATH}"/>"#), true),
        (format!("{scope}{relative}"), true),
        (format!("{scope}{reset}{relative}"), false),
        (
            format!(r#"{scope}<Animation name="*" path="*.aim"/>"#),
            true,
        ),
        (
            format!(r#"{scope}<Animation name="*" path="*/test_*.aim"/>"#),
            true,
        ),
        (
            format!(r#"{scope}<Animation name="*" path="other*.aim"/>"#),
            false,
        ),
    ] {
        let xml = format!("{prefix}<AnimationList>{entries}</AnimationList>{suffix}");
        let matches = AimDefinition::read(xml.as_bytes(), &bones())
            .and_then(|definition| definition.poses(&image()))
            .is_some_and(|poses| poses.len() == 1);
        assert_eq!(matches, expected, "{entries}");
    }
    Ok(())
}

#[test]
fn a_controller_shared_with_an_unlisted_bone_is_ambiguous() {
    let [root, tip] = bones();
    let mut helper = tip.clone();
    helper.name = "helper".to_owned();
    assert!(AimDefinition::read(PARAMETERS.as_bytes(), &[root, helper, tip]).is_none());
}
