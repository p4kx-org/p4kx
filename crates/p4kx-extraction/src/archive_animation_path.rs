// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

pub use p4kx_model::animation_path::{NamedCafSelector, NamedClipSelector, archive_animation_path};

/// Calculates the image checksum for an archive-relative DBA Entry.
#[must_use]
pub fn animation_bank_path_crc32(path: &str) -> Option<u32> {
    let (root, child) = path.split_once(['/', '\\'])?;
    if !root.eq_ignore_ascii_case("data") {
        return None;
    }
    let (_, extension) = child.rsplit_once('.')?;
    if !extension.eq_ignore_ascii_case("dba") {
        return None;
    }
    let mut hash = crc32fast::Hasher::new();
    for byte in child.bytes() {
        let normalized = if byte == b'\\' {
            b'/'
        } else {
            byte.to_ascii_lowercase()
        };
        hash.update(&[normalized]);
    }
    Some(hash.finalize())
}
