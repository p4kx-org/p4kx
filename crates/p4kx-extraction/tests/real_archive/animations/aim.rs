// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::model::AimDirection;
use p4kx_extraction::{AimLibrary, AnimationSet, Archive, GlbOptions, ModelSource, PathIndex};
use p4kx_testkit::{check_glb, real_archive_path};

use super::{SKELETON, TestResult};

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn human_aim_directions_bind_and_write_valid_single_key_channels() -> TestResult {
    let archive = Archive::open(real_archive_path()?)?;
    let index = PathIndex::new(&archive);
    let female = "Data/Objects/Characters/Human/female_v2/export/bhf_skeleton_v2.chr";
    for path in [SKELETON, female] {
        let skeleton = ModelSource::from_index(&index, path)?;
        let bones = &skeleton.model().bones;
        let poses = AimLibrary::from_archive(&index, path, bones)?.into_poses();
        assert!(!poses.is_empty(), "{path}");
        let mut clips = AnimationSet::default();
        for pose in &poses {
            for (yaw, pitch) in [(0.0, 0.0), (-37.0, 15.0), (22.5, -45.0)] {
                let direction = AimDirection::new(yaw, pitch).ok_or("direction")?;
                let clip = pose
                    .sample(direction)
                    .ok_or_else(|| pose.path().to_owned())?;
                assert!(clip.bind(bones).unbound.is_empty(), "{}", pose.path());
                clips.push_aim(clip);
            }
        }
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("aim.glb");
        skeleton.write_glb_animated(&clips, &GlbOptions::default(), &file)?;
        let glb = check_glb(&std::fs::read(file)?)?;
        assert_eq!(glb.document.animations().len(), clips.animations.len());
        for animation in glb.document.animations() {
            for channel in animation.channels() {
                assert_eq!(channel.sampler().input().count(), 1);
            }
        }
    }
    Ok(())
}
