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

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn aim_tracking_uses_real_timed_body_motion_on_both_skeletons() -> TestResult {
    let archive = Archive::open(real_archive_path()?)?;
    let index = PathIndex::new(&archive);
    let bounds = p4kx_extraction::AnimationBounds {
        files: 64,
        bytes: 64 << 20,
    };
    let cancel = p4kx_extraction::CancelToken::default();
    for (path, folders) in [
        (
            SKELETON,
            [
                "Animations/Characters/Human/male_v7",
                "Animations/pu/male",
                "Animations/Characters/Human/heads/male",
            ],
        ),
        (
            "Data/Objects/Characters/Human/female_v2/export/bhf_skeleton_v2.chr",
            [
                "Animations/Characters/Human/female_v2",
                "Animations/pu/female",
                "Animations/Characters/Human/heads/female",
            ],
        ),
    ] {
        let skeleton = ModelSource::from_index(&index, path)?;
        let bones = &skeleton.model().bones;
        let bases = AnimationSet::aim_bases(&index, &folders, bones, bounds, &cancel)?;
        let base = bases.first().ok_or("no timed body animation")?;
        let poses = AimLibrary::from_archive(&index, path, bones)?.into_poses();
        let pose = poses
            .iter()
            .find(|pose| pose.path().ends_with("cockpit_mobiglas_aimposes.aim"))
            .ok_or("cockpit")?;
        assert!(pose.can_correct());
        let mut target =
            p4kx_extraction::model::AimTarget::new([-2.0, 4.0, 1.0], Some([2.0, 4.0, 2.0]));
        target.procedural = true;
        target.smooth_ms = 200;
        let baked = pose.bake(
            Some(base),
            p4kx_extraction::model::AimMotion::Tracking(target),
        )?;
        assert!((base.duration_seconds() - baked.duration_seconds()).abs() < 1e-5);
        let mut clips = AnimationSet::default();
        clips.push_aim(baked);
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("tracked.glb");
        skeleton.write_glb_animated(&clips, &GlbOptions::default(), &file)?;
        let glb = check_glb(&std::fs::read(file)?)?;
        let clip = glb.document.animations().next().ok_or("missing clip")?;
        assert!(
            clip.channels()
                .any(|channel| channel.sampler().input().count() > 1)
        );
    }
    Ok(())
}
