// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Cow;

use p4kx_extraction::Guid;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Serialize, Serializer};

/// A canonical UUID text ordering key, packing each pair of hex digits into one byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GuidText([u8; 16]);

/// A GUID written as its canonical lower-case UUID text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CatalogGuid(pub(crate) Guid);

impl CatalogGuid {
    /// Returns the original binary GUID.
    #[must_use]
    pub const fn get(self) -> Guid {
        self.0
    }

    /// Returns the catalog key in canonical text order.
    pub(crate) fn text(self) -> GuidText {
        GuidText(self.0.text_order())
    }
}

pub(crate) fn serialize_guid<S: Serializer>(
    value: &Guid,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_str(value)
}

#[expect(clippy::ref_option, reason = "serde passes the field by reference")]
pub(crate) fn serialize_optional_guid<S: Serializer>(
    value: &Option<Guid>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => serializer.collect_str(value),
        None => serializer.serialize_none(),
    }
}

/// Orders `entities` by the text of the GUID `guid` returns.
pub(crate) fn sort_by_guid<T>(entities: &mut [T], guid: impl Fn(&T) -> CatalogGuid) {
    entities.sort_by_cached_key(|entity| guid(entity).text());
}

impl Serialize for CatalogGuid {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

impl JsonSchema for CatalogGuid {
    fn schema_name() -> Cow<'static, str> {
        "Guid".into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "A GUID as canonical lower-case UUID text.",
            "type": "string",
            "format": "uuid",
            "pattern": "^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$"
        })
    }
}

#[cfg(test)]
mod tests {
    use p4kx_extraction::Guid;

    use super::{CatalogGuid, GuidText};

    #[test]
    fn cached_keys_preserve_display_order_and_ties() -> Result<(), serde_json::Error> {
        let mut rows = Vec::new();
        for position in 0..16 {
            for digit in [0, 1, 15, 16, 127, 128, 255] {
                let mut stored = [0; 16];
                stored[position] = digit;
                rows.push((CatalogGuid(Guid::from_stored(stored)), rows.len()));
            }
        }
        rows.push((CatalogGuid(Guid::from_stored([255; 16])), rows.len()));
        rows.reverse();
        let mut expected = rows.clone();
        expected.sort_by_cached_key(|(guid, _)| guid.get().to_string());
        super::sort_by_guid(&mut rows, |(guid, _)| *guid);
        assert_eq!(rows, expected, "text ordering and stable payloads");
        assert_eq!(size_of::<GuidText>(), 16, "compact ordering key");
        for (guid, _) in rows {
            assert_eq!(
                serde_json::to_value(guid)?,
                guid.get().to_string(),
                "canonical wire text"
            );
        }
        Ok(())
    }
}
