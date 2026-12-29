// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use crate::{Model, Text, WorkTab};
use egui::Ui;

fn channels(model: &Model) -> Option<(&str, bool)> {
    if model.work_tab() == WorkTab::Comparison {
        return model
            .comparison()
            .test_channels()
            .map(|channels| (channels.names(), channels.several()));
    }
    if model.opening_path().is_some() {
        return None;
    }
    let kind = model.browser()?.archive_index().channel();
    kind.name()
        .filter(|_| kind.is_test_build())
        .map(|name| (name, false))
}

fn notice_text(ui: &Ui, model: &Model, channel: &str, several: bool) -> Arc<str> {
    let id = ui.scope_id().with((
        "archive-test-build",
        model.texts().language(),
        channel,
        several,
    ));
    if let Some(cached) = ui.data(|data| data.get_temp::<Arc<str>>(id)) {
        return cached;
    }
    let kind = if several { "other" } else { "one" };
    let mut text = model.texts().format(
        Text::ArchiveTestBuild,
        &[("channel", channel.into()), ("kind", kind.into())],
    );
    if channel.split(", ").any(|name| name == "EPTU") {
        text.push(' ');
        text.push_str(&model.texts().get(Text::ArchiveTestBuildNda));
    }
    let text: Arc<str> = text.into();
    ui.data_mut(|data| data.insert_temp(id, Arc::clone(&text)));
    text
}

/// Shows the warning notice that the open Archive belongs to a Channel that carries Star Citizen
/// test builds, whose material is confidential. It stays for as long as such an Archive is open.
pub(super) fn show(ui: &mut Ui, model: &Model) {
    let Some((channel, several)) = channels(model) else {
        return;
    };
    let notice = notice_text(ui, model, channel, several);
    super::warning_notice::show(ui, "archive-test-build", &notice, None);
}
