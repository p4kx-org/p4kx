// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use egui::{Id, Ui};
use flieder_egui::collections::{Collection, Column, Outcome, Request, Selection, State};
use flieder_egui::navigation::{Bar, ContextMenuOutcome, Event, Item, close_context_menu};
use p4kx_settings::SavedQueries;

use crate::theme::desktop::{CHANNEL_GAP, SAVED_LIST_HEIGHT};
use crate::theme::ink;
use crate::widgets::button::{self, Kind, Size};
use crate::widgets::rows::section_header;
use crate::{QueryText, ScrollText, Texts};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SavedAction {
    Run(usize),
    Rename(usize),
    Delete(usize),
}

const SHOWN_TEXT: usize = 240;

#[derive(Clone)]
struct Queries {
    revision: u64,
    state: State<Id>,
    positions: HashMap<Id, usize>,
    menu: Option<Id>,
}

impl Queries {
    fn new(
        revision: u64,
        saved: &SavedQueries,
    ) -> Result<Self, flieder_egui::collections::DataError> {
        let mut state = State::new(Selection::Single);
        let mut positions = HashMap::with_capacity(saved.len());
        state.set_rows(saved.iter().enumerate().map(|(index, query)| {
            let key = Id::unique(query.name());
            positions.insert(key, index);
            key
        }))?;
        Ok(Self {
            revision,
            state,
            positions,
            menu: None,
        })
    }

    fn table(&mut self, ui: &mut Ui, id: Id, texts: &Texts, saved: &SavedQueries) -> Outcome<Id> {
        let label = texts.get(ScrollText::SavedQueries);
        let name = texts.get(QueryText::NameLabel);
        let query = texts.get(QueryText::Label);
        let columns = [Column::new(&name), Column::new(&query)];
        let spoken = |values: &[&str]| {
            texts.format(
                QueryText::SavedRun,
                &[("name", values.first().copied().unwrap_or_default().into())],
            )
        };
        let current = self.state.current();
        Collection::table(id, &label, &columns)
            .with_row_name(&spoken)
            .striped()
            .with_menu()
            .removable()
            .max_height(SAVED_LIST_HEIGHT)
            .show_external(
                ui,
                &mut self.state,
                |key| Some(key) == current,
                |key, column| {
                    let Some(row) = self.positions.get(&key).and_then(|index| saved.get(*index))
                    else {
                        return String::new();
                    };
                    if column == 0 {
                        return row.name().to_owned();
                    }
                    row.text()
                        .split_whitespace()
                        .flat_map(|word| [" ", word])
                        .skip(1)
                        .flat_map(str::chars)
                        .take(SHOWN_TEXT)
                        .collect()
                },
            )
    }

    fn commands(
        &mut self,
        ui: &mut Ui,
        id: Id,
        texts: &Texts,
        result: &Outcome<Id>,
    ) -> Option<SavedAction> {
        let rename = texts.get(QueryText::SavedRename);
        let delete = texts.get(QueryText::SavedDelete);
        if let Some(menu) = result.menu {
            self.menu = Some(menu.key);
        }
        if let Some(target) = self.menu.and_then(|key| self.positions.get(&key).copied()) {
            let items = [Item::command(false, &rename), Item::command(true, &delete)];
            let title = texts.get(QueryText::SavedTitle);
            let menu = Bar::new(id, &title, &items)
                .without_pointer_preselection()
                .context_menu_for(ui, &result.response, result.menu.map(|m| m.place));
            if menu != ContextMenuOutcome::Open {
                self.menu = None;
            }
            if let ContextMenuOutcome::Chosen(Event::Activate(remove)) = menu {
                return Some(if remove {
                    SavedAction::Delete(target)
                } else {
                    SavedAction::Rename(target)
                });
            }
        }
        let current = *self.positions.get(&self.state.current()?)?;
        let command = ui
            .horizontal_wrapped(|ui| {
                let edit = button::button(ui, Kind::Ghost, Size::Compact, &rename, true).clicked();
                let remove =
                    button::button(ui, Kind::QuietDanger, Size::Compact, &delete, true).clicked();
                if edit {
                    Some(SavedAction::Rename(current))
                } else if remove {
                    Some(SavedAction::Delete(current))
                } else {
                    None
                }
            })
            .inner;
        if command.is_some() || self.menu.is_some() {
            return command;
        }
        if result.requests.contains(&Request::Remove) {
            return Some(SavedAction::Delete(current));
        }
        let chosen = result.opened.or_else(|| {
            result.requests.iter().find_map(|request| match request {
                Request::Choose(key) => Some(*key),
                _ => None,
            })
        })?;
        self.positions.get(&chosen).copied().map(SavedAction::Run)
    }
}

pub(super) fn show(
    ui: &mut Ui,
    saved: &SavedQueries,
    texts: &Texts,
    revision: u64,
) -> Option<SavedAction> {
    let id = Id::unique("p4kx-saved-queries");
    let menu = id.with("menu");
    let open = section_header(ui, id, &texts.get(QueryText::SavedTitle), true);
    if !open || saved.is_empty() {
        close_context_menu(ui, menu);
        if open {
            ui.add_space(CHANNEL_GAP);
            ui.colored_label(ink::muted(), texts.get(QueryText::SavedNone));
        }
        return None;
    }
    let previous = ui.data_mut(|data| data.remove_temp::<Option<Queries>>(id).flatten());
    let mut queries = if let Some(view) = previous.filter(|view| view.revision == revision) {
        view
    } else {
        close_context_menu(ui, menu);
        Queries::new(revision, saved)
            .inspect_err(|error| log::error!("{error}"))
            .ok()?
    };
    let result = queries.table(ui, id.with("table"), texts, saved);
    let command = queries.commands(ui, menu, texts, &result);
    if matches!(
        command,
        Some(SavedAction::Rename(_) | SavedAction::Delete(_))
    ) {
        super::saved_dialog::opener(ui, result.response.id);
    }
    ui.data_mut(|data| data.insert_temp(id, Some(queries)));
    command
}
