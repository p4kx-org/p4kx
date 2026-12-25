// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_archive::EntryOrigin;
use p4kx_model::Animation;

use rayon::prelude::*;

use crate::animation_load::{self, Described, Kind, Loaded, kind};
use crate::animation_set::{
    ADDITIVE_REASON, MAX_ANIMATION_FILE_LEN, Source, names, normalised, stem,
};
use crate::{
    AnimationChoice, ChunkSource, ConversionError, EvidenceMode, PathIndex,
    PositionedUnreadAnimation, UnreadAnimation,
};

/// What a read of animation sources found, before it takes the shape of a front-end's type.
pub(crate) struct Gathered<T> {
    pub(crate) animations: Vec<T>,
    pub(crate) origins: Vec<String>,
    pub(crate) archive_sources: Vec<Option<EntryOrigin>>,
    pub(crate) matched_specs: Vec<Vec<String>>,
    pub(crate) unread: Vec<PositionedUnreadAnimation>,
    pub(crate) files: usize,
}

impl<T> Default for Gathered<T> {
    fn default() -> Self {
        Self {
            animations: Vec::new(),
            origins: Vec::new(),
            archive_sources: Vec::new(),
            matched_specs: Vec::new(),
            unread: Vec::new(),

            files: 0,
        }
    }
}

/// What the choice asks for: every animation, or the ones the specs name.
pub(crate) struct Wanted<'a> {
    specs: Vec<&'a str>,
    by_name: bool,
    evidence: Option<ReadEvidence>,
}

#[derive(Clone, Copy)]
pub(crate) enum ReadEvidence {
    Off,
    MatchedSpecs,
    UnreadClips,
    SelectedAndUnread,
    Counts,
}

impl<'a> Wanted<'a> {
    const fn captures_unread(&self) -> bool {
        matches!(
            self.evidence,
            Some(
                ReadEvidence::UnreadClips | ReadEvidence::SelectedAndUnread | ReadEvidence::Counts
            )
        )
    }

    fn of(choice: &'a AnimationChoice, evidence: Option<ReadEvidence>) -> Self {
        match choice {
            AnimationChoice::Named(specs) => Self {
                specs: specs.iter().map(String::as_str).collect(),
                by_name: true,
                evidence,
            },
            AnimationChoice::All => Self {
                specs: Vec::new(),
                by_name: false,
                evidence,
            },
        }
    }

    fn hits(&self, name: &str, path: &str) -> Vec<&'a str> {
        self.specs
            .iter()
            .copied()
            .filter(|spec| names(spec, name, path))
            .collect()
    }

    /// Returns whether a source is worth reading: databases always, since their animations
    /// show their names only inside, and `.caf` files by their stem.
    fn reads(&self, source: &Source, kind: Kind) -> bool {
        !self.by_name
            || source.explicit
            || kind == Kind::Dba
            || !self.hits(stem(&source.label), &source.label).is_empty()
    }

    fn missing(&self, sources: &[Source], matched: &HashSet<&str>) -> Vec<String> {
        self.specs
            .iter()
            .filter(|spec| {
                !matched.contains(**spec)
                    && !sources
                        .iter()
                        .any(|source| source.whole && names(spec, "", &source.label))
            })
            .map(|spec| (*spec).to_owned())
            .collect()
    }
}

/// Sorts and merges `sources`, reads those the choice wants and collects the animations.
pub(crate) fn read<T: Described + Send>(
    sources: Vec<Source>,
    choice: &AnimationChoice,
    open: impl Fn(&str) -> Result<ChunkSource, ConversionError> + Sync,
    load: impl Fn(&ChunkSource, &str, Kind, bool) -> Result<Loaded<T>, ConversionError> + Sync,
) -> Result<Gathered<T>, ConversionError> {
    read_observing(
        sources,
        choice,
        |label, _| open(label),
        load,
        ReadEvidence::Off,
        |_, _| {},
    )
}

pub(crate) fn read_values(
    index: &PathIndex<'_>,
    sources: Vec<Source>,
    choice: &AnimationChoice,
) -> Result<Gathered<Animation>, ConversionError> {
    collect(
        sources,
        choice,
        |label, _| {
            ChunkSource::from_index_with_evidence(
                index,
                label,
                MAX_ANIMATION_FILE_LEN,
                EvidenceMode::ValuesOnly,
                None,
            )
        },
        |file, label, kind, _| animation_load::load(file, label, kind),
        None,
        |_, _| {},
    )
}

pub(crate) fn read_observing<T: Described + Send>(
    sources: Vec<Source>,
    choice: &AnimationChoice,
    open: impl Fn(&str, &mut Option<EntryOrigin>) -> Result<ChunkSource, ConversionError> + Sync,
    load: impl Fn(&ChunkSource, &str, Kind, bool) -> Result<Loaded<T>, ConversionError> + Sync,
    evidence: ReadEvidence,
    observe: impl FnMut(Option<&EntryOrigin>, &Loaded<T>),
) -> Result<Gathered<T>, ConversionError> {
    collect(sources, choice, open, load, Some(evidence), observe)
}

fn collect<T: Described + Send>(
    mut sources: Vec<Source>,
    choice: &AnimationChoice,
    open: impl Fn(&str, &mut Option<EntryOrigin>) -> Result<ChunkSource, ConversionError> + Sync,
    load: impl Fn(&ChunkSource, &str, Kind, bool) -> Result<Loaded<T>, ConversionError> + Sync,
    evidence: Option<ReadEvidence>,
    mut observe: impl FnMut(Option<&EntryOrigin>, &Loaded<T>),
) -> Result<Gathered<T>, ConversionError> {
    merge_sources(&mut sources);
    let wanted = Wanted::of(choice, evidence);
    let results: Vec<_> = sources
        .par_iter()
        .filter_map(|source| {
            let kind = kind(&source.label)?;
            wanted.reads(source, kind).then(|| {
                let mut origin = None;
                let loaded = open(&source.label, &mut origin).and_then(|file| {
                    origin = file.archive_origin().cloned();
                    load(&file, &source.label, kind, source.explicit)
                });
                (source, origin, loaded)
            })
        })
        .collect();
    let mut set = Gathered::default();
    let mut matched: HashSet<&str> = HashSet::new();
    for (source, origin, result) in results {
        let loaded = match result {
            Ok(loaded) => loaded,
            Err(error) if is_fatal(source, &error) => return Err(error),
            Err(error) => {
                let row = unread_source(&source.label, &error);
                set.unread.push(row.with_origin(origin.as_ref()));
                continue;
            }
        };
        observe(origin.as_ref(), &loaded);
        set.files += 1;

        set.unread.extend(
            loaded
                .unread
                .into_iter()
                .map(|row| row.with_origin(origin.as_ref())),
        );
        keep(
            &mut set,
            &mut matched,
            &wanted,
            source,
            origin.as_ref(),
            loaded.animations,
        );
    }
    let missing = wanted.missing(&sources, &matched);
    if missing.is_empty() {
        Ok(set)
    } else {
        Err(ConversionError::UnknownAnimations { names: missing })
    }
}

fn merge_sources(sources: &mut Vec<Source>) {
    sources.sort_by_cached_key(|source| (normalised(&source.label), !source.whole));
    sources.dedup_by(|later, earlier| {
        let same = normalised(&later.label) == normalised(&earlier.label);
        earlier.explicit |= same && later.explicit;
        earlier.whole |= same && later.whole;
        same
    });
}

/// Adds the animations of `source` that the choice wants to `set`, and lists the additive ones
/// nothing names as unread.
fn keep<'a, T: Described>(
    set: &mut Gathered<T>,
    matched: &mut HashSet<&'a str>,
    wanted: &Wanted<'a>,
    source: &Source,
    origin: Option<&EntryOrigin>,
    animations: Vec<T>,
) {
    let caf_by_caller = source.explicit && kind(&source.label) == Some(Kind::Caf);
    for animation in animations {
        let hits = wanted.hits(animation.name(), animation.path());
        if animation.additive() && hits.is_empty() && !caf_by_caller {
            if wanted.by_name && !source.whole {
                continue;
            }
            let coordinates = if wanted.captures_unread() {
                animation.additive_coordinates()
            } else {
                None
            };
            let row = PositionedUnreadAnimation::new(
                additive_row(source, animation.name().to_owned()),
                coordinates,
            );
            set.unread.push(row.with_origin(origin));
        } else if source.whole || !wanted.by_name || !hits.is_empty() {
            if matches!(wanted.evidence, Some(ReadEvidence::MatchedSpecs)) {
                set.matched_specs
                    .push(hits.iter().map(|spec| (*spec).to_owned()).collect());
            }
            matched.extend(hits);
            set.origins.push(source.label.clone());
            if wanted.evidence.is_some() {
                set.archive_sources.push(origin.cloned());
            }
            set.animations.push(animation);
        }
    }
}

/// Returns whether a failure to read `source` fails the whole read: a file the caller named, or
/// one that does not exist.
const fn is_fatal(source: &Source, error: &ConversionError) -> bool {
    source.explicit
        || matches!(
            error,
            ConversionError::UnknownEntry(_)
                | ConversionError::NoSuchFile { .. }
                | ConversionError::Cancelled
        )
}

fn unread_source(label: &str, error: &ConversionError) -> PositionedUnreadAnimation {
    let mut text = error.to_string();
    let mut cause = std::error::Error::source(error);
    while let Some(next) = cause {
        text.push_str(": ");
        text.push_str(&next.to_string());
        cause = next.source();
    }
    PositionedUnreadAnimation::new(
        UnreadAnimation {
            source: label.to_owned(),
            name: None,
            reason: text,
        },
        None,
    )
}

/// Retains counts and unread rows in source order without storing accepted clips.
pub(crate) fn summarize(
    mut sources: Vec<Source>,
    open: impl Fn(&str) -> Result<ChunkSource, ConversionError> + Sync,
) -> Result<(usize, Vec<UnreadAnimation>), ConversionError> {
    merge_sources(&mut sources);
    let summaries: Vec<_> = sources
        .par_iter()
        .filter_map(|source| {
            let kind = kind(&source.label)?;
            Some(summarize_source(source, kind, &open))
        })
        .collect();
    let mut count = 0;
    let mut unread = Vec::new();
    for summary in summaries {
        let (accepted, rows) = summary?;
        count += accepted;
        unread.extend(rows);
    }
    Ok((count, unread))
}

fn summarize_source(
    source: &Source,
    kind: Kind,
    open: impl Fn(&str) -> Result<ChunkSource, ConversionError>,
) -> Result<(usize, Vec<UnreadAnimation>), ConversionError> {
    let read =
        open(&source.label).and_then(|file| animation_load::load(&file, &source.label, kind));
    let decoded = match read {
        Ok(decoded) => decoded,
        Err(error) if is_fatal(source, &error) => return Err(error),
        Err(error) => return Ok((0, vec![unread_source(&source.label, &error).into_unread()])),
    };
    let mut unread: Vec<_> = decoded
        .unread
        .into_iter()
        .map(PositionedUnreadAnimation::into_unread)
        .collect();
    let mut count = 0;
    for clip in decoded.animations {
        if clip.additive && !(source.explicit && kind == Kind::Caf) {
            unread.push(additive_row(source, clip.name));
        } else {
            count += 1;
        }
    }
    Ok((count, unread))
}

fn additive_row(source: &Source, name: String) -> UnreadAnimation {
    UnreadAnimation {
        source: source.label.clone(),
        name: Some(name),
        reason: ADDITIVE_REASON.to_owned(),
    }
}
