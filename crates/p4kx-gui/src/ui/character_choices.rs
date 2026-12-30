// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Label, Rect, Role, ScrollArea, Sense, Ui, WidgetInfo, pos2, vec2};
use p4kx_assembly::BodyVariant;

use super::search::eyebrow;
use super::segments;
use super::{Dialog, Requests};
use crate::theme::character_metrics::CHARACTER_EXPRESSION_ROWS;
use crate::theme::desktop::{
    AUDIO_CONTROL_GAP, MODAL_GROUP_GAP, ROW_FONT, SPINNER_INLINE, TREE_PADDING_LEFT, row_height,
};
use crate::theme::ink;
use crate::theme::tokens::{FS_XS, SPACE_1, SPACE_2, Weight};
use crate::widgets::button::{self, Kind, Size};
use crate::widgets::frames;
use crate::widgets::indicator::spinner;
use crate::widgets::text::{line, paint_left, plain};
use crate::widgets::toggle::checkbox;
use crate::{CharacterText as T, CharactersTab, ChooserKind, Model, Texts};
use egui::emath::Numeric;
use flieder_egui::inputs::{Change, Scale, Slider};
use flieder_egui::selection::{Row, RowEvent};

const BODIES: [BodyVariant; 2] = [BodyVariant::Male, BodyVariant::Female];
const STRENGTH_STEP: f64 = 0.05;

enum Ask {
    Body(BodyVariant),
    HeadFromArchive,
    HeadFromFile,
    HeadRemove,
    LoadoutChoose,
    LoadoutClear,
    PieceAdd,
    PieceRemove(usize),
    Expressions(bool),
    Expression(Option<usize>),
    Strength(f32),
}

/// Shows the choices of the Character: the body, the head, the Loadout and the pieces, the
/// expressions.
pub(super) fn show(ui: &mut Ui, model: &mut Model, requests: &mut Requests) {
    let catalogued = model.entities().catalogue().is_some();
    let ask = {
        let (tab, texts) = model.characters_with_texts();
        let tab: &CharactersTab = tab;
        frames::preview_body()
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = SPACE_1;
                [
                    body(ui, tab, texts),
                    head(ui, tab, texts),
                    armour(ui, tab, texts, catalogued),
                    expressions(ui, tab, texts),
                ]
                .into_iter()
                .flatten()
                .next()
            })
            .inner
    };
    if let Some(ask) = ask {
        apply(ui, model, &ask, requests);
    }
}

fn apply(ui: &Ui, model: &mut Model, ask: &Ask, requests: &mut Requests) {
    match ask {
        Ask::Body(variant) => model.characters_mut().set_body(*variant),
        Ask::HeadFromArchive => {
            model.begin_character_choice(ChooserKind::Head);
        }
        Ask::HeadFromFile => requests.dialog = Some(Dialog::CharacterChf),
        Ask::HeadRemove => model.characters_mut().clear_head(),
        Ask::LoadoutChoose => {
            model.begin_character_choice(ChooserKind::Loadout);
        }
        Ask::LoadoutClear => model.characters_mut().clear_loadout(),
        Ask::PieceAdd => {
            model.begin_character_choice(ChooserKind::Piece);
        }
        Ask::PieceRemove(position) => model.characters_mut().remove_piece(*position),
        Ask::Expressions(enabled) => model.characters_mut().set_expressions_enabled(*enabled),
        Ask::Expression(position) => model.characters_mut().choose_expression(*position),
        Ask::Strength(weight) => model.characters_mut().set_expression_weight(*weight),
    }
    ui.ctx().request_repaint();
}

fn heading(ui: &mut Ui, texts: &Texts, text: impl Into<crate::Text>) {
    ui.add_space(MODAL_GROUP_GAP / 2.0);
    ui.label(eyebrow(&texts.get(text)));
}

fn muted(ui: &mut Ui, text: String) {
    ui.add(Label::new(plain(text, FS_XS, Weight::Regular).color(ink::muted())).wrap());
}

fn body(ui: &mut Ui, tab: &CharactersTab, texts: &Texts) -> Option<Ask> {
    heading(ui, texts, T::BodyHeading);
    let labels = [texts.get(T::BodyMale), texts.get(T::BodyFemale)];
    let active = BODIES.iter().position(|variant| *variant == tab.body());
    let locked = tab.head().is_some();
    let clicked = ui
        .add_enabled_ui(!locked, |ui| {
            segments::choice(ui, texts, T::BodyHeading, &labels, active)
        })
        .inner;
    if locked {
        muted(ui, texts.get(T::BodyFromHead));
    }
    clicked
        .and_then(|at| BODIES.get(at))
        .map(|variant| Ask::Body(*variant))
}

fn head(ui: &mut Ui, tab: &CharactersTab, texts: &Texts) -> Option<Ask> {
    heading(ui, texts, T::HeadHeading);
    let mut ask = None;
    if tab.is_reading_head() {
        ui.horizontal(|ui| {
            spinner(ui, SPINNER_INLINE);
            muted(ui, texts.get(T::HeadReading));
        });
    } else if let Some(head) = tab.head() {
        let args = [
            ("name", head.name().to_owned().into()),
            ("rig", head.rig().to_owned().into()),
        ];
        ui.add(
            Label::new(plain(
                texts.format(T::HeadLine, &args),
                FS_XS,
                Weight::Regular,
            ))
            .wrap(),
        );
    } else {
        muted(ui, texts.get(T::HeadNone));
    }
    if let Some(reason) = tab.head_failure() {
        let text = texts.format(T::HeadFailed, &[("reason", reason.to_owned().into())]);
        ui.add(Label::new(plain(text, FS_XS, Weight::Regular).color(ink::error())).wrap());
    }
    let listed = tab
        .sources()
        .is_some_and(|sources| !sources.heads().is_empty());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = AUDIO_CONTROL_GAP;
        let archive = texts.get(T::HeadFromArchive);
        if button::button(ui, Kind::Outline, Size::Compact, &archive, listed).clicked() {
            ask = Some(Ask::HeadFromArchive);
        }
        let file = texts.get(T::HeadFromFile);
        if button::button(ui, Kind::Outline, Size::Compact, &file, true).clicked() {
            ask = Some(Ask::HeadFromFile);
        }
        if tab.head().is_some() {
            let remove = texts.get(T::HeadRemove);
            if button::button(ui, Kind::Ghost, Size::Compact, &remove, true).clicked() {
                ask = Some(Ask::HeadRemove);
            }
        }
    });
    ask
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn armour(ui: &mut Ui, tab: &CharactersTab, texts: &Texts, catalogued: bool) -> Option<Ask> {
    heading(ui, texts, T::ArmourHeading);
    let mut ask = None;
    match tab.loadout() {
        Some(path) => {
            let args = [("name", file_name(path).to_owned().into())];
            ui.add(
                Label::new(plain(
                    texts.format(T::LoadoutLine, &args),
                    FS_XS,
                    Weight::Regular,
                ))
                .wrap(),
            );
        }
        None => muted(ui, texts.get(T::LoadoutNone)),
    }
    let listed = tab
        .sources()
        .is_some_and(|sources| !sources.loadouts().is_empty());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = AUDIO_CONTROL_GAP;
        let choose = texts.get(T::LoadoutChoose);
        if button::button(ui, Kind::Outline, Size::Compact, &choose, listed).clicked() {
            ask = Some(Ask::LoadoutChoose);
        }
        if tab.loadout().is_some() {
            let clear = texts.get(T::LoadoutClear);
            if button::button(ui, Kind::Ghost, Size::Compact, &clear, true).clicked() {
                ask = Some(Ask::LoadoutClear);
            }
        }
    });
    if tab.pieces().is_empty() {
        muted(ui, texts.get(T::PiecesNone));
    }
    ui.spacing_mut().item_spacing.y = 0.0;
    for (position, piece) in tab.pieces().iter().enumerate() {
        if ui
            .push_id(position, |ui| piece_row(ui, texts, piece.name()))
            .inner
        {
            ask = Some(Ask::PieceRemove(position));
        }
    }
    ui.spacing_mut().item_spacing.y = SPACE_1;
    let add = texts.get(T::PieceAdd);
    if button::button(ui, Kind::Outline, Size::Compact, &add, catalogued).clicked() {
        ask = Some(Ask::PieceAdd);
    }
    ask
}

fn piece_row(ui: &mut Ui, texts: &Texts, name: &str) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), row_height()), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::ListItem, true, name));
    let side = rect.height();
    let icon = Rect::from_center_size(
        pos2(rect.right() - side / 2.0, rect.center().y),
        vec2(side, side),
    );
    let label = texts.format(T::PieceRemove, &[("name", name.to_owned().into())]);
    let removed = button::close_icon(ui, icon, &label).clicked();
    let inner = Rect::from_min_max(
        pos2(rect.left() + TREE_PADDING_LEFT + SPACE_2, rect.top()),
        pos2(icon.left() - SPACE_2, rect.bottom()),
    );
    let galley = line(
        ui,
        plain(name, ROW_FONT, Weight::Regular),
        inner.width().max(0.0),
    );
    paint_left(ui, inner, galley, ink::text());
    removed
}

fn expressions(ui: &mut Ui, tab: &CharactersTab, texts: &Texts) -> Option<Ask> {
    heading(ui, texts, T::ExpressionsHeading);
    if tab.head().is_none() {
        muted(ui, texts.get(T::ExpressionsNoHead));
        return None;
    }
    let mut ask = None;
    let mut enabled = tab.expressions_enabled();
    if checkbox(ui, &mut enabled, &texts.get(T::ExpressionsLoad)).changed() {
        ask = Some(Ask::Expressions(enabled));
    }
    if !enabled {
        return ask;
    }
    let names = tab.expressions();
    if names.is_empty() {
        if !tab.is_building() {
            muted(ui, texts.get(T::ExpressionsNone));
        }
        return ask;
    }
    let chosen = tab.expression();
    ScrollArea::vertical()
        .id_salt("characters-expressions")
        .max_height(row_height() * CHARACTER_EXPRESSION_ROWS)
        .auto_shrink([false, true])
        .show_rows(ui, row_height(), names.len() + 1, |ui, range| {
            for row in range {
                let position = row.checked_sub(1);
                let name = position.map_or_else(
                    || texts.get(T::ExpressionNeutral),
                    |at| {
                        names
                            .get(at)
                            .map_or_else(String::new, |one| one.name().to_owned())
                    },
                );
                if Row::new(ui.make_persistent_id(("expression", row)), &name)
                    .show(ui, chosen == position)
                    == Some(RowEvent::Select)
                {
                    ask = Some(Ask::Expression(position));
                }
            }
        });
    strength(ui, tab, texts).or(ask)
}

fn strength(ui: &mut Ui, tab: &CharactersTab, texts: &Texts) -> Option<Ask> {
    let chosen = tab.expression();
    let format = |weight: f64| {
        texts.format(
            T::ExpressionStrength,
            &[("percent", format!("{:.0}", weight * 100.0).into())],
        )
    };
    let weight = f64::from(tab.expression_weight());
    let Ok(scale) = Scale::try_new(0.0..=1.0, STRENGTH_STEP) else {
        return None;
    };
    let label = format(weight);
    let slider =
        Slider::new(ui.make_persistent_id(("strength", chosen)), &label, scale).seek_on_press();
    match slider.show_phased(ui, weight, |w| format!("{:.0} %", w * 100.0)) {
        Some(Change::Commit { value, .. }) => Some(Ask::Strength(f32::from_f64(value))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use flieder_egui::design::DensityPreference;

    use crate::{Language, Model, theme};

    #[test]
    fn compact_piece_targets_stay_in_their_own_rows() {
        let model = Model::new(Language::BritishEnglish);
        let profile = theme::Profile {
            density: DensityPreference::Compact,
            ..Default::default()
        };
        let mut window = Harness::builder()
            .with_context_setup(theme::apply)
            .build_ui(move |ui| {
                theme::paint(ui, profile, theme::Platform::default(), |ui, _| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (index, piece) in ["A", "B"].into_iter().enumerate() {
                        ui.push_id(index, |ui| super::piece_row(ui, model.texts(), piece));
                    }
                });
            });
        window.run_steps(3);
        let first = window
            .get_by_role_and_label(Role::Button, "Remove A")
            .rect();
        let second = window
            .get_by_role_and_label(Role::Button, "Remove B")
            .rect();
        assert_eq!(first.height(), 28.0);
        assert!(first.bottom() <= second.top());
    }
}
