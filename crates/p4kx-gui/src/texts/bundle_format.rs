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
    let options = Options {
        isolate: false,
        ..Options::default()
    };
    let path = format!("locales/{}/p4kx-gui.ftl", language.tag());
    Catalogue::loader(language.tag(), options)
        .and_then(|loader| loader.source(path, source)?.finish())
        .inspect_err(|error| log::error!("Invalid {} catalogue: {error}", language.tag()))
}

pub(super) fn format_in(
    language: Language,
    text: Text,
    args: &[(&str, FluentValue<'_>)],
) -> String {
    let id = text.id();
    let Ok(messages) = catalogue(language) else {
        return id.to_owned();
    };
    let mut values = FluentArgs::new();
    for (name, value) in args {
        values.set(*name, value.clone());
    }
    match messages.format(id, Some(&values)) {
        Ok(value) => value.into_owned(),
        Err(error) => {
            log::error!("Failed to format {id} in {language:?}: {error}");
            id.to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use flieder_egui::i18n::Error;

    use crate::Language;

    fn rejection(language: Language, source: &str) -> Error {
        let Err(Error::Source { path, line, cause }) = super::load(language, source) else {
            panic!("expected an error with a source location");
        };
        let expected = format!("locales/{}/p4kx-gui.ftl", language.tag());
        assert_eq!(path.to_str(), Some(expected.as_str()));
        assert_eq!(line, 2);
        *cause
    }

    #[test]
    fn finalisation_reports_the_original_file_line_and_cause() {
        let part = "é".repeat(3000);
        let source = format!("part = {part}\nfull = {{ part }}{{ part }}{{ part }}");
        for language in Language::ALL {
            let cycle = rejection(language, "valid = OK\nloop = { loop }");
            assert!(matches!(cycle, Error::ReferenceCycle { id } if id == "loop"));
            let oversized = rejection(language, &source);
            assert!(matches!(oversized, Error::ExpansionLimit { id, bytes }
                if id == "full" && bytes > 16 * 1024));
        }
    }
}
