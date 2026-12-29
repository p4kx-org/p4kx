// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::LazyLock;

use flieder_egui::i18n::{Catalogue, Error, FluentArgs, FluentValue, Options};

use super::{BRITISH_ENGLISH, GERMAN, Text};
use crate::Language;

pub(crate) fn catalogue(language: Language) -> Result<&'static Catalogue, &'static Error> {
    static DE: LazyLock<Result<Catalogue, Error>> =
        LazyLock::new(|| load(Language::German, GERMAN));
    static EN: LazyLock<Result<Catalogue, Error>> =
        LazyLock::new(|| load(Language::BritishEnglish, BRITISH_ENGLISH));
    match language {
        Language::German => DE.as_ref(),
        Language::BritishEnglish => EN.as_ref(),
    }
}

fn load(language: Language, source: &str) -> Result<Catalogue, Error> {
    Catalogue::try_new_with_options(
        language.tag(),
        [source],
        Options {
            isolate: false,
            ..Options::default()
        },
    )
}

pub(super) fn format_in(
    language: Language,
    text: Text,
    args: &[(&str, FluentValue<'_>)],
) -> String {
    let mut values = FluentArgs::new();
    for (name, value) in args {
        values.set(*name, value.clone());
    }
    let id = text.id();
    match catalogue(language) {
        Ok(messages) => match messages.format(id, Some(&values)) {
            Ok(value) => return value.into_owned(),
            Err(error) => log::error!("Failed to format {id} in {language:?}: {error}"),
        },
        Err(error) => log::error!("Invalid {language:?} catalogue: {error}"),
    }
    id.to_owned()
}
