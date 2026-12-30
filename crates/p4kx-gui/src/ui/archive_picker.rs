// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use egui::Ui;
use flieder_egui::inputs::{Choice, Choices};
use p4kx_channels::Channel;

use super::status::build_label;
use crate::theme::desktop::PICKER_MIN_WIDTH;
use crate::{ComparisonSide, ComparisonText, Model, Text, Texts};

pub(super) enum Picked {
    Archive(PathBuf),
    ChooseFile,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
enum Source<'a> {
    Detected(&'a Path),
    Recent(&'a Path),
}

impl<'a> Source<'a> {
    const fn path(self) -> &'a Path {
        match self {
            Self::Detected(path) | Self::Recent(path) => path,
        }
    }
}

pub(super) fn show(
    ui: &mut Ui,
    model: &Model,
    slot: ComparisonSide,
    label: &str,
    current: Option<&Path>,
    width: f32,
) -> Option<Picked> {
    let texts = model.texts();
    let channels = model.channels().detected();
    let channel_heading = texts.get(Text::ChannelsHeading);
    let recent_heading = texts.get(Text::MenuRecent);
    let mut sources = detected(texts, channels);
    sources.extend(
        model
            .recent()
            .iter()
            .map(|path| (Source::Recent(path), crate::shown_line::path(path))),
    );
    let selected = sources
        .iter()
        .find(|(source, _)| Some(source.path()) == current)
        .map(|(key, _)| *key);
    let fallback = current.map_or_else(
        || texts.get(ComparisonText::PickArchive),
        crate::shown_line::path,
    );
    let command = texts.format(ComparisonText::ChooseFile, &[("side", label.into())]);
    let items: Vec<_> = sources
        .iter()
        .enumerate()
        .map(|(index, (source, name))| {
            let item = Choice::new(*source, name);
            if index == channels.len() {
                item.heading(&recent_heading)
            } else if index == 0 {
                item.heading(&channel_heading)
            } else {
                item
            }
        })
        .collect();
    let choices = Choices::new(ui.make_persistent_id(("archive", slot)), label, &items);
    let result = ui
        .vertical(|ui| {
            ui.set_width(width.max(PICKER_MIN_WIDTH));
            choices.combo_with_action(ui, selected, &fallback, &command)
        })
        .inner;
    if result.action {
        Some(Picked::ChooseFile)
    } else {
        result
            .list
            .confirmed
            .map(|key| Picked::Archive(key.path().to_path_buf()))
    }
}

fn detected<'a>(texts: &Texts, channels: &'a [Channel]) -> Vec<(Source<'a>, String)> {
    let mut names = HashSet::new();
    let mut repeated = HashSet::new();
    for channel in channels {
        if !names.insert(channel.name()) {
            repeated.insert(channel.name());
        }
    }
    channels
        .iter()
        .map(|channel| {
            let path = channel.archive();
            let name = if repeated.contains(channel.name()) {
                crate::shown_line::path(path)
            } else {
                crate::shown_line::full_text(channel.name())
            };
            (Source::Detected(path), side(texts, name, channel))
        })
        .collect()
}

fn side(texts: &Texts, name: String, channel: &Channel) -> String {
    texts.format(
        ComparisonText::Side,
        &[
            ("channel", name.into()),
            ("build", build_label(texts, channel.build()).into()),
        ],
    )
}

#[cfg(test)]
mod tests {
    use crate::{Language, Texts};

    #[test]
    fn installations_with_the_same_channel_and_build_have_distinct_labels() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        let mut paths = p4kx_channels::SearchPaths::default();
        for folder in ["A", "B"] {
            let channel = root.path().join(folder).join("LIVE");
            std::fs::create_dir_all(&channel)?;
            let archive = channel.join("Data.p4k");
            std::fs::write(&archive, [])?;
            paths.manual_archives.push(archive);
        }
        let channels = p4kx_channels::detect(&paths);
        for language in [Language::German, Language::BritishEnglish] {
            let options = super::detected(&Texts::new(language), &channels);
            let [first, second] = options.as_slice() else {
                panic!("expected two installations")
            };
            assert_ne!(first.0, second.0);
            assert_ne!(first.1, second.1);
        }
        Ok(())
    }
}
