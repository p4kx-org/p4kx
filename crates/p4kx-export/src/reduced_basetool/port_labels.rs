// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{CancelToken, Language, SourceEncryption, SourceValueState};

use super::super::ReducedError;
use super::super::cell::{self, Cell};
use super::super::plan;
use super::{Forms, SelectedTexts, TextRow};
use crate::catalog_projection;
use crate::catalog_queries::ParsedCatalogQueries;
use crate::catalog_query_session;
use crate::contract_loadout::LoadoutPort;
use crate::texts::{TextSources, Texts};

/// Retains one selector marker per authored key across short-lived Loadout owners.
#[derive(Default)]
pub(in crate::reduced_basetool) struct PortLabels {
    keys: BTreeMap<String, Option<bool>>,
}

impl PortLabels {
    pub(in crate::reduced_basetool) fn observe(&mut self, ports: &[LoadoutPort]) {
        for port in ports {
            if let Some(key) = port.display_name_key() {
                let marker = port
                    .source_display_name_key()
                    .origin()
                    .contains_encrypted_source();
                if let Some(existing) = self.keys.get_mut(key) {
                    *existing = cell::merge_encryption(*existing, marker);
                } else {
                    self.keys.insert(key.to_owned(), marker);
                }
            }
            self.observe(port.ports());
        }
    }

    pub(in crate::reduced_basetool) fn publish(
        self,
        parsed: &ParsedCatalogQueries<'_>,
        selected: &mut SelectedTexts,
        cancel: Option<&CancelToken>,
    ) -> Result<(), ReducedError> {
        if self.keys.is_empty() {
            return Ok(());
        }
        parsed.project_fallible(cancel, |archive, _, _| {
            let sources = TextSources::read_languages(archive, parsed.languages())?;
            catalog_query_session::checkpoint(cancel)?;
            let texts = Texts::parse(&sources)?;
            let locales = plan::LOCALES.map(|language| {
                let entry = texts.source_entry(language)?;
                let marker = entry.origin().and_then(|origin| match origin.encryption() {
                    SourceEncryption::Encrypted => Some(true),
                    SourceEncryption::Unencrypted => Some(false),
                    _ => None,
                });
                Some((language, marker))
            });
            for (key, marker) in self.keys {
                catalog_query_session::checkpoint(cancel)?;
                let id = catalog_projection::game_text_identifier(&key);
                let mut translations = BTreeMap::new();
                let mut combined = marker;
                for &(language, locale) in locales.iter().flatten() {
                    combined = cell::merge_encryption(combined, locale);
                    let form_marker = cell::merge_encryption(marker, locale);
                    let label = forms(&texts, language, &key, form_marker);
                    translations.insert(language.code().to_owned(), label);
                }
                let row = TextRow {
                    id: field(Some(id.clone()), marker),
                    key: field(Some(key), marker),
                    translations: field(Some(translations), combined),
                };
                super::add_row(&mut selected.game_texts, id, row)?;
            }
            Ok(())
        })
    }
}

fn forms(texts: &Texts<'_>, language: Language, key: &str, marker: Option<bool>) -> Forms {
    let (source, display) = texts
        .lookup_forms(language, key)
        .map(|form| (form.source.to_owned(), form.display.into_owned()))
        .unzip();
    Forms {
        source_text: field(source, marker),
        display_text: field(display, marker),
    }
}

const fn field<T>(value: Option<T>, contains_encrypted_source: Option<bool>) -> Cell<T> {
    Cell {
        state: if value.is_some() {
            SourceValueState::Present
        } else {
            SourceValueState::Absent
        },
        value,
        contains_encrypted_source,
    }
}

#[cfg(test)]
mod tests {
    use p4kx_extraction::{ProvenanceMode, SourceUses, SourceValue};

    use super::{LoadoutPort, PortLabels};

    #[test]
    fn nested_label_is_referenced_below_unnamed_and_placeholder_ports() {
        let sources = SourceUses::with_provenance_mode(ProvenanceMode::MarkersOnly);
        let text = |value: &str| sources.value(SourceValue::Present(value.to_owned()), &[], false);
        let mut outer = LoadoutPort::named(text("outer"));
        let mut middle = LoadoutPort::named(text("middle"));
        middle.display_name_key = text("@LOC_EMPTY");
        let mut inner = LoadoutPort::named(text("inner"));
        inner.display_name_key = text("@nested_only");
        middle.ports.push(inner);
        outer.ports.push(middle);
        let mut labels = PortLabels::default();
        labels.observe(&[outer]);
        assert_eq!(labels.keys.len(), 1);
        assert_eq!(labels.keys.get("@nested_only"), Some(&None));
    }
}
