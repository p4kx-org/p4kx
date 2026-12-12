// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::Archive;
use p4kx_testkit::{ArchiveBuilder, TestAnimation, TestDba, TestEntry, TestSkeleton, TestTrack};

pub(super) const MODEL: &str = "Data\\Objects\\door.cga";
const IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

pub(super) fn animation(name: &str) -> TestAnimation {
    TestAnimation::new(name, 30).track(
        TestTrack::new(TestSkeleton::controller_id(1))
            .rotations(&[(0, IDENTITY), (30, IDENTITY)])
            .positions(&[(0, [0.0; 3]), (30, [1.0; 3])]),
    )
}

pub(super) fn unknown_format() -> TestAnimation {
    TestAnimation::new("bad.caf", 30).track(
        TestTrack::new(1)
            .rotation_code(0x99)
            .rotations(&[(0, IDENTITY)]),
    )
}

pub(super) fn archive(dir: &tempfile::TempDir) -> Result<Archive, Box<dyn Error>> {
    let path = dir.path().join("Data.p4k");
    let pack = TestDba::new()
        .animation(animation("pack/open.caf"))
        .animation(animation("pack/close.caf").additive());
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            "Data\\Objects\\open.caf",
            animation("open.caf").caf(),
        ))
        .entry(TestEntry::stored(
            "Data\\Objects\\lift_add.caf",
            animation("lift_add.caf").additive().caf(),
        ))
        .entry(TestEntry::stored("Data\\Objects\\pack.dba", pack.bytes()))
        .entry(TestEntry::stored(
            "Data\\Objects\\broken.caf",
            vec![1, 2, 3],
        ))
        .entry(TestEntry::stored(
            "Data\\Other\\badkeys.caf",
            unknown_format().caf(),
        ))
        .entry(TestEntry::stored(
            "Data\\Other\\badpack.dba",
            TestDba::new()
                .animation(unknown_format())
                .animation(animation("good.caf"))
                .bytes(),
        ))
        .entry(TestEntry::stored(MODEL, vec![0; 4]))
        .write_to(&path)?;
    Ok(Archive::open_with_key(
        &path,
        Some(p4kx_testkit::test_key()),
    )?)
}
