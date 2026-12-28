// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{Arm, BoneTransform, Current, Layer, Link, Rig, Track};
use crate::aim;

fn link(slot: usize, translation: [f32; 3]) -> Link {
    Link {
        controller: 0,
        bind: BoneTransform {
            translation,
            ..BoneTransform::IDENTITY
        },
        slot: Some(slot),
    }
}

#[test]
fn aim_spine_avoids_overshooting_a_near_target() -> Result<(), &'static str> {
    let rig = Rig {
        sight: vec![
            link(0, [0.0; 3]),
            link(1, [0.0; 3]),
            link(2, [0.0, 1.0, 0.0]),
        ]
        .into(),
        spine: 1..2,
        arms: Vec::new(),
    };
    let mut tracks = [Track {
        controller_id: 0,
        rotations: Some(aim::single(BoneTransform::IDENTITY.rotation)),
        translations: None,
    }];
    let mut layer = Layer {
        mask: 2,
        current: &Current::default(),
        tracks: &mut tracks,
    };
    let before = layer.world(&rig.sight).ok_or("sight")?;
    layer.spine(&rig, [0.001, 1.01, 0.0]).ok_or("solve")?;
    assert_eq!(layer.world(&rig.sight), Some(before));
    layer
        .spine(&rig, [0.025, 1.25, 0.0])
        .ok_or("shorter step")?;
    let after = layer.world(&rig.sight).ok_or("new sight")?;
    let [x, y, _] = crate::bone_extend::rotate(after.rotation, super::FORWARD);
    let [tx, ty, _] = after.translation;
    let residual = (0.025 - tx).atan2(1.25 - ty) - x.atan2(y);
    assert!(residual.abs() < 0.01, "nearby residual {residual}");
    Ok(())
}

#[test]
fn aim_hand_ik_reaches_the_target_without_stretch_and_respects_zero_weight()
-> Result<(), &'static str> {
    let mut arm = Arm {
        hand: vec![
            link(0, [0.0; 3]),
            link(1, [1.0, 0.0, 0.0]),
            link(2, [1.0, 0.0, 0.0]),
            link(3, [1.0, 0.0, 0.0]),
        ],
        target: vec![link(4, [2.0, 1.0, 0.0])],
        weight: link(5, [0.0; 3]),
    };
    let mut tracks = vec![
        Track {
            controller_id: 0,
            rotations: Some(aim::single(BoneTransform::IDENTITY.rotation)),
            translations: None,
        };
        6
    ];
    let mut layer = Layer {
        mask: 63,
        current: &Current::default(),
        tracks: &mut tracks,
    };
    let before = layer.world(&arm.hand).ok_or("bind")?;
    layer.arm(&arm).ok_or("zero weight")?;
    assert_eq!(layer.world(&arm.hand), Some(before));
    arm.weight.bind.translation = [1.0, 0.0, 0.0];
    arm.target.first_mut().ok_or("target")?.bind.translation = [2.5, 0.0, 0.0];
    layer.arm(&arm).ok_or("retract")?;
    let [x, y, z] = layer.world(&arm.hand).ok_or("wrist")?.translation;
    assert!((x - 2.5).abs() < 1e-5 && y.abs() < 1e-5 && z.abs() < 1e-5);
    for track in &mut *layer.tracks {
        track.rotations = Some(aim::single(BoneTransform::IDENTITY.rotation));
    }
    arm.target.first_mut().ok_or("target")?.bind.translation = [2.0, 1.0, 0.0];
    layer.arm(&arm).ok_or("solve")?;
    let hand = layer.world(&arm.hand).ok_or("hand")?;
    let [x, y, z] = hand.translation;
    assert!((x - 2.0).abs() < 1e-5 && (y - 1.0).abs() < 1e-5 && z.abs() < 1e-5);
    let [_, _, _, w] = hand.rotation;
    assert!((w.abs() - 1.0).abs() < 1e-5);
    assert!(
        layer
            .tracks
            .iter()
            .all(|track| track.translations.is_none())
    );
    Ok(())
}

#[test]
fn aim_distributes_one_bounded_turn_without_restarting_the_limit() -> Result<(), &'static str> {
    use crate::bone_extend;

    for (count, angle, expected) in [
        (1_usize, 80_f32, 15_f32),
        (4, 45.0, 45.0),
        (4, 90.0, 60.0),
        (6, 90.0, 60.0),
        (4, 175.0, 5.0),
        (4, 180.0, 0.0),
    ] {
        let rig = Rig {
            sight: (0..=count).map(|i| link(i, [0.0; 3])).collect(),
            spine: 1..count + 1,
            arms: Vec::new(),
        };
        let mut tracks = vec![
            Track {
                controller_id: 0,
                rotations: Some(aim::single(BoneTransform::IDENTITY.rotation)),
                translations: None,
            };
            count + 1
        ];
        let mut layer = Layer {
            mask: (1 << (count + 1)) - 1,
            current: &Current::default(),
            tracks: &mut tracks,
        };
        let (right, forward) = angle.to_radians().sin_cos();
        layer.spine(&rig, [right, forward, 0.0]).ok_or("solve")?;
        let heading = |pose: BoneTransform| {
            let [x, y, _] = bone_extend::rotate(pose.rotation, super::FORWARD);
            x.atan2(y).to_degrees()
        };
        let total = heading(layer.world(&rig.sight).ok_or("sight")?);
        assert!(
            (total - expected).abs() < 0.01,
            "{count} bones, {angle} degrees, got {total}"
        );
        let per_bone = expected / f32::from(u8::try_from(count).map_err(|_| "count")?);
        for (i, bone) in rig.sight.iter().enumerate() {
            let turn = heading(layer.local(bone));
            let expected = if i == 0 { 0.0 } else { per_bone };
            assert!((turn - expected).abs() < 0.01, "bone {i} got {turn}");
        }
    }
    Ok(())
}
