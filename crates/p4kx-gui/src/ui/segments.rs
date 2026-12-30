// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Localised choices for P4KX views.

use egui::Ui;
use flieder_egui::segmented::{self, Kind, Segment};
use p4kx_settings::ModelMaterials;

use super::search::eyebrow;
use crate::{EntityText, Text, Texts};

/// Localised option and formatted count retained with the view data.
pub(super) struct Counted<T> {
    pub(super) key: T,
    pub(super) name: String,
    pub(super) count: String,
}

impl<T: Copy> Counted<T> {
    pub(super) fn segment(&self) -> Segment<'_, T> {
        Segment::new(self.key, &self.name).with_count(&self.count)
    }
}

/// Maps fixed-order product options to a single choice.
pub(super) fn choice(
    ui: &mut Ui,
    texts: &Texts,
    heading: impl Into<Text>,
    labels: &[String],
    active: Option<usize>,
) -> Option<usize> {
    let title = heading.into();
    let options: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(index, name)| Segment::new(Some(index), name))
        .collect();
    segmented::show(
        ui,
        ui.make_persistent_id(title),
        &texts.get(title),
        Kind::Text,
        active,
        &options,
    )
    .flatten()
}

/// Shows the shared preview controls for an Entity or a Character.
pub(super) fn lod<const N: usize>(
    ui: &mut Ui,
    texts: &Texts,
    levels: [u32; N],
    current: u32,
) -> Option<u32> {
    let name = texts.get(EntityText::ViewLod);
    ui.label(eyebrow(&name));
    let labels = levels.map(|level| (level, level.to_string()));
    let options = labels
        .each_ref()
        .map(|(level, label)| Segment::new(*level, label));
    segmented::show(
        ui,
        ui.make_persistent_id(EntityText::ViewLod),
        &name,
        Kind::Numbers,
        current,
        &options,
    )
}

pub(super) fn materials(
    ui: &mut Ui,
    texts: &Texts,
    current: ModelMaterials,
) -> Option<ModelMaterials> {
    let heading = EntityText::ViewMaterials;
    let name = texts.get(heading);
    ui.label(eyebrow(&name));
    let colours = texts.get(EntityText::ViewColours);
    let textures = texts.get(EntityText::ViewTextures);
    let options = [
        Segment::new(ModelMaterials::Colours, &colours),
        Segment::new(ModelMaterials::Textures, &textures),
    ];
    segmented::show(
        ui,
        ui.make_persistent_id(heading),
        &name,
        Kind::Text,
        current,
        &options,
    )
}

/// Measures a disabled set in an isolated scope before placing the live groups.
pub(super) fn width(ui: &mut Ui, draw: impl FnOnce(&mut Ui)) -> f32 {
    let builder = egui::UiBuilder::new()
        .id_salt("measure")
        .sizing_pass()
        .invisible()
        .layout(egui::Layout::left_to_right(egui::Align::Center));
    let mut sample = ui.new_child(builder);
    sample.set_max_width(f32::INFINITY);
    draw(&mut sample);
    sample.min_rect().width().ceil()
}

#[cfg(test)]
mod tests {
    use egui::Key;
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use flieder_egui::design::{Capabilities, DensityPreference};

    use crate::theme::{self, Platform, Profile};
    use crate::{ASSEMBLY_LODS, Language, Model};

    #[test]
    fn hybrid_lod_changes_only_on_activation_and_keeps_focus_when_resized() {
        let model = Model::new(Language::German);
        let mut harness = Harness::builder()
            .with_context_setup(theme::apply)
            .with_pixels_per_point(1.5)
            .with_size([420.0, 150.0])
            .build_ui_state(
                move |ui, state: &mut (Profile, u32)| {
                    let platform = Platform {
                        capabilities: Some(Capabilities::Hybrid),
                        ..Platform::default()
                    };
                    theme::paint(ui, state.0, platform, |ui, _| {
                        ui.horizontal(|ui| {
                            if let Some(lod) = super::lod(ui, model.texts(), ASSEMBLY_LODS, state.1)
                            {
                                state.1 = lod;
                            }
                        });
                    });
                },
                (Profile::default(), 0),
            );
        harness.run_steps(3);
        let first = harness.get_by_role_and_label(Role::RadioButton, "0");
        assert_eq!(first.rect().width(), 48.0);
        first.focus();
        harness.run_steps(2);
        harness.key_press(Key::ArrowRight);
        harness.run_steps(2);
        assert_eq!(harness.state().1, 0);
        harness.state_mut().0.density = DensityPreference::Compact;
        harness.run_steps(3);
        let next = harness.get_by_role_and_label(Role::RadioButton, "1");
        assert!(next.accesskit_node().is_focused());
        assert_eq!(next.rect().size(), egui::Vec2::splat(28.0));
        harness.key_press(Key::Enter);
        harness.run_steps(3);
        assert_eq!(harness.state().1, 1);
    }
}
