// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::{Serialize, Serializer};
use thiserror::Error;

use crate::{
    FieldOrigins, FieldOriginsError, FieldPath, FieldPathError, Language, LocalizationLoadError,
    LocalizationScope, LocalizationSet, Lookup, ProvenanceMode, SourceEvidenceError,
    SourceInventory, SourceUseRole, SourceUses, TextSet, decode_line_breaks,
};

/// Failure to associate a localized value with the consulted original language inputs.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum LocalizationLookupError {
    /// The requested language was not loaded.
    #[error("the localization set has no entry for {0}")]
    MissingLanguage(Language),
    /// A decoded value has no corresponding range in its original Entry.
    #[error("localized datum does not belong to its original Entry")]
    ForeignText,
    /// A decoded offset exceeds the supported coordinate range.
    #[error(transparent)]
    Offset(#[from] std::num::TryFromIntError),
    /// The physical input or its use could not be registered.
    #[error(transparent)]
    Source(#[from] SourceEvidenceError),
    /// A result path could not be represented.
    #[error(transparent)]
    Path(#[from] FieldPathError),
    /// A result field could not be bound to its origin.
    #[error(transparent)]
    Fields(#[from] FieldOriginsError),
}

/// A reusable text index bound to its original language Entries.
#[derive(Debug)]
pub struct LocalizationLookupIndex<'entry> {
    set: &'entry LocalizationSet,
    texts: TextSet<'entry>,
}

impl LocalizationSet {
    /// Indexes each loaded language once for repeated lookups with game-data markers.
    ///
    /// # Errors
    /// Returns the original indexing error for a language that cannot be parsed.
    pub fn lookup_index(&self) -> Result<LocalizationLookupIndex<'_>, LocalizationLoadError> {
        Ok(LocalizationLookupIndex {
            set: self,
            texts: self.index()?,
        })
    }
}

impl<'entry> LocalizationLookupIndex<'entry> {
    /// Borrows the indexed languages for key discovery and parse notes.
    #[must_use]
    pub const fn texts(&self) -> &TextSet<'entry> {
        &self.texts
    }

    /// Resolves a key without assessing its source or completeness.
    ///
    /// # Errors
    /// Both requested languages must be loaded.
    pub fn lookup_values<'read>(
        &'read self,
        key: &'read str,
        language: Language,
        fallback: Option<Language>,
    ) -> Result<LocalizationValues<'read>, LocalizationLookupError> {
        self.entry(language)?;
        if let Some(other) = fallback {
            self.entry(other)?;
        }
        Ok(LocalizationValues {
            key,
            language,
            fallback,
            lookup: self.texts.lookup(key, language, fallback),
        })
    }

    /// Resolves one key with encryption markers for every consulted input.
    ///
    /// # Errors
    /// Both requested languages must be loaded and their evidence must be representable.
    pub fn lookup<'read>(
        &'read self,
        key: &'read str,
        language: Language,
        fallback: Option<Language>,
    ) -> Result<ObservedLocalization<'read>, LocalizationLookupError> {
        self.lookup_with_provenance_mode(key, language, fallback, ProvenanceMode::MarkersOnly)
    }

    /// Resolves one key with optional full physical evidence for this lookup alone.
    ///
    /// # Errors
    /// Both requested languages must be loaded and their evidence must be representable.
    pub fn lookup_with_provenance_mode<'read>(
        &'read self,
        key: &'read str,
        language: Language,
        fallback: Option<Language>,
        mode: ProvenanceMode,
    ) -> Result<ObservedLocalization<'read>, LocalizationLookupError> {
        let preferred = self.entry(language)?;
        let backup = fallback
            .filter(|other| *other != language)
            .map(|other| self.entry(other))
            .transpose()?;
        let lookup = self.texts.lookup(key, language, fallback);
        let uses = SourceUses::with_compact_use_refs_for(mode);
        let mut field_origins = FieldOrigins::new();
        for path in ["/key", "/language", "/fallback"] {
            field_origins.insert(FieldPath::parse(path)?, uses.origin(&[], true))?;
        }
        let mut selection = Vec::new();
        let mut complete = true;
        let mut payload = Vec::new();
        if !matches!(lookup, Lookup::Placeholder) {
            for entry in std::iter::once(preferred).chain(backup) {
                let candidate = entry.language();
                let scope = LocalizationScope::new(&uses, entry)?;
                let stored = self.texts.text(key, candidate);
                let location = scope.location(key, stored)?;
                selection.push(
                    scope
                        .scope()
                        .at(location.clone(), SourceUseRole::Selector)?,
                );
                complete &= scope.is_complete();
                if let Lookup::Found {
                    text,
                    language: winner,
                } = lookup
                    && winner == candidate
                {
                    payload = scope.text_uses(location, text)?;
                    break;
                }
            }
        }
        let selected = uses.origin(&selection, complete);
        field_origins.insert(FieldPath::parse("/status")?, selected.clone())?;
        field_origins.insert(FieldPath::parse("/text_language")?, selected)?;
        selection.append(&mut payload);
        field_origins.insert(
            FieldPath::parse("/text")?,
            uses.origin(&selection, complete),
        )?;
        Ok(ObservedLocalization {
            key,
            language,
            fallback,
            lookup,
            field_origins,
            inventory: uses.freeze()?,
        })
    }

    fn entry(
        &self,
        language: Language,
    ) -> Result<&crate::LocalizationEntry, LocalizationLookupError> {
        self.set
            .entry(language)
            .ok_or(LocalizationLookupError::MissingLanguage(language))
    }
}

/// One localized key, serialized in the same shape as `loc get --json`.
#[derive(Debug)]
#[non_exhaustive]
pub struct ObservedLocalization<'read> {
    /// Original caller spelling, including any leading at sign.
    pub key: &'read str,
    /// Preferred language.
    pub language: Language,
    /// Requested fallback language.
    pub fallback: Option<Language>,
    /// Original lookup result with line breaks still escaped in the stored text.
    pub lookup: Lookup<'read>,
    /// Markers for the serialized fields, including selectors consulted before a fallback.
    pub field_origins: FieldOrigins,
    /// Optional physical evidence retained only in full mode.
    pub inventory: SourceInventory,
}

/// A localized value without a source or completeness assessment.
#[derive(Debug)]
#[non_exhaustive]
pub struct LocalizationValues<'read> {
    key: &'read str,
    language: Language,
    fallback: Option<Language>,
    /// Original lookup result with stored line breaks.
    pub lookup: Lookup<'read>,
}

impl Serialize for ObservedLocalization<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        LocalizationValues {
            key: self.key,
            language: self.language,
            fallback: self.fallback,
            lookup: self.lookup,
        }
        .write(serializer, Some(self))
    }
}

impl Serialize for LocalizationValues<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.write(serializer, None)
    }
}

impl LocalizationValues<'_> {
    fn write<S: Serializer>(
        &self,
        serializer: S,
        observed: Option<&ObservedLocalization<'_>>,
    ) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Output<'a> {
            key: &'a str,
            language: &'static str,
            fallback: Option<&'static str>,
            status: &'static str,
            text_language: Option<&'static str>,
            text: Option<std::borrow::Cow<'a, str>>,
            #[serde(rename = "fieldOrigins", skip_serializing_if = "Option::is_none")]
            field_origins: Option<&'a FieldOrigins>,
            #[serde(skip_serializing_if = "Option::is_none")]
            evidence: Option<crate::EvidenceStatus>,
            #[serde(skip_serializing_if = "Option::is_none")]
            provenance: Option<&'a SourceInventory>,
        }
        let status = match self.lookup {
            Lookup::Found { language, .. } if language == self.language => "found",
            Lookup::Found { .. } => "fallback",
            Lookup::Placeholder => "placeholder",
            _ => "missing",
        };
        Output {
            key: self.key,
            language: self.language.code(),
            fallback: self.fallback.map(Language::code),
            status,
            text_language: self.lookup.language().map(Language::code),
            text: self.lookup.text().map(decode_line_breaks),
            field_origins: observed.map(|value| &value.field_origins),
            evidence: observed
                .is_none()
                .then_some(crate::EvidenceStatus::Unassessed),
            provenance: observed
                .map(|value| &value.inventory)
                .filter(|inventory| inventory.provenance_mode() == ProvenanceMode::Full),
        }
        .serialize(serializer)
    }
}
