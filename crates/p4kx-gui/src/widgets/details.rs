// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Response, Ui};
use flieder_egui::{design::Message, dialog};

use crate::Texts;

/// Keeps the detail sheet with its opener, including the closing focus pass.
pub(crate) fn show(
    ui: &Ui,
    texts: &Texts,
    opener: &Response,
    title: &str,
    content: impl FnOnce(&mut Ui),
) {
    let key = opener.id.with("details");
    let open = opener.clicked()
        || ui
            .data(|data| data.get_temp::<bool>(key))
            .unwrap_or_default();
    let keep = dialog::preview(
        ui,
        opener,
        open,
        title,
        texts.shared(Message::Close),
        content,
    );
    if open {
        ui.data_mut(|data| data.insert_temp(key, keep));
    }
}
