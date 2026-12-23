// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

/// Case-insensitive ASCII search with reusable storage for long terms.
#[derive(Default)]
pub(crate) struct AsciiSearch {
    folded: String,
}

impl AsciiSearch {
    /// Tests for an ASCII-lowercased term, including an empty one.
    pub(crate) fn contains(&mut self, text: &str, term: &str) -> bool {
        if term.len() > text.len() {
            return false;
        }
        // Bound the work per window when the input contains repeated prefixes.
        if term.len() <= size_of::<u64>() {
            return term.is_empty()
                || text
                    .as_bytes()
                    .windows(term.len())
                    .any(|part| part.eq_ignore_ascii_case(term.as_bytes()));
        }
        self.folded.clear();
        self.folded.push_str(text);
        self.folded.make_ascii_lowercase();
        self.folded.contains(term)
    }
}

#[test]
fn long_terms_preserve_non_ascii_case_and_ignore_ascii_case() {
    let mut search = AsciiSearch::default();
    let repeated = "a".repeat(16_383);
    let path = format!("{}Über.GFX", "A".repeat(32_768));
    assert!(search.contains(&path, ""), "empty term");
    assert!(
        !search.contains(&path, &format!("{repeated}b")),
        "absent suffix"
    );
    assert!(
        search.contains(&path, &format!("{repeated}Über.gfx")),
        "ASCII case"
    );
    assert!(
        !search.contains(&path, &format!("{repeated}über.gfx")),
        "non-ASCII case"
    );
}
