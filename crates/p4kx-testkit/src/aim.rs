// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! A two-joint directional blend with a signed, nonuniform polar grid.

use crate::TestChunkFile;

/// Registered AIM path relative to Data.
pub const PATH: &str = "animations/actor/poses/test_aimposes.aim";

/// Joint list for the root and tip of a two-bone skeleton.
pub const PARAMETERS: &str = r##"<Params>
<AnimationList>
<Animation name="#filepath" path="Animations/Actor"/>
<Animation name="*" path="*/*.aim"/>
</AnimationList>
<IK_Definition><DirectionalIK_Definition>
<Tokens AimposeToken="AimPoses" LookposeToken="LookPoses"/>
<Joints StartJoint="root" ParameterJoint="root"/>
<JointList>
<Joint JointName="root" Rotation="Additive" Position="Excluded"/>
<Joint JointName="tip" Rotation="Override" Position="Additive" SkipInLookpose="1"/>
</JointList>
</DirectionalIK_Definition></IK_Definition>
</Params>"##;

/// Returns a two-joint tracking rig with one adjustable rotation above the root.
#[must_use]
pub fn tracking_parameters() -> String {
    PARAMETERS.replace(
        r#"ParameterJoint="root"/>"#,
        r#"ParameterJoint="tip"/><AimAdjust ParaJointNeckLength="0" SpineLength="1"/>"#,
    )
}

/// Returns a directional definition and image for the synthetic male body.
#[must_use]
pub fn male_entries() -> [crate::TestEntry; 2] {
    let params = PARAMETERS.replace("root", "pelvis").replace("tip", "spine");
    [
        crate::TestEntry::zstd(
            "Data/Objects/Characters/Human/male_v7/export/bhm_skeleton_v7.chrparams",
            params.into_bytes(),
        ),
        crate::TestEntry::zstd("Data/Animations/DirectionalBlends.img", image()),
    ]
}

/// Returns a directional image whose first four nonnegative grid points address poses 4 to 7.
#[must_use]
pub fn image() -> Vec<u8> {
    let mut body = PATH.as_bytes().to_vec();
    body.resize(256, 0);
    body.extend(crc32fast::hash(PATH.as_bytes()).to_le_bytes());
    body.extend(8.0_f32.to_le_bytes());
    body.extend(crc32fast::hash(b"aimposes").to_le_bytes());
    body.extend(0_u32.to_le_bytes());
    body.extend(3_u128.to_le_bytes());
    let identity = [0.0_f32, 0.0, 0.0, 1.0];
    for _ in 0..2 {
        body.extend(identity.into_iter().flat_map(f32::to_le_bytes));
    }
    for y in 0..9 {
        for x in 0..17 {
            let pose = match (x, y) {
                (9, 4) => 5,
                (8, 5) => 6,
                (9, 5) => 7,
                _ => 4,
            };
            body.extend([pose, pose, 0, 8]);
            body.extend(
                [4096_i16, 4096, -1024, 1024]
                    .into_iter()
                    .flat_map(i16::to_le_bytes),
            );
        }
    }
    body.extend([9_u32, 0, 0].into_iter().flat_map(u32::to_le_bytes));
    for n in 0_u8..9 {
        let half = (f32::from(n) * 15.0).to_radians();
        let rotation = [0.0, 0.0, half.sin(), half.cos()];
        body.extend(2_u32.to_le_bytes());
        body.extend(
            rotation
                .into_iter()
                .chain(identity)
                .flat_map(f32::to_le_bytes),
        );
        body.extend(1_u32.to_le_bytes());
        body.extend(
            [f32::from(n), 0.0, 0.0]
                .into_iter()
                .flat_map(f32::to_le_bytes),
        );
    }
    let length = u32::try_from(body.len() + 8).unwrap_or_default();
    let mut payload: Vec<_> = [1_u32, length, 0]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    payload.extend(body);
    TestChunkFile::ivo()
        .chunk(0x6B8D_F259, 0x901, payload)
        .bytes()
}
