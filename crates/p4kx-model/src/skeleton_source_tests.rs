// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_chunks::{ChunkFile, ivo};
use p4kx_testkit::{TestBone, TestChunkFile, TestSkeleton};

use crate::{PositionedSkeleton, SkeletonSource};

#[test]
fn positioned_skeletons_keep_each_original_layout_and_name_slot() {
    let original = TestSkeleton::two_bones();
    let file = TestChunkFile::ivo()
        .chunk(ivo::COMPILED_BONES.id(), 0x901, original.compiled_bones())
        .chunk(
            ivo::COMPILED_BONES_2.id(),
            0x900,
            original.compiled_bones_2(),
        )
        .chunk(
            ivo::COMPILED_BONES_2.id(),
            0x901,
            original.compiled_bones_2(),
        );
    let file = ChunkFile::parse(file.bytes()).expect("IVO fixture");
    let check = |ordinal, name_at, parent_at, relative_at, world_at, node_at: Option<u64>| {
        let chunk = file.chunks().get(ordinal).expect("skeleton chunk");
        let bytes = file.chunk_data(ordinal).expect("complete original span");
        assert!(PositionedSkeleton::supports(chunk));
        let positioned = PositionedSkeleton::read(chunk, ordinal, bytes)
            .expect("valid skeleton")
            .expect("measured layout");
        let [_, tip] = positioned.bones() else {
            panic!("two original bone slots");
        };
        let base = chunk.offset();
        let fields = positioned.sources();
        let source = fields.bone(1).expect("original tip fields");
        assert_eq!(fields.chunk(), ordinal);
        assert_eq!(fields.count_range(), base..base + 4);
        assert_eq!(tip.name, "tip");
        assert_eq!(tip.parent, Some(0));
        assert_eq!(tip.relative.translation, [0.0, 0.0, 2.0]);
        assert_eq!(source.name(), base + name_at..base + name_at + 4);
        assert_eq!(source.parent().start, base + parent_at);
        assert_eq!(
            source.relative_pose(),
            base + relative_at..base + relative_at + 28
        );
        assert_eq!(source.world_pose(), base + world_at..base + world_at + 28);
        assert_eq!(
            source.node().map(|range| range.start),
            node_at.map(|at| base + at)
        );
    };
    check(0, 85, 72, 117, 173, Some(78));
    check(1, 145, 80, 84, 112, None::<u64>);
    let future = file.chunks().get(2).expect("future chunk");
    assert!(!PositionedSkeleton::supports(future));
    assert!(
        PositionedSkeleton::read(future, 2, &[])
            .expect("unsupported layout")
            .is_none()
    );
}

#[test]
fn primary_skeleton_keeps_an_unsupported_preferred_row() -> Result<(), Box<dyn std::error::Error>> {
    let bones = TestSkeleton::two_bones();
    let input = TestChunkFile::ivo()
        .chunk(ivo::COMPILED_BONES.id(), 0x901, bones.compiled_bones())
        .chunk(ivo::COMPILED_BONES_2.id(), 0x901, bones.compiled_bones_2())
        .chunk(ivo::COMPILED_BONES_2.id(), 0x900, bones.compiled_bones_2());
    let file = ChunkFile::parse(input.bytes())?;
    let selected = PositionedSkeleton::primary_ordinal(file.chunks());
    assert_eq!(selected, Some(1), "first preferred chunk takes priority");
    let chunk = file
        .chunks()
        .get(selected.ok_or("original selection")?)
        .ok_or("selected original chunk")?;
    assert!(
        !PositionedSkeleton::supports(chunk),
        "the chosen layout is unproved"
    );
    assert_eq!(
        PositionedSkeleton::primary_ordinal(file.chunks().get(..1).ok_or("fallback chunk")?),
        Some(0),
        "CompiledBones is the fallback when the preferred kind is absent"
    );
    Ok(())
}

#[test]
fn positioned_skeleton_requires_its_original_extent_and_finite_pose() {
    let mut data = TestSkeleton::two_bones().compiled_bones_2();
    let rotation = data.get_mut(16..20).expect("first rotation word");
    rotation.copy_from_slice(&f32::NAN.to_le_bytes());
    let file = TestChunkFile::ivo().chunk(ivo::COMPILED_BONES_2.id(), 0x900, data);
    let file = ChunkFile::parse(file.bytes()).expect("IVO fixture");
    let chunk = file.chunks().first().expect("skeleton chunk");
    let bytes = file.chunk_data(0).expect("complete original span");
    assert!(PositionedSkeleton::read(chunk, 0, &[]).is_err());
    assert!(PositionedSkeleton::read(chunk, 0, bytes).is_err());
}

#[test]
fn both_compact_headers_position_controllers_names_and_poses()
-> Result<(), Box<dyn std::error::Error>> {
    for (padded, shift) in [(false, 0_u64), (true, 32)] {
        let mut data = TestSkeleton::two_bones().compiled_bones();
        if !padded {
            data.drain(16..48);
        }
        data.extend_from_slice(&[0; 3]);
        let file = ChunkFile::parse(
            TestChunkFile::ivo()
                .chunk(ivo::COMPILED_BONES.id(), 0x901, data)
                .bytes(),
        )?;
        let chunk = file.chunks().first().ok_or("chunk")?;
        let base = chunk.offset() + shift;
        let positioned = PositionedSkeleton::read(chunk, 0, file.chunk_data(0).ok_or("bytes")?)?
            .ok_or("skeleton")?;
        let tip = positioned.bones().get(1).ok_or("tip")?;
        assert_eq!(tip.name, "tip", "tip name");
        assert_eq!(tip.parent, Some(0), "tip parent");
        assert_eq!(tip.relative.translation, [0.0, 0.0, 2.0], "tip translation");
        let source = positioned.sources().bone(1).ok_or("source")?;
        assert_eq!(source.name(), base + 53..base + 57, "name span");
        assert_eq!(source.node(), Some(base + 46..base + 48), "node span");
        assert_eq!(
            source.relative_pose(),
            base + 85..base + 113,
            "relative pose span"
        );
        assert_eq!(
            source.world_pose(),
            base + 141..base + 169,
            "world pose span"
        );
        let skeleton = SkeletonSource::read("test", &file)?.ok_or("selection")?;
        assert_eq!(
            skeleton.controller_id_range(1),
            Some(base + 32..base + 36),
            "controller span"
        );
        assert_eq!(
            skeleton.controller_id_range(2),
            None,
            "past last controller"
        );
    }
    Ok(())
}

#[test]
fn required_poses_exclude_a_name_like_sequence_inside_a_short_pose()
-> Result<(), Box<dyn std::error::Error>> {
    let skeleton = TestSkeleton::new(vec![TestBone {
        name: "bone".to_owned(),
        parent: None,
        rotation: [0.0, 0.0, 0.0, 1.0],
        translation: [0.0, 0.0, 1.0],
    }]);
    let mut data = skeleton.compiled_bones();
    data.drain(16..48);
    assert_eq!(
        data.get(64..69),
        Some(b"?\0\0\0\0".as_slice()),
        "pose bytes resemble a padded name"
    );
    let decoded = crate::skeleton::read_compact_bones(&data, None)?;
    let bone = decoded.bones.first().ok_or("bone")?;
    assert_eq!(bone.name, "bone", "short name table");
    assert_eq!(bone.relative.translation, [0.0, 0.0, 1.0], "original pose");
    Ok(())
}

#[test]
fn incomplete_poses_and_invalid_parents_fail_in_both_compact_layouts()
-> Result<(), Box<dyn std::error::Error>> {
    let rejects = |bytes: &[u8]| crate::skeleton::read_compact_bones(bytes, None).is_err();
    for (padded, at) in [(false, 24), (true, 56)] {
        let mut bytes = TestSkeleton::two_bones().compiled_bones();
        if !padded {
            bytes.drain(16..48);
        }
        for missing in 1..=32 {
            assert!(
                rejects(bytes.get(..bytes.len() - missing).ok_or("truncated pose")?),
                "partial pose rejected with {missing} missing bytes in padded={padded}"
            );
        }
        bytes
            .get_mut(at..at + 2)
            .ok_or("parent")?
            .copy_from_slice(&2_i16.to_le_bytes());
        assert!(rejects(&bytes), "invalid parent rejected");
    }
    Ok(())
}
