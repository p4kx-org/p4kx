// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::theme::ink;
use crate::theme::tokens::{FS_XS, Weight};
use crate::widgets::text::plain;
use crate::widgets::{number, toggle};
use crate::{ExtractionText as T, Texts};
use egui::Ui;
use p4kx_settings::{ExtractionAudio, ExtractionTextures};

const AUDIO: [(ExtractionAudio, T); 3] = [
    (ExtractionAudio::Ogg, T::AudioOgg),
    (ExtractionAudio::Wav, T::AudioWav),
    (ExtractionAudio::Raw, T::AudioRaw),
];

const MAX_MIP_LEVEL: u32 = 15;

/// Shows the sound formats of a Conversion and the note that soundbanks are unpacked.
pub(super) fn audio_choices(ui: &mut Ui, texts: &Texts, audio: &mut ExtractionAudio) {
    let choices = AUDIO.map(|(key, text)| (key, texts.get(text), true));
    if let Some(next) = toggle::radio(ui, "audio", &texts.get(T::AudioLabel), *audio, &choices) {
        *audio = next;
    }
    let note = texts.get(T::AudioBanks);
    ui.label(plain(note, FS_XS, Weight::Regular).color(ink::muted()));
}

/// Shows the texture outputs of a Conversion: merge, PNG with its mip level, raw parts.
pub(super) fn texture_choices(
    ui: &mut Ui,
    texts: &Texts,
    textures: &mut ExtractionTextures,
) -> bool {
    toggle::checkbox(ui, &mut textures.merge, &texts.get(T::TextureMerge));
    toggle::checkbox(ui, &mut textures.png, &texts.get(T::TexturePng));
    let png = textures.png;
    let valid = ui
        .indent("extraction-texture-mip", |ui| {
            let choices = [
                (false, texts.get(T::TextureMipLargest), png),
                (true, texts.get(T::TextureMipLevel), png),
            ];
            if let Some(custom) = toggle::radio(
                ui,
                "mip",
                &texts.get(crate::ModelExportText::TextureMipHeading),
                textures.mip > 0,
                &choices,
            ) {
                textures.mip = if custom { textures.mip.max(1) } else { 0 };
            }
            let mut level = textures.mip.max(1);
            let valid = number::mip(
                ui,
                texts,
                &mut level,
                MAX_MIP_LEVEL,
                png && textures.mip > 0,
            );
            if textures.mip > 0 {
                textures.mip = level;
            }
            valid
        })
        .inner;
    toggle::checkbox(ui, &mut textures.keep_raw, &texts.get(T::TextureRaw));
    valid
}
