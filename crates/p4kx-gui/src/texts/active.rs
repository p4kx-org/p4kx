// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{Text, bundle_format, catalogue};
use crate::Language;
use flieder_egui::i18n::FluentValue;

/// The active language for the shared, immutable desktop catalogues.
#[derive(Debug)]
pub struct Texts {
    language: Language,
}

impl Texts {
    /// Selects the initial language.
    #[must_use]
    pub const fn new(language: Language) -> Self {
        Self { language }
    }

    /// Returns the current language.
    #[must_use]
    pub const fn language(&self) -> Language {
        self.language
    }

    /// Makes `language` current.
    pub const fn set_language(&mut self, language: Language) {
        self.language = language;
    }

    pub(crate) fn shared(&self, key: flieder_egui::design::Message) -> &'static str {
        match catalogue(self.language) {
            Ok(messages) => messages.label(key),
            Err(error) => {
                log::error!("Invalid language catalogue: {error}");
                key.resolve(self.language.tag(), None)
            }
        }
    }

    /// Returns `text` without arguments in the current language.
    #[must_use]
    pub fn get(&self, text: impl Into<Text>) -> String {
        self.format(text, &[])
    }

    /// Returns `text` in the current language with the named `args`; a missing message yields
    /// its id.
    #[must_use]
    pub fn format(&self, text: impl Into<Text>, args: &[(&str, FluentValue<'_>)]) -> String {
        bundle_format::format_in(self.language, text.into(), args)
    }
}
