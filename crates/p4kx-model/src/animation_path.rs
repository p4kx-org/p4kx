// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Named clip and wildcard resolution within an animation list.

/// Normalizes an authored Data- or Animations-rooted archive selector.
#[must_use]
pub fn archive_animation_path(path: &str) -> Option<String> {
    if path.split(['/', '\\']).any(|part| {
        matches!(part, "" | "." | "..")
            || part.contains([':', '\0', '!', '*', '?'])
            || part.ends_with([' ', '.'])
    }) {
        return None;
    }
    let mut parts = path.split(['/', '\\']);
    let first = parts.next()?;
    if first.eq_ignore_ascii_case("data") && parts.next().is_some() {
        Some(path.replace('\\', "/"))
    } else if first.eq_ignore_ascii_case("animations") && parts.next().is_some() {
        Some(format!("Data/{}", path.replace('\\', "/")))
    } else {
        None
    }
}

/// A CAF selector with the original CAF-only constructor.
pub type NamedCafSelector<'a> = NamedClipSelector<'a>;

/// A concrete loose clip alias with its original path spelling.
#[derive(Debug, Clone, Copy)]
pub struct NamedClipSelector<'a> {
    path: &'a str,
    rooted: bool,
    aim: bool,
}

impl<'a> NamedClipSelector<'a> {
    /// Identifies a concrete CAF alias without expanding wildcards or directives.
    #[must_use]
    pub fn new(name: &str, path: &'a str) -> Option<Self> {
        Self::loose(name, path).filter(|selector| !selector.is_aim())
    }

    /// Identifies a concrete CAF or AIM registration.
    #[must_use]
    pub fn loose(name: &str, path: &'a str) -> Option<Self> {
        let (_, extension) = path.rsplit_once('.')?;
        let aim = extension.eq_ignore_ascii_case("aim");
        if name.is_empty()
            || name.starts_with(['#', '$'])
            || name.contains(['*', '?'])
            || path.contains(['*', '?'])
            || !(aim || extension.eq_ignore_ascii_case("caf"))
        {
            return None;
        }
        let rooted = path.split_once(['/', '\\']).is_some_and(|(first, _)| {
            first.eq_ignore_ascii_case("animations") || first.eq_ignore_ascii_case("data")
        });
        Some(Self { path, rooted, aim })
    }

    /// Returns whether this alias names a loose AIM.
    #[must_use]
    pub const fn is_aim(self) -> bool {
        self.aim
    }

    /// Whether resolution uses the preceding folder of this `AnimationList`.
    #[must_use]
    pub const fn uses_scope(self) -> bool {
        !self.rooted
    }

    /// Resolves a rooted alias or a relative alias under its authored folder.
    #[must_use]
    pub fn archive_path(self, scope: Option<&str>) -> Option<String> {
        if self.rooted {
            return archive_animation_path(self.path);
        }
        let folder = scope?.trim_end_matches(['/', '\\']);
        if folder.is_empty() {
            return None;
        }
        archive_animation_path(&format!("{folder}/{}", self.path))
    }
}

/// Why a terminal-star registration cannot be expanded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternError {
    /// The alias or filename has an unsupported pattern.
    UnsupportedPattern,
    /// Relative pattern with no active filepath.
    MissingFolder,
    /// The active directory is invalid.
    InvalidFilepath,
}

/// A wildcard resolved against its animation list, independent of file type.
#[derive(Debug)]
pub struct Wildcard {
    folder: String,
    stem_prefix: String,
    recursive: bool,
    uses_scope: bool,
}

impl Wildcard {
    /// Resolves a terminal-star registration and returns the original alias prefix.
    /// The caller selects the supported file extensions.
    ///
    /// # Errors
    /// Reports an invalid pattern or an unusable relative base.
    pub fn parse<'a>(
        name: &'a str,
        path: &str,
        scope: Option<&str>,
    ) -> Result<(Self, &'a str), PatternError> {
        let alias = terminal_star(name).ok_or(PatternError::UnsupportedPattern)?;
        if name.starts_with(['#', '$']) || alias.contains(['/', '\\']) {
            return Err(PatternError::UnsupportedPattern);
        }
        let pattern = FilePattern::parse(path)?;
        let uses_scope = !rooted(pattern.folder);
        let folder = pattern.archive_folder(uses_scope, scope)?;
        Ok((
            Self {
                folder,
                stem_prefix: pattern.stem_prefix.to_owned(),
                recursive: pattern.recursive,
                uses_scope,
            },
            alias,
        ))
    }

    /// Returns whether the active filepath supplied the base.
    #[must_use]
    pub const fn uses_scope(&self) -> bool {
        self.uses_scope
    }

    /// Returns the normalised base directory with its trailing separator.
    #[must_use]
    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// Tests a directory key including its trailing separator.
    #[must_use]
    pub fn includes_folder(&self, folder: &str) -> bool {
        if self.recursive {
            folder.starts_with(&self.folder)
        } else {
            folder == self.folder
        }
    }

    /// Returns the wildcarded portion of the file stem in its original case.
    #[must_use]
    pub fn capture<'a>(&self, stem: &'a str) -> Option<&'a str> {
        let (prefix, capture) = stem.split_at_checked(self.stem_prefix.len())?;
        (!stem.is_empty() && prefix.eq_ignore_ascii_case(&self.stem_prefix)).then_some(capture)
    }
}

struct FilePattern<'source> {
    folder: &'source str,
    stem_prefix: &'source str,
    extension: &'source str,
    recursive: bool,
}

impl<'source> FilePattern<'source> {
    fn parse(path: &'source str) -> Result<Self, PatternError> {
        if path.starts_with(['/', '\\']) {
            return Err(PatternError::UnsupportedPattern);
        }
        let (folder, file) = path.rsplit_once(['/', '\\']).unwrap_or(("", path));
        let (folder, recursive) = match folder.rsplit_once(['/', '\\']) {
            Some((literal, "*")) if !literal.is_empty() => (literal, true),
            _ if folder == "*" => ("", true),
            _ => (folder, false),
        };
        if folder.contains(['*', '?']) {
            return Err(PatternError::UnsupportedPattern);
        }
        let (stem, extension) = file
            .rsplit_once('.')
            .ok_or(PatternError::UnsupportedPattern)?;
        let stem_prefix = terminal_star(stem).ok_or(PatternError::UnsupportedPattern)?;
        Ok(Self {
            folder,
            stem_prefix,
            extension,
            recursive,
        })
    }

    fn archive_folder(
        &self,
        uses_scope: bool,
        scope: Option<&str>,
    ) -> Result<String, PatternError> {
        let mut literal = String::new();
        if !self.folder.is_empty() {
            literal.push_str(self.folder);
            literal.push('/');
        }
        literal.push_str(self.stem_prefix);
        literal.push('.');
        literal.push_str(self.extension);
        if !uses_scope {
            return archive_animation_path(&literal)
                .map(directory_key)
                .ok_or(PatternError::UnsupportedPattern);
        }
        let scope = scope
            .ok_or(PatternError::MissingFolder)?
            .trim_end_matches(['/', '\\']);
        if !rooted(scope) {
            return Err(PatternError::InvalidFilepath);
        }
        if let Some(path) = archive_animation_path(&format!("{scope}/{literal}")) {
            return Ok(directory_key(path));
        }
        Err(
            if archive_animation_path(&format!("Data/{literal}")).is_some() {
                PatternError::InvalidFilepath
            } else {
                PatternError::UnsupportedPattern
            },
        )
    }
}

fn terminal_star(pattern: &str) -> Option<&str> {
    let prefix = pattern.strip_suffix('*')?;
    (!prefix.contains(['*', '?'])).then_some(prefix)
}

fn rooted(path: &str) -> bool {
    path.split(['/', '\\']).next().is_some_and(|root| {
        root.eq_ignore_ascii_case("data") || root.eq_ignore_ascii_case("animations")
    })
}

/// Returns the case-folded folder of a normalised Archive path with its separator.
#[must_use]
pub fn directory_key(mut path: String) -> String {
    if let Some(separator) = path.rfind('/') {
        path.truncate(separator + 1);
    }
    path.make_ascii_lowercase();
    path
}
