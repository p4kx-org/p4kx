// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Align, Layout, Ui};

use super::extraction::{foot, group_label, path_field, refusal_notice};
use super::{Dialog, Requests};
use crate::theme::desktop::MODAL_GROUP_GAP;
use crate::theme::ink;
use crate::theme::tokens::{FS_XS, Weight};
use crate::widgets::button::{self, Kind, Size};
use crate::widgets::frames::{self, Tone};
use crate::widgets::text::plain;
use crate::widgets::toggle;
use crate::{
    ExtractionText, MODEL_MATERIALS, MODEL_TEXTURE_MIPS, Model, ModelExportSetup,
    ModelExportText as T, Text, Texts, format,
};
use p4kx_settings::ModelMaterials;

enum Action {
    Submit,
    Close,
    ChooseFile,
}

/// Shows the Export as GLB setup while it is open and applies what the user chose.
pub(super) fn setup(ui: &Ui, model: &mut Model, requests: &mut Requests) {
    let Some((setup, texts)) = model.model_export_setup_with_texts() else {
        return;
    };
    let title = texts.get(T::SetupTitle);
    let close_dialog = texts.get(Text::CloseDialog);
    let shown =
        frames::modal(frames::modal_id("model-export-setup"), Tone::Normal).show(ui.ctx(), |ui| {
            crate::widgets::placement::set_body_width(ui, frames::MODAL_WIDE_BODY_WIDTH);
            let closed = frames::head(ui, (&title, Tone::Normal), true, Some(&close_dialog));
            let action =
                frames::scrolling_body(ui, "model-export-body", |ui| choices(ui, texts, setup));
            let pressed = foot(
                ui,
                texts,
                (T::Start, setup.is_ready()),
                ExtractionText::Close,
            );
            let chosen = match pressed {
                Some(true) => Some(Action::Submit),
                Some(false) => Some(Action::Close),
                None => None,
            };
            if closed {
                Some(Action::Close)
            } else {
                action.or(chosen)
            }
        });
    frames::modal_decoration(
        ui.ctx(),
        shown.response.layer_id,
        shown.response.rect,
        Tone::Normal,
    );
    let close = shown.should_close();
    match shown.inner {
        Some(Action::Submit) => {
            let ctx = ui.ctx().clone();
            requests.settings_changed |= model.submit_model_export(move || ctx.request_repaint());
        }
        Some(Action::Close) => model.close_model_export_setup(),
        Some(Action::ChooseFile) => requests.dialog = Some(Dialog::ModelFile),
        None if close => model.close_model_export_setup(),
        None => {}
    }
}

fn choices(ui: &mut Ui, texts: &Texts, setup: &mut ModelExportSetup) -> Option<Action> {
    let mut action = None;
    let name = texts.format(T::Model, &[("name", setup.name().to_owned().into())]);
    ui.label(plain(name, FS_XS, Weight::Regular).color(ink::muted()));
    ui.add_space(MODAL_GROUP_GAP);
    let language = texts.language();
    let levels: Vec<_> = setup
        .lods()
        .iter()
        .map(|lod| {
            let triangles = u64::try_from(lod.triangles).unwrap_or(u64::MAX);
            let label = texts.format(
                T::Lod,
                &[
                    ("level", lod.level.into()),
                    ("triangles", triangles.into()),
                    ("number", format::number(triangles, language).into()),
                ],
            );
            (lod.level, label, true)
        })
        .collect();
    if let Some(level) = toggle::radio(ui, "lod", &texts.get(T::LodHeading), setup.lod(), &levels) {
        setup.set_lod(level);
    }
    materials(ui, texts, setup);
    animations(ui, texts, setup);
    ui.add_space(MODAL_GROUP_GAP);
    group_label(ui, &texts.get(T::FileHeading));
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let choose = texts.get(T::ChooseFile);
            if button::button(ui, Kind::Ghost, Size::Normal, &choose, true).clicked() {
                action = Some(Action::ChooseFile);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                path_field(ui, texts.get(T::FileNone), setup.file());
            });
        });
    });
    refusal_notice(ui, texts, setup.refusal());
    action
}

fn animations(ui: &mut Ui, texts: &Texts, setup: &mut ModelExportSetup) {
    if !setup.animations_offered() && setup.aim.is_none() {
        return;
    }
    ui.add_space(MODAL_GROUP_GAP);
    group_label(ui, &texts.get(T::AnimationsHeading));
    if let Some(aim) = &mut setup.aim {
        toggle::checkbox(ui, &mut aim.write, &texts.get(T::Aim));
    }
    if !setup.animations_offered() {
        return;
    }
    let count = setup.animation_count();
    let label = if count == 0 {
        texts.get(T::AnimationsUnknown)
    } else {
        let number = u64::try_from(count).unwrap_or(u64::MAX);
        texts.format(
            T::Animations,
            &[
                ("count", number.into()),
                ("number", format::number(number, texts.language()).into()),
            ],
        )
    };
    let mut written = setup.animations();
    if toggle::checkbox(ui, &mut written, &label).changed() {
        setup.set_animations(written);
    }
    if count == 0 {
        ui.colored_label(ink::warning(), texts.get(T::AnimationsLarge));
    }
}

fn materials(ui: &mut Ui, texts: &Texts, setup: &mut ModelExportSetup) {
    ui.add_space(MODAL_GROUP_GAP);
    let choices = MODEL_MATERIALS.map(|materials| {
        let label = texts.get(match materials {
            ModelMaterials::Colours => T::MaterialsColours,
            ModelMaterials::Textures => T::MaterialsTextures,
        });
        (materials, label, true)
    });
    if let Some(materials) = toggle::radio(
        ui,
        "materials",
        &texts.get(T::MaterialsHeading),
        setup.materials(),
        &choices,
    ) {
        setup.set_materials(materials);
    }
    if setup.materials() == ModelMaterials::Textures {
        ui.add_space(MODAL_GROUP_GAP);
        let mips = MODEL_TEXTURE_MIPS.map(|mip| {
            let label = texts.format(
                T::TextureMip,
                &[("level", mip.into()), ("divisor", (1_u32 << mip).into())],
            );
            (mip, label, true)
        });
        if let Some(mip) = toggle::radio(
            ui,
            "texture-mip",
            &texts.get(T::TextureMipHeading),
            setup.texture_mip(),
            &mips,
        ) {
            setup.set_texture_mip(mip);
        }
        ui.add_space(MODAL_GROUP_GAP);
    }
    let mut colours = setup.vertex_colours();
    if toggle::checkbox(ui, &mut colours, &texts.get(T::VertexColours)).changed() {
        setup.set_vertex_colours(colours);
    }
}
