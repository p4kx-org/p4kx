// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Label, ScrollArea, Ui};
use flieder_egui::selection::{Row, RowEvent};

use super::entity_loadout_head;
use super::entity_status::{own_status, status_kinds};
use crate::theme::desktop::{SCROLLBAR_THIN, SPINNER, row_height};
use crate::theme::ink;
use crate::theme::tokens::{FS_SM, SPACE_2, Weight};
use crate::widgets::button::{self, Kind, Size};
use crate::widgets::chip::{self, Tone};
use crate::widgets::frames;
use crate::widgets::text::plain;
use crate::widgets::toggle::{self, Check};
use crate::widgets::tooltip;
use crate::{
    EntityText, LoadoutRow, LoadoutSession, Model, PortMismatch, ResolveFailure, RowChange, Texts,
};

const HEADER: &str = "loadout-header-height";

/// Keeps the header and the minimum number of full port rows above the lower frame.
pub(super) fn minimum_height(ui: &Ui) -> f32 {
    use crate::theme::assembly_metrics::{ASSEMBLY_TREE_MIN_HEIGHT, ASSEMBLY_TREE_MIN_ROWS};

    let header = ui
        .data(|data| data.get_temp::<f32>(egui::Id::unique(HEADER)))
        .unwrap_or_else(row_height);
    let rows = ASSEMBLY_TREE_MIN_ROWS.mul_add(row_height() + ink::gap(), -ink::gap());
    let insets = super::panes::INNER.total_margin() + frames::preview_body().total_margin();
    (header + rows + insets.sum().y).max(ASSEMBLY_TREE_MIN_HEIGHT)
}

enum Action {
    Toggle(String),
    Include(String, bool),
    Replace(String),
    Restore(String),
    Hidden(String, bool),
    Reset,
}

/// Shows the Loadout of the selected Entity: its name and changes, then the ports as a tree where
/// a branch can be left out and an Entity replaced.
pub(super) fn show(ui: &mut Ui, model: &mut Model) {
    let texts = model.texts();
    let Some(session) = model.entities().loadout() else {
        let text =
            plain(texts.get(EntityText::LoadoutNone), FS_SM, Weight::Regular).color(ink::muted());
        ui.add(Label::new(text));
        return;
    };
    let top = ui.cursor().top();
    let reset = entity_loadout_head::show(ui, texts, session);
    super::panes::remember_height(ui, HEADER, top);
    let action = reset
        .then_some(Action::Reset)
        .or_else(|| body(ui, texts, session));
    let Some(action) = action else {
        return;
    };
    let Some(session) = model.entities_mut().loadout_mut() else {
        return;
    };
    match action {
        Action::Toggle(path) => session.toggle(&path),
        Action::Include(path, included) => {
            let _ignored = session.set_excluded(&path, !included);
        }
        Action::Restore(path) => session.restore(&path),
        Action::Hidden(path, hidden) => session.assembly_mut().set_hidden(&path, hidden),
        Action::Reset => session.reset(),
        Action::Replace(path) => model.entities_mut().begin_replace(&path),
    }
}

fn failure_alert(ui: &mut Ui, texts: &Texts, failure: &ResolveFailure) {
    let text = match failure {
        ResolveFailure::ArchiveChanged => texts.get(EntityText::LoadoutArchiveChanged),
        ResolveFailure::NoRecord(guid) => texts.format(
            EntityText::LoadoutNoRecord,
            &[("guid", guid.to_string().into())],
        ),
        ResolveFailure::Cancelled => texts.get(EntityText::LoadoutStopped),
        ResolveFailure::Lost => texts.get(EntityText::LoadoutLost),
        ResolveFailure::Failed(reason) => texts.format(
            EntityText::LoadoutFailed,
            &[("reason", reason.clone().into())],
        ),
    };
    frames::danger_alert(ui, |ui| {
        ui.add(Label::new(text).selectable(true));
    });
}

fn body(ui: &mut Ui, texts: &Texts, session: &LoadoutSession) -> Option<Action> {
    if let Some(failure) = session.failure() {
        failure_alert(ui, texts, failure);
    }
    let Some(view) = session.view() else {
        if session.is_resolving() {
            ui.add_space(SPINNER);
            ui.label(
                plain(
                    texts.get(EntityText::LoadoutResolving),
                    FS_SM,
                    Weight::Regular,
                )
                .color(ink::text()),
            );
        }
        return None;
    };
    mismatches(ui, texts, view.mismatches());
    if view.rows().is_empty() {
        let text = plain(
            texts.get(EntityText::LoadoutNoPorts),
            FS_SM,
            Weight::Regular,
        )
        .color(ink::muted());
        ui.add(Label::new(text));
        return None;
    }
    let shown = session.shown();
    let mut action = None;
    ui.spacing_mut().scroll.bar_width = SCROLLBAR_THIN;
    ui.spacing_mut().item_spacing.y = ink::gap();
    ScrollArea::both()
        .id_salt("entities-loadout")
        .auto_shrink(false)
        .show_rows(ui, row_height(), shown.len(), |ui, visible| {
            for position in visible {
                let row = shown.get(position).and_then(|at| view.rows().get(*at));
                if let Some(row) = row
                    && let Some(done) = port(ui, texts, session, row)
                {
                    action = Some(done);
                }
            }
        });
    action
}

fn mismatches(ui: &mut Ui, texts: &Texts, mismatches: &[PortMismatch]) {
    if mismatches.is_empty() {
        return;
    }
    frames::warning_alert(ui, |ui| {
        for mismatch in mismatches {
            let text = texts.format(
                EntityText::LoadoutMismatch,
                &[
                    ("entity", mismatch.entity.clone().into()),
                    ("port", mismatch.path.clone().into()),
                    ("reason", mismatch.reason.clone().into()),
                ],
            );
            ui.add(Label::new(text).selectable(true));
        }
    });
    ui.add_space(SPACE_2);
}

fn port(ui: &mut Ui, texts: &Texts, session: &LoadoutSession, row: &LoadoutRow) -> Option<Action> {
    ui.push_id(row.path(), |ui| {
        ui.horizontal(|ui| {
            ui.set_max_width(f32::INFINITY);
            let mut action = targets(ui, texts, session, row);
            if let Some(entity) = row.entity() {
                ui.add(Label::new(entity).extend());
            }
            if row.change() == RowChange::Replaced
                && button::button(
                    ui,
                    Kind::Ghost,
                    Size::Compact,
                    &texts.get(EntityText::Restore),
                    true,
                )
                .clicked()
            {
                action = Some(Action::Restore(row.path().to_owned()));
            }
            for (label, tone) in statuses((texts, session), row) {
                let response = chip::badge(&label, tone).show(ui, ui.available_width());
                if let Some(reason) = row.unresolved() {
                    tooltip::hover(response, |ui| {
                        tooltip::line(ui, reason);
                    });
                }
            }
            action
        })
        .inner
    })
    .inner
}

fn targets(
    ui: &mut Ui,
    texts: &Texts,
    session: &LoadoutSession,
    row: &LoadoutRow,
) -> Option<Action> {
    let included = row.change() != RowChange::Excluded;
    let label = texts.get(if included {
        EntityText::Replace
    } else {
        EntityText::Restore
    });
    let mark = texts.format(EntityText::Include, &[("port", row.port().into())]);
    let hide = hide_text(session, row);
    let command = hide.map(|action| texts.get(action));
    let depth = u16::try_from(row.depth()).unwrap_or(u16::MAX);
    ui.add_space(f32::from(depth) * ui.spacing().indent);
    let check = if included { Check::On } else { Check::Off };
    let toggled = toggle::checkbox_cell(ui, check, &mark);
    ui.add(Label::new(row.port()).extend());
    let mut targets = Row::new(ui.make_persistent_id("port"), &label);
    let branch;
    if row.has_children() {
        let open = !session.is_collapsed(row.path());
        let key = if open {
            EntityText::CollapsePort
        } else {
            EntityText::ExpandPort
        };
        branch = texts.format(key, &[("name", row.port().into())]);
        targets = targets.branch(&branch, open);
    }
    if let Some(command) = &command {
        targets = targets.action(command);
    }
    let event = targets
        .show(ui, false)
        .or_else(|| toggled.then_some(RowEvent::Mark(!included)))?;
    let path = row.path().to_owned();
    Some(match event {
        RowEvent::Expand(_) => Action::Toggle(path),
        RowEvent::Select if included => Action::Replace(path),
        RowEvent::Select => Action::Include(path, true),
        RowEvent::Mark(checked) => Action::Include(path, checked),
        RowEvent::Action => Action::Hidden(path, hide == Some(EntityText::Hide)),
    })
}

fn statuses((texts, session): (&Texts, &LoadoutSession), row: &LoadoutRow) -> Vec<(String, Tone)> {
    let own = own_status(
        row.change(),
        row.is_docked(),
        row.entity().is_none() && !row.has_children(),
    );
    let hidden = session.assembly().is_hidden(row.path());
    status_kinds(row.unresolved().is_some(), hidden, row.change(), own)
        .into_iter()
        .map(|(text, tone)| (texts.get(text), tone))
        .collect()
}

fn hide_text(session: &LoadoutSession, row: &LoadoutRow) -> Option<EntityText> {
    if row.entity().is_none() || row.change() == RowChange::Excluded {
        return None;
    }
    Some(if session.assembly().is_hidden(row.path()) {
        EntityText::Show
    } else {
        EntityText::Hide
    })
}
