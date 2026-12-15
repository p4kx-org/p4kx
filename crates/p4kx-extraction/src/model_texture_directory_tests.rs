// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_gltf::TextureLoader;
use p4kx_testkit::{ArchiveBuilder, TestEntry};
use sha2::{Digest as _, Sha256};

use super::ArchiveTextures;
use crate::{Archive, PathIndex};

#[test]
fn dds_directory_requires_unique_consecutive_digests_without_alpha_siblings()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("directory.p4k");
    let stored = |name| TestEntry::stored(name, b"not an image").with_sha256();
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/ok.dds.1", b"part").with_sha256())
        .entry(stored("Data/ok.dds"))
        .entry(stored("Data/gap.dds"))
        .entry(stored("Data/gap.dds.2"))
        .entry(stored("Data/double.dds"))
        .entry(stored("Data/double.dds.1"))
        .entry(stored("data/DOUBLE.dds.1"))
        .entry(stored("Data/alpha.dds"))
        .entry(stored("Data/alpha.dds.a"))
        .entry(stored("Data/orphan.dds"))
        .entry(stored("Data/orphan.dds.1a"))
        .entry(stored("Data/partial.dds"))
        .entry(TestEntry::stored("Data/partial.dds.1", b"no hash"))
        .entry(TestEntry::stored("Data/unverified.dds", b"no hash"))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let index = PathIndex::new(&archive);
    let textures = ArchiveTextures::new(&index);
    let expected = Sha256::new()
        .chain_update(Sha256::digest(b"not an image"))
        .chain_update(Sha256::digest(b"part"))
        .finalize();
    assert_eq!(
        textures.dds_directory_digest("OK.dds"),
        Some(expected.into())
    );
    for name in [
        "missing",
        "gap",
        "double",
        "alpha",
        "orphan",
        "partial",
        "unverified",
    ] {
        assert_eq!(
            textures.dds_directory_digest(&format!("{name}.dds")),
            None,
            "{name}"
        );
    }
    Ok(())
}
