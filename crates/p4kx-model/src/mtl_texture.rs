// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

/// The material slot of the diffuse map.
pub const DIFFUSE_SLOT: &str = "TexSlot1";

/// Returns the last `_` part of a texture file's name without extension that is not a plain
/// number, as written: `ddna` for `a/b_ddna.tif`, `detail` for `a/b_detail_01.tif`.
///
/// Only tails of plain digits are skipped (`_01`, not `_01a` or `_v2`). A name made of numbers and
/// `_` only gives its last part.
#[must_use]
pub fn texture_suffix(file: &str) -> &str {
    let stem = texture_stem(file);
    stem.rsplit('_')
        .find(|part| !part.is_empty() && !part.bytes().all(|byte| byte.is_ascii_digit()))
        .or_else(|| stem.rsplit('_').next())
        .unwrap_or(stem)
}

fn texture_stem(file: &str) -> &str {
    let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// Recognizes the `_blendmap` and `_blendmap_diff` endings of four-way masks.
pub(crate) fn is_blend_map_file(file: &str) -> bool {
    if file.starts_with('$') {
        return false;
    }
    let mut parts = texture_stem(file).rsplit('_').peekable();
    parts.next_if(|part| part.eq_ignore_ascii_case("diff"));
    parts
        .next()
        .is_some_and(|part| part.eq_ignore_ascii_case("blendmap"))
        && parts.next().is_some()
}

/// Returns the [`texture_suffix`] of `file` folded to ASCII lower case: `ddna` for `a/B_DDNA.tif`.
#[must_use]
pub fn texture_suffix_lowercase(file: &str) -> String {
    texture_suffix(file).to_ascii_lowercase()
}

impl crate::TextureSlot {
    /// Identifies a static layer reflection tile, optionally including a repurposed diffuse tile.
    #[must_use]
    pub fn is_layer_reflectance(&self, allow_diffuse: bool) -> bool {
        if self.map != "TexSlot6" || self.file.trim_start().starts_with('$') {
            return false;
        }
        let suffix = texture_suffix(&self.file);
        suffix.eq_ignore_ascii_case("spec")
            || suffix.eq_ignore_ascii_case("specular")
            || (allow_diffuse && suffix.eq_ignore_ascii_case("diff"))
            || (suffix.eq_ignore_ascii_case("colored")
                && self
                    .file
                    .rsplit('_')
                    .nth(1)
                    .is_some_and(|s| s.eq_ignore_ascii_case("spec")))
    }
}

#[cfg(test)]
mod tests {
    use super::{texture_suffix, texture_suffix_lowercase};

    #[test]
    fn the_suffix_skips_numbered_tails() {
        for (file, expected) in [
            ("a/b_ddna.tif", "ddna"),
            ("a\\b_DDN.tif", "DDN"),
            ("a/aegs_ext_detail_01.tif", "detail"),
            ("a/b_diff_2.tif", "diff"),
            ("a/b.tif", "b"),
            ("a/01.tif", "01"),
            ("a/b_01_02.tif", "b"),
            ("", ""),
        ] {
            assert_eq!(texture_suffix(file), expected, "{file}");
        }
    }

    #[test]
    fn only_plain_number_tails_are_skipped() {
        for (file, expected) in [
            ("a/b_diff_01.tif", "diff"),
            ("a/b_diff_01a.tif", "01a"),
            ("a/b_diff_v2.tif", "v2"),
        ] {
            assert_eq!(texture_suffix(file), expected, "{file}");
        }
    }

    #[test]
    fn the_lowercase_suffix_folds_ascii_case() {
        assert_eq!(texture_suffix_lowercase("a\\B_DDNA.tif"), "ddna");
        assert_eq!(
            texture_suffix_lowercase("a/Aegs_Ext_Detail_01.tif"),
            "detail"
        );
    }
}
