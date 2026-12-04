// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::{
    IniEncoding, InputScope, LocalizationEntry, LocalizationLookupError, SourceInput,
    SourceLocation, SourceScope, SourceUse, SourceUseRole, SourceUses,
};

type Result<T> = std::result::Result<T, LocalizationLookupError>;

/// Physical source and decoded offsets for one indexed localization Entry.
pub struct LocalizationScope<'entry> {
    entry: &'entry LocalizationEntry,
    scope: SourceScope,
    complete: bool,
}

impl<'entry> LocalizationScope<'entry> {
    /// Borrows the original localization Entry.
    #[must_use]
    pub const fn entry(&self) -> &'entry LocalizationEntry {
        self.entry
    }

    /// Borrows the observed payload scope.
    #[must_use]
    pub const fn scope(&self) -> &SourceScope {
        &self.scope
    }

    /// Reports whether every containing Archive input is known.
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.complete
    }

    /// Registers one language payload for an observed lookup or table export.
    ///
    /// # Errors
    /// Returns the source registration error for an interrupted registry.
    pub fn new(uses: &SourceUses, entry: &'entry LocalizationEntry) -> Result<Self> {
        let origin = entry.origin();
        let input = origin.map_or(SourceInput::Unknown, SourceInput::Archive);
        Ok(Self {
            entry,
            scope: uses.observe(input, InputScope::Payload)?,
            complete: origin
                .is_some_and(|entry| entry.ancestors().all(|ancestor| ancestor.is_some())),
        })
    }

    /// Addresses a stored value or the normalized key of an unsuccessful lookup.
    ///
    /// # Errors
    /// A stored value must borrow this Entry and fit the coordinate range.
    pub fn location(&self, key: &str, stored: Option<&str>) -> Result<SourceLocation> {
        stored.map_or_else(
            || {
                Ok(SourceLocation::Subresource {
                    namespace: "globalIniLookup".to_owned(),
                    indices: Vec::new(),
                    field: key.trim_prefix('@').to_ascii_lowercase(),
                })
            },
            |value| self.decoded_location(value, "value"),
        )
    }

    /// Addresses the original decoded byte range for a key or value.
    ///
    /// # Errors
    /// The slice must borrow this Entry and fit the coordinate range.
    pub fn decoded_location(&self, value: &str, field: &str) -> Result<SourceLocation> {
        let range = self
            .entry
            .text()
            .text()
            .as_bytes()
            .subslice_range(value.as_bytes())
            .ok_or(LocalizationLookupError::ForeignText)?;
        Ok(SourceLocation::Subresource {
            namespace: "globalIniDecodedText".to_owned(),
            indices: vec![u64::try_from(range.start)?, u64::try_from(range.end)?],
            field: field.to_owned(),
        })
    }

    /// Registers the payload and any decoding or line break conversion.
    ///
    /// # Errors
    /// Returns the source registration error for an interrupted registry.
    pub fn text_uses(&self, location: SourceLocation, value: &str) -> Result<Vec<SourceUse>> {
        let mut inputs = vec![self.scope.at(location.clone(), SourceUseRole::Payload)?];
        if value.contains("\\n") || self.decoded() {
            inputs.push(self.scope.at(location, SourceUseRole::Conversion)?);
        }
        Ok(inputs)
    }

    /// Reports whether reading this Entry transformed its bytes.
    #[must_use]
    pub fn decoded(&self) -> bool {
        self.entry.text().is_lossy() || self.entry.text().encoding() != IniEncoding::Utf8
    }
}
