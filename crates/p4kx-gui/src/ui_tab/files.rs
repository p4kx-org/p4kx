// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use crate::EntryIndex;

use super::job::Job;

/// How looking the UI files up ended.
#[derive(Debug)]
pub(super) enum Outcome {
    Ready(Vec<String>),
    ArchiveChanged,
}

/// Returns whether the Entry at `path` is a GFx or SWF movie.
fn is_movie_path(path: &str) -> bool {
    let extension = path.rsplit_once('.').map(|(_, extension)| extension);
    extension.is_some_and(|extension| {
        extension.eq_ignore_ascii_case("gfx") || extension.eq_ignore_ascii_case("swf")
    })
}

/// Looks up the GFx and SWF Entries of `index` on a background thread.
pub(super) fn start(
    index: &Arc<EntryIndex>,
    wake: impl Fn() + Send + 'static,
) -> Result<Job<Outcome>, String> {
    let index = Arc::clone(index);
    Job::spawn("ui-files", wake, move || {
        if index.watch().check().is_err() {
            return Outcome::ArchiveChanged;
        }
        let mut paths: Vec<String> = index
            .archive()
            .map_or_default(p4kx_extraction::Archive::entries)
            .iter()
            .map(p4kx_extraction::Entry::path)
            .filter(|path| is_movie_path(path))
            .map(str::to_owned)
            .collect();
        sort_paths(&mut paths);
        if index.watch().check().is_err() {
            return Outcome::ArchiveChanged;
        }
        Outcome::Ready(paths)
    })
}

fn sort_paths(paths: &mut [String]) {
    paths.sort_unstable_by(|a, b| crate::sort::compare_ignoring_case(a, b));
}

/// The GFx and SWF Entries of the Archive that the search text leaves.
#[derive(Debug, Clone)]
pub struct FileList {
    paths: Vec<String>,
    shown: Vec<u32>,
}

impl FileList {
    pub(super) fn new(paths: Vec<String>) -> Self {
        let mut list = Self {
            paths,
            shown: Vec::new(),
        };
        list.refilter("");
        list
    }

    pub(super) fn refilter(&mut self, query: &str) {
        let folded = query.to_ascii_lowercase();
        let terms: Vec<_> = folded.split_whitespace().collect();
        let mut search = crate::ascii_search::AsciiSearch::default();
        self.shown.clear();
        self.shown.extend(
            self.paths
                .iter()
                .enumerate()
                .filter_map(|(position, path)| {
                    let matches = terms.iter().all(|term| search.contains(path, term));
                    matches.then(|| u32::try_from(position).ok()).flatten()
                }),
        );
    }

    /// Returns how many files the Archive holds.
    #[must_use]
    pub const fn total(&self) -> usize {
        self.paths.len()
    }

    /// Returns how many files the search leaves.
    #[must_use]
    pub const fn shown_len(&self) -> usize {
        self.shown.len()
    }

    /// Returns the Entry path at `position` of the shown files.
    #[must_use]
    pub fn get(&self, position: usize) -> Option<&str> {
        let at = usize::try_from(*self.shown.get(position)?).ok()?;
        self.paths.get(at).map(String::as_str)
    }
}

#[test]
fn movie_terms_fold_ascii_only_and_preserve_path_order() {
    let mut paths = ["FOO/Bar.SWF", "b/über.gfx", "A/Über.SWF", "a/Über.swf"].map(str::to_owned);
    let mut reference = paths.clone();
    reference.sort_unstable_by_key(|path| path.to_ascii_lowercase());
    sort_paths(&mut paths);
    assert_eq!(paths, reference, "ASCII ties and UTF-8 order");
    let mut list = FileList::new(paths.into());
    for query in ["", "  ", "ÜB swF", "üb", " foo  BAR ", "absent", "a/"] {
        list.refilter(query);
        let expected: Vec<_> = reference
            .iter()
            .map(String::as_str)
            .filter(|path| {
                query.split_whitespace().all(|term| {
                    path.to_ascii_lowercase()
                        .contains(&term.to_ascii_lowercase())
                })
            })
            .collect();
        let actual: Vec<_> = (0..list.shown_len())
            .filter_map(|index| list.get(index))
            .collect();
        assert_eq!(actual, expected, "{query:?}");
    }
}
