// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The animation names of a Mannequin animation database (`.adb`) and of the databases it nests.

use std::collections::HashSet;
use std::sync::Arc;

use p4kx_extraction::{EntryOrigin, EvidenceMode, SourceLocation};

use super::files;

use crate::loadout_xml::{AttributeNamespaces, Node, Scope};
use crate::markup::{self, Budget, Element};
use crate::{ModelFailure, ModelProvider};

const MAX_DATABASE_BYTES: u64 = 16 << 20;

const MAX_DATABASES: usize = 64;

const MAX_NAMES: usize = 1 << 16;

/// The animation names of a database and what could not be read of it or of its nested databases.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Clips {
    /// The names in the order of their first use, each once, ignoring ASCII case.
    pub(super) names: Vec<String>,
    pub(super) selectors: Vec<NameSelector>,
    pub(super) unpositioned_selectors: bool,
    /// The nested databases that could not be read, each with why.
    pub(super) unread: Vec<(String, String)>,
    /// What was dropped because a limit was reached, each as a sentence for a report.
    pub(super) truncated: Vec<String>,
}

#[derive(Debug)]
pub(super) struct NameSelector {
    pub(super) name: String,
    pub(super) input: EntryOrigin,
    pub(super) position: SourceLocation,
    pub(super) route: Route,
}

impl PartialEq for NameSelector {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.input.binding() == other.input.binding()
            && self.position == other.position
            && self.route == other.route
    }
}

impl Eq for NameSelector {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum Route {
    #[default]
    Root,
    Nested(Arc<NestedRoute>),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct NestedRoute {
    pub(super) parent: Route,
    pub(super) selector: Option<SelectorOrigin>,
}

#[derive(Debug)]
pub(super) struct SelectorOrigin {
    pub(super) input: EntryOrigin,
    pub(super) position: SourceLocation,
}

impl PartialEq for SelectorOrigin {
    fn eq(&self, other: &Self) -> bool {
        self.input.binding() == other.input.binding() && self.position == other.position
    }
}

impl Eq for SelectorOrigin {}

const NAMESPACES: AttributeNamespaces = AttributeNamespaces {
    text_bytes: "mannequinAnimationTextBytes",
    cryxml_attribute: "mannequinAnimationCryXmlAttribute",
};

/// Why the database an Entity names gives no clips.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum DatabaseProblem {
    /// The Archive has no such file.
    Missing,
    /// The file is too large or is no database; the text says why.
    Unreadable(String),
}

/// Reads the animation names of the database at `path`, a path below `Data`, and of the databases
/// its `SubADB` elements name, breadth first, within [`MAX_DATABASES`] and [`MAX_NAMES`].
///
/// # Errors
///
/// Returns why the database at `path` itself cannot be read; a nested database that cannot be read
/// is listed in [`Clips::unread`], and what a limit dropped in [`Clips::truncated`].
pub(super) fn clips(
    models: &impl ModelProvider,
    mode: EvidenceMode,
    path: &str,
) -> Result<Clips, DatabaseProblem> {
    let mut clips = Clips::default();
    let mut seen_names = HashSet::new();
    let mut seen_files: HashSet<String> = HashSet::from([key(path)]);
    let route = (mode == EvidenceMode::Checked).then_some(Route::Root);
    let mut queue = vec![(path.to_owned(), route)];
    let (mut next, mut databases_dropped, mut names_dropped) = (0, false, false);
    while let Some((file, route)) = queue.get(next).cloned() {
        let nested = match read(
            models,
            &file,
            mode,
            route.as_ref(),
            &mut clips,
            &mut seen_names,
        ) {
            Ok(found) => {
                names_dropped |= found.names_dropped;
                found.databases
            }
            Err(problem) if next == 0 => return Err(problem),
            Err(problem) => {
                clips.unread.push((file, describe(&problem)));
                Vec::new()
            }
        };
        for (file, selector) in nested {
            if !seen_files.insert(key(&file)) {
                continue;
            }
            if queue.len() < MAX_DATABASES {
                let nested = route.as_ref().map(|parent| {
                    Route::Nested(Arc::new(NestedRoute {
                        parent: parent.clone(),
                        selector,
                    }))
                });
                queue.push((file, nested));
            } else {
                databases_dropped = true;
            }
        }
        next += 1;
    }
    if databases_dropped {
        clips.truncated.push(format!(
            "only the first {MAX_DATABASES} animation databases are read, the others are left out"
        ));
    }
    if names_dropped {
        clips.truncated.push(format!(
            "only the first {MAX_NAMES} animation names of the databases are kept"
        ));
    }
    Ok(clips)
}

fn key(path: &str) -> String {
    path.replace('\\', "/").to_ascii_lowercase()
}

fn describe(problem: &DatabaseProblem) -> String {
    match problem {
        DatabaseProblem::Missing => "it is not in the Archive".to_owned(),
        DatabaseProblem::Unreadable(reason) => reason.clone(),
    }
}

fn read(
    models: &impl ModelProvider,
    path: &str,
    mode: EvidenceMode,
    route: Option<&Route>,
    output: &mut Clips,
    seen: &mut HashSet<String>,
) -> Result<Found, DatabaseProblem> {
    let (origin, bytes) = files::read(models, path, MAX_DATABASE_BYTES, mode);
    let bytes = bytes.map_err(|failure| match failure {
        ModelFailure::Missing => DatabaseProblem::Missing,
        other => DatabaseProblem::Unreadable(other.to_string()),
    })?;
    let mut budget = Budget::new(bytes.len());
    markup::parse_with_source(&bytes, &mut budget, |root, original, scope| {
        Ok(collect(
            &root,
            original,
            scope,
            origin.as_ref().zip(route),
            output,
            seen,
        ))
    })
    .map_err(DatabaseProblem::Unreadable)
}

struct Found {
    databases: Vec<(String, Option<SelectorOrigin>)>,
    names_dropped: bool,
}

fn collect(
    root: &Element,
    original: Node<'_, '_>,
    scope: &Scope<'_, '_>,
    observed: Option<(&EntryOrigin, &Route)>,
    output: &mut Clips,
    seen: &mut HashSet<String>,
) -> Found {
    let mut found = Found {
        databases: Vec::new(),
        names_dropped: false,
    };
    let mut stack = vec![(root, observed.map(|_| original))];
    while let Some((element, source)) = stack.pop() {
        if element.name.eq_ignore_ascii_case("Animation")
            && let Some(name) = element.attribute("name").filter(|name| !name.is_empty())
        {
            if admit_name(name, output, seen) {
                if let Some(((input, route), node)) = observed.zip(source) {
                    if let Some(SelectorOrigin { input, position }) =
                        selector_origin(input, scope, node, "name")
                    {
                        output.selectors.push(NameSelector {
                            name: name.to_owned(),
                            input,
                            position,
                            route: route.clone(),
                        });
                    } else {
                        output.unpositioned_selectors = true;
                    }
                }
            } else {
                found.names_dropped = true;
            }
        }
        if element.name.eq_ignore_ascii_case("SubADB")
            && let Some(file) = element.attribute("File").filter(|file| !file.is_empty())
        {
            found.databases.push((
                file.to_owned(),
                observed
                    .zip(source)
                    .and_then(|((input, _), node)| selector_origin(input, scope, node, "File")),
            ));
        }
        if let Some(source) = source {
            let children = source.children().into_iter().map(Some);
            stack.extend(element.children.iter().zip(children).rev());
        } else {
            stack.extend(element.children.iter().rev().map(|child| (child, None)));
        }
    }
    found
}

fn admit_name(name: &str, output: &mut Clips, seen: &mut HashSet<String>) -> bool {
    let key = name.to_ascii_lowercase();
    if output.names.len() == MAX_NAMES {
        return seen.contains(&key);
    }
    if seen.insert(key) {
        output.names.push(name.to_owned());
    }
    true
}

fn selector_origin(
    origin: &EntryOrigin,
    scope: &Scope<'_, '_>,
    source: Node<'_, '_>,
    field: &str,
) -> Option<SelectorOrigin> {
    Some(SelectorOrigin {
        input: origin.clone(),
        position: NAMESPACES.location(&scope.attribute_ascii_position(source, field)?, field)?,
    })
}

#[cfg(test)]
#[path = "database_tests.rs"]
mod tests;
