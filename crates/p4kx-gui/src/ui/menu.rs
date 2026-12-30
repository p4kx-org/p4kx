// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Id, Ui};
use flieder_egui::design::{Message, Viewport};
use flieder_egui::navigation::{Bar, Event, Item, MenuSpace};

use super::{Dialog, Requests, shortcuts};
use crate::texts::language_name;
use crate::theme::desktop::{BRAND_PADDING_RIGHT, HEADER_HEIGHT};
use crate::theme::ink;
use crate::theme::tokens::TOUCH_TARGET;
use crate::widgets::indicator::brand;
use crate::{
    AboutText, ArchiveKeyText, AssemblyExportText, BasetoolText, CatalogText, ExtractionScope,
    ExtractionText, FolderConversionText, KeyReason, Language, Model, ModelExportText,
    RecordExportText, RecordLanguageText, RecordTextChoice, Text, Texts,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Command {
    Archive,
    Export,
    RecordTexts,
    Language,
    Help,
    Recent,
    Open,
    DataForge,
    AddFolder,
    AddArchive,
    Convert,
    Reopen(Id),
    Reload,
    Extract,
    ArchiveKey,
    Record,
    Model,
    Interior,
    Catalog,
    Full,
    Diagnostic,
    Basetool,
    Appearance,
    About,
    Licence,
    Update,
    Translate(Language),
    RecordLanguage(&'static str),
    NoRecent,
    Unavailable,
}

pub(super) fn height(ui: &Ui) -> f32 {
    let mut height = HEADER_HEIGHT + (ink::target(TOUCH_TARGET) - TOUCH_TARGET);
    if Viewport::from_width(ui.ctx().content_rect().width()) == Viewport::Compact {
        height += ui.spacing().scroll.allocated_width();
    }
    height
}

pub(super) fn show(
    ui: &mut Ui,
    model: &mut Model,
    requests: &mut Requests,
    tabs: &crate::widgets::tab::Tabs<'_, crate::WorkTab>,
) {
    let title = model.texts().get(Text::AppTitle);
    let id = ui.make_persistent_id("application-menu");
    let header = ui.horizontal_centered(|ui| {
        brand(ui, &title);
        ui.add_space(BRAND_PADDING_RIGHT);
        let command = draw(ui, id, &title, model);
        super::work_tabs::header(ui, model, tabs);
        command
    });
    let focus = id.with("opener");
    let action = header.inner;
    if matches!(action, Some(Command::Appearance | Command::Licence))
        && let Some(target) = ui.memory(egui::Memory::focused)
    {
        ui.data_mut(|d| d.insert_temp(focus, target));
    }
    let opener = ui
        .data(|d| d.get_temp::<Id>(focus))
        .and_then(|id| ui.ctx().read_response(id))
        .unwrap_or(header.response);
    let licence = model.texts().get(Text::FontLicence);
    let open = model.licence_shown() || action == Some(Command::Licence);
    super::licence::show(ui, &opener, model, open, &licence);
    if let Some(command) = action {
        apply(ui, model, requests, command, opener.id);
    }
}

fn headings(texts: &Texts) -> [String; 5] {
    [
        Text::MenuArchive,
        RecordExportText::Menu.into(),
        RecordLanguageText::Menu.into(),
        Text::MenuLanguage,
        Text::MenuHelp,
    ]
    .map(|key| texts.get(key))
}

fn draw(ui: &mut Ui, id: Id, title: &str, model: &Model) -> Option<Command> {
    let texts = model.texts();
    let paths: Vec<_> = model
        .recent()
        .iter()
        .map(|p| (Id::unique(p), crate::shown_line::path(p)))
        .collect();
    let none = texts.get(Text::RecentNone);
    let mut recent: Vec<_> = paths
        .iter()
        .map(|(key, name)| Item::command(Command::Reopen(*key), name))
        .collect();
    if recent.is_empty() {
        recent.push(Item::command(Command::NoRecent, &none).disabled());
    }

    let labels = Labels::new(ui, texts);
    let archive = labels.archive(model, &recent);
    let export = labels.exports(model);
    let names = Language::ALL.map(|language| (language, texts.get(Text::LanguageName(language))));
    let languages = names
        .each_ref()
        .map(|(l, name)| Item::radio(Command::Translate(*l), name, *l == texts.language()));
    let record_names = record_options(model);
    let records = record_items(model, &record_names);
    let about = texts.get(AboutText::Title);
    let licence = texts.get(Text::FontLicence);
    let update = texts.get(Text::UpdateCheck);
    let help = [
        Item::command(Command::Appearance, texts.shared(Message::Mode)),
        Item::command(Command::About, &about),
        Item::command(Command::Licence, &licence),
        Item::check(Command::Update, &update, model.update_check()).group_start(),
    ];
    let headings = headings(texts);
    let record = Item::submenu(Command::RecordTexts, &headings[2], &records);
    let items = [
        Item::submenu(Command::Archive, &headings[0], &archive),
        Item::submenu(Command::Export, &headings[1], &export),
        if model.record_text_languages().is_empty() {
            record.disabled_with_tooltip(&labels.need_languages)
        } else {
            record
        },
        Item::submenu(Command::Language, &headings[3], &languages),
        Item::submenu(Command::Help, &headings[4], &help),
    ];
    let bar =
        Bar::new(id, title, &items).reason_actions(&headings[4], texts.shared(Message::Close));
    let space = MenuSpace {
        available: ui.available_size(),
        fixed_height: 0.0,
        content_height: ui.spacing().interact_size.y,
    };
    if let Some(Event::Activate(key)) = bar.responsive_menu_bar(ui, space) {
        if matches!(key, Command::Appearance | Command::Licence) {
            bar.focus_item(ui, Command::Help);
        }
        return Some(key);
    }
    None
}

struct Labels {
    archive: [String; 9],
    export: [String; 7],
    reload: String,
    extract: String,
    need_languages: String,
    busy: String,
    need_archive: String,
    need_selection: String,
}

impl Labels {
    fn new(ui: &Ui, texts: &Texts) -> Self {
        Self {
            archive: [
                Text::ActionOpen,
                Text::ActionOpenDataForge,
                Text::ActionAddFolder,
                Text::ActionAddArchive,
                FolderConversionText::Action.into(),
                Text::MenuRecent,
                Text::ActionReload,
                ExtractionText::ActionSelected.into(),
                ArchiveKeyText::Menu.into(),
            ]
            .map(|key| texts.get(key)),
            export: [
                Text::from(RecordExportText::Action),
                ModelExportText::Action.into(),
                AssemblyExportText::ActionInterior.into(),
                CatalogText::Action.into(),
                CatalogText::FullAction.into(),
                CatalogText::DiagnosticAction.into(),
                BasetoolText::Action.into(),
            ]
            .map(|key| texts.get(key)),
            reload: texts.get(Text::ShortcutReload),
            extract: shortcuts::command_hint(ui, shortcuts::EXTRACT_SELECTED, || {
                texts.get(Text::ShortcutExtractSelected)
            }),
            need_languages: texts.get(Text::MenuNeedLanguages),
            busy: texts.get(Text::MenuBusy),
            need_archive: texts.get(Text::MenuNeedArchive),
            need_selection: texts.get(Text::MenuNeedSelection),
        }
    }

    fn archive<'a>(
        &'a self,
        model: &Model,
        recent: &'a [Item<'a, Command>],
    ) -> [Item<'a, Command>; 9] {
        let [
            open,
            forge,
            folder,
            add,
            convert,
            list,
            reload,
            extract,
            key,
        ] = &self.archive;
        let convert = Item::command(Command::Convert, convert);
        let reload = Item::command(Command::Reload, reload)
            .shortcut(&self.reload)
            .group_start();
        let extract = Item::command(Command::Extract, extract).shortcut(&self.extract);
        [
            Item::command(Command::Open, open),
            Item::command(Command::DataForge, forge),
            Item::command(Command::AddFolder, folder),
            Item::command(Command::AddArchive, add),
            if model.folder_conversion_available() {
                convert
            } else {
                convert.disabled_with_tooltip(&self.busy)
            },
            Item::submenu(Command::Recent, list, recent),
            if shortcuts::reload_enabled(model) {
                reload
            } else {
                reload.disabled_with_tooltip(&self.need_archive)
            },
            if shortcuts::extract_selected_enabled(model) {
                extract
            } else {
                extract.disabled_with_tooltip(&self.need_selection)
            },
            Item::command(Command::ArchiveKey, key).group_start(),
        ]
    }
    fn exports(&self, model: &Model) -> [Item<'_, Command>; 7] {
        let [record, scene, interior, catalog, full, diagnostic, basetool] = &self.export;
        let available = model.catalog_available();
        [
            (Command::Record, record, model.record_export_available()),
            (Command::Model, scene, model.model_export_available()),
            (
                Command::Interior,
                interior,
                model.interior_export_available(),
            ),
            (Command::Catalog, catalog, available),
            (Command::Full, full, available),
            (Command::Diagnostic, diagnostic, available),
            (Command::Basetool, basetool, available),
        ]
        .map(|(key, name, enabled)| {
            let entry = Item::command(key, name);
            let entry = if key == Command::Catalog {
                entry.group_start()
            } else {
                entry
            };
            if enabled {
                entry
            } else if matches!(key, Command::Model | Command::Interior) {
                entry.disabled_with_tooltip(&self.need_selection)
            } else {
                entry.disabled_with_tooltip(&self.need_archive)
            }
        })
    }
}

fn record_options(model: &Model) -> Vec<(Command, String)> {
    let texts = model.texts();
    let mut options = vec![(
        Command::RecordLanguage(RecordTextChoice::KeysOnly.code()),
        texts.get(RecordLanguageText::KeysOnly),
    )];
    for &language in model.record_text_languages() {
        options.push((
            Command::RecordLanguage(language.code()),
            language_name(texts, language),
        ));
    }
    if let Some(language) = model.record_text_unavailable() {
        let args = [("language", language_name(texts, language).into())];
        options.push((
            Command::Unavailable,
            texts.format(RecordLanguageText::Unavailable, &args),
        ));
    }
    options
}

fn record_items<'a>(model: &Model, options: &'a [(Command, String)]) -> Vec<Item<'a, Command>> {
    let current = if model.record_text_choice() == Some(RecordTextChoice::KeysOnly) {
        Some(RecordTextChoice::KeysOnly)
    } else {
        model.record_text_language().map(RecordTextChoice::Language)
    };
    let active = current.map(|choice| Command::RecordLanguage(choice.code()));
    options
        .iter()
        .map(|(key, label)| {
            if *key == Command::Unavailable {
                Item::command(*key, label).disabled().group_start()
            } else {
                Item::radio(*key, label, Some(*key) == active)
            }
        })
        .collect()
}

fn apply(ui: &Ui, model: &mut Model, requests: &mut Requests, command: Command, opener: Id) {
    match command {
        Command::Open => requests.dialog = Some(Dialog::OpenArchive),
        Command::DataForge => requests.dialog = Some(Dialog::OpenDataForge),
        Command::AddFolder => requests.dialog = Some(Dialog::AddFolder),
        Command::AddArchive => requests.dialog = Some(Dialog::AddArchive),
        Command::Convert => requests.dialog = Some(Dialog::ConversionInput),
        Command::Reopen(id) => {
            if let Some(path) = model.recent().iter().find(|p| Id::unique(p) == id).cloned() {
                super::open(ui, model, path);
            }
        }
        Command::Reload => {
            let ctx = ui.ctx().clone();
            model.reload(move || ctx.request_repaint());
        }
        Command::Extract => model.begin_extraction(ExtractionScope::Selected),
        Command::ArchiveKey => model.open_key_dialog(KeyReason::Menu),
        Command::Record => model.begin_record_export(),
        Command::Model => model.begin_model_export(),
        Command::Interior => model.begin_interior_export(),
        Command::Catalog => requests.dialog = Some(Dialog::CatalogFile),
        Command::Full => requests.dialog = Some(Dialog::FullCatalogFile),
        Command::Diagnostic => requests.dialog = Some(Dialog::DiagnosticCatalogFile),
        Command::Basetool => requests.dialog = Some(Dialog::BasetoolCatalogFile),
        Command::Appearance => super::appearance::open(ui, model, opener),
        Command::About => model.set_about_shown(true),
        Command::Update => switch_update_check(ui, model, requests, !model.update_check()),
        Command::Translate(language) => {
            if language != model.texts().language() {
                model.set_language(language);
                requests.language_changed = true;
            }
        }
        Command::RecordLanguage(code) => {
            choose_record_texts(model, requests, RecordTextChoice::from_code(code));
        }
        Command::Archive
        | Command::Export
        | Command::RecordTexts
        | Command::Language
        | Command::Help
        | Command::Recent
        | Command::Licence
        | Command::Unavailable
        | Command::NoRecent => {}
    }
}

fn switch_update_check(ui: &Ui, model: &mut Model, requests: &mut Requests, enabled: bool) {
    let ctx = ui.ctx().clone();
    model.switch_update_check(enabled, move || ctx.request_repaint());
    requests.settings_changed = true;
}

fn choose_record_texts(
    model: &mut Model,
    requests: &mut Requests,
    choice: Option<RecordTextChoice>,
) {
    if choice.is_some() {
        model.set_record_text_choice(choice);
        requests.settings_changed = true;
    }
}
