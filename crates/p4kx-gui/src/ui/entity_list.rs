// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Id, Ui};
use flieder_egui::collections::{Collection, Outcome, Request, Selection, State};
use flieder_egui::feedback::{Property, PropertyEvent};
use flieder_egui::i18n::FluentValue;
use flieder_egui::navigation::{Bar, ContextMenuOutcome, Event, Item, close_context_menu};
use p4kx_extraction::Guid;

use crate::{DataForgeText, EntityList, EntityRole, EntityRow, EntityText, Text, Texts, format};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Select(usize),
    Toggle(usize),
}

/// Only loaded catalogue entries have a position in the filtered picker.
#[derive(Clone)]
struct Picker {
    revision: u64,
    positions: Vec<Option<usize>>,
    tree: State<u32>,
    menu: Option<u32>,
    details: Option<u32>,
}

impl Picker {
    fn new() -> Self {
        Self {
            revision: 0,
            positions: Vec::new(),
            tree: State::new(Selection::Single),
            menu: None,
            details: None,
        }
    }

    fn sync(&mut self, list: &EntityList) -> Result<(), flieder_egui::collections::DataError> {
        if self.revision == list.revision() {
            return Ok(());
        }
        self.menu = None;
        self.details = None;
        self.positions.clear();
        self.positions
            .resize(list.catalogue().entries().len(), None);
        for (index, (entry, role)) in list.visible().enumerate() {
            if let Some(slot) = self.positions.get_mut(entry as usize) {
                *slot = Some(index);
            }
            if let EntityRole::Base { expanded, .. } = role {
                self.tree.set_expanded(entry, expanded);
            }
        }
        self.tree
            .set_loaded_tree(list.visible().map(|(entry, role)| {
                (
                    entry,
                    usize::from(role == EntityRole::Variant),
                    matches!(role, EntityRole::Base { .. }),
                )
            }))?;
        self.revision = list.revision();
        Ok(())
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        id: Id,
        texts: &Texts,
        list: &EntityList,
        selected: Option<Guid>,
    ) -> Outcome<u32> {
        let row = |key: u32| {
            self.positions
                .get(key as usize)
                .copied()
                .flatten()
                .and_then(|at| list.row(at))
        };
        Collection::tree(id, &texts.get(EntityText::Tab))
            .with_menu()
            .show_external(
                ui,
                &mut self.tree,
                |key| row(key).is_some_and(|item| Some(item.entity().guid()) == selected),
                |key, _| row(key).map_or_else(String::new, |item| row_label(texts, &item)),
            )
    }

    fn position(&self, key: u32) -> Option<usize> {
        self.positions.get(key as usize).copied().flatten()
    }

    fn command(&self, list: &EntityList, result: &Outcome<u32>) -> Option<Action> {
        if let Some(key) = self.tree.current()
            && let Some(index) = self.position(key)
            && let Some(row) = list.row(index)
            && let EntityRole::Base { expanded, .. } = row.role()
            && self.tree.is_expanded(key) != expanded
        {
            return Some(Action::Toggle(index));
        }
        let key = result.opened.or_else(|| {
            result.requests.iter().find_map(|request| match request {
                Request::Choose(key) => Some(*key),
                _ => None,
            })
        })?;
        self.position(key).map(Action::Select)
    }

    fn context(
        &mut self,
        ui: &Ui,
        id: Id,
        texts: &Texts,
        list: &EntityList,
        result: &Outcome<u32>,
    ) -> Option<Action> {
        if let Some(request) = result.menu {
            self.menu = Some(request.key);
        }
        let key = self.menu?;
        let index = self.position(key)?;
        let row = list.row(index)?;
        let name = row.entity().class_name();
        let path = texts.get(DataForgeText::ColumnRecordPath);
        let mut items = vec![Item::command(false, &path)];
        let label;
        if let EntityRole::Base { expanded, .. } = row.role() {
            let action = if expanded {
                EntityText::HideVariants
            } else {
                EntityText::ShowVariants
            };
            label = texts.format(action, &[("name", name.into())]);
            items.push(Item::command(true, &label));
        }
        let menu = Bar::new(id, name, &items)
            .without_pointer_preselection()
            .context_menu_for(ui, &result.response, result.menu.map(|m| m.place));
        if menu != ContextMenuOutcome::Open {
            self.menu = None;
        }
        match menu {
            ContextMenuOutcome::Chosen(Event::Activate(true)) => {
                return Some(Action::Toggle(index));
            }
            ContextMenuOutcome::Chosen(Event::Activate(false)) => self.details = Some(key),
            _ => {}
        }
        None
    }

    fn path(
        &mut self,
        ui: &Ui,
        texts: &Texts,
        list: &EntityList,
        result: &Outcome<u32>,
    ) -> Option<Action> {
        let item = self
            .details
            .and_then(|key| self.position(key))
            .and_then(|index| list.get(index));
        let title = item.map_or("", p4kx_assembly::EntitySummary::class_name);
        let mut follow = false;
        let open = flieder_egui::dialog::preview(
            ui,
            &result.response,
            item.is_some(),
            title,
            texts.shared(flieder_egui::design::Message::Close),
            |ui| {
                if let Some(entity) = item {
                    let path = crate::shown_line::full_text(entity.record_path());
                    let select = texts.format(Text::SelectEntry, &[("name", title.into())]);
                    let label = texts.get(DataForgeText::ColumnRecordPath);
                    let copy = texts.get(Text::PreviewCopy);
                    let field = Property::new(
                        ui.make_persistent_id("record-path"),
                        &label,
                        Some(&path),
                        "",
                    )
                    .copy(&copy, &path)
                    .link(&select);
                    match field.show(ui) {
                        Some(PropertyEvent::Copy(value)) => {
                            super::status::copy(ui, value.to_owned());
                        }
                        Some(PropertyEvent::Follow) => follow = true,
                        Some(PropertyEvent::Source) | None => {}
                    }
                }
            },
        );
        let action = self
            .details
            .filter(|_| follow)
            .and_then(|key| self.position(key))
            .map(Action::Select);
        if !open || follow {
            self.details = None;
        }
        action
    }
}

pub(super) fn show(
    ui: &mut Ui,
    texts: &Texts,
    list: &EntityList,
    selected: Option<Guid>,
) -> Option<Action> {
    let id = ui.make_persistent_id("entities-rows");
    let menu = id.with("menu");
    let mut picker = ui
        .data_mut(|data| data.remove_temp::<Option<Picker>>(id).flatten())
        .unwrap_or_else(Picker::new);
    if picker.menu.is_some() && picker.revision != list.revision() {
        close_context_menu(ui, menu);
    }
    picker
        .sync(list)
        .inspect_err(|error| log::error!("{error}"))
        .ok()?;
    let result = picker.draw(ui, id, texts, list, selected);
    let command = picker
        .context(ui, menu, texts, list, &result)
        .or_else(|| picker.command(list, &result));
    let command = picker.path(ui, texts, list, &result).or(command);
    ui.data_mut(|data| data.insert_temp(id, Some(picker)));
    command
}

fn row_label(texts: &Texts, row: &EntityRow<'_>) -> String {
    let name = row.entity().class_name();
    match row.role() {
        EntityRole::Single => name.to_owned(),
        EntityRole::Base { variants, .. } => texts.format(
            EntityText::BaseRow,
            &[
                ("name", name.to_owned().into()),
                ("variants", count_text(texts, variants).into()),
            ],
        ),
        EntityRole::Variant => {
            texts.format(EntityText::VariantRow, &[("name", name.to_owned().into())])
        }
    }
}

fn count_text(texts: &Texts, variants: usize) -> String {
    let count = u64::try_from(variants).unwrap_or(u64::MAX);
    texts.format(
        EntityText::Variants,
        &[
            ("count", FluentValue::from(count)),
            ("number", format::number(count, texts.language()).into()),
        ],
    )
}
