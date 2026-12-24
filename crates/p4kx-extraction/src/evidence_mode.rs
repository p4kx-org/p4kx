// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Controls optional field origins and dependency assessment for one request.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(extend("x-p4kx-vocabularyClass" = "control"))]
pub enum EvidenceMode {
    /// Collect the operation's usual evidence.
    #[default]
    Checked,
    /// Skip optional evidence. No conclusion about completeness or encryption is available.
    ValuesOnly,
}

impl<'de> Deserialize<'de> for EvidenceMode {
    fn deserialize<D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        match String::deserialize(input)?.as_str() {
            "checked" => Ok(Self::Checked),
            "valuesOnly" => Ok(Self::ValuesOnly),
            name => Err(serde::de::Error::unknown_variant(
                name,
                &["checked", "valuesOnly"],
            )),
        }
    }
}

impl EvidenceMode {
    /// Runs the evidence producer only for checked requests.
    ///
    /// # Errors
    /// Propagates errors from the producer.
    pub fn assess<T, E>(self, collect: impl FnOnce() -> Result<T, E>) -> Result<Assessment<T>, E> {
        match self {
            Self::Checked => collect().map(Assessment::Checked),
            Self::ValuesOnly => Ok(Assessment::Skipped {
                evidence: EvidenceStatus::Unassessed,
            }),
        }
    }
}

/// Optional evidence flattened alongside a query result.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(extend("not" = {
    "required": ["evidence"],
    "anyOf": [{"required":["fieldOrigins"]}, {"required":["provenance"]}]
}))]
pub enum Assessment<T> {
    /// The operation's original evidence, including any incomplete findings.
    Checked(T),
    /// Optional origins and dependencies were not assessed.
    Skipped {
        /// Explicit status for the enclosing result.
        evidence: EvidenceStatus,
    },
}

impl<T> Assessment<T> {
    /// Converts collected evidence while preserving the explicit unassessed state.
    #[must_use]
    pub fn map<U>(self, convert: impl FnOnce(T) -> U) -> Assessment<U> {
        match self {
            Self::Checked(value) => Assessment::Checked(convert(value)),
            Self::Skipped { evidence } => Assessment::Skipped { evidence },
        }
    }

    /// Converts collected evidence and preserves an unassessed result.
    ///
    /// # Errors
    /// Propagates errors from the conversion.
    pub fn try_map<U, E>(
        self,
        convert: impl FnOnce(T) -> Result<U, E>,
    ) -> Result<Assessment<U>, E> {
        match self {
            Self::Checked(value) => convert(value).map(Assessment::Checked),
            Self::Skipped { evidence } => Ok(Assessment::Skipped { evidence }),
        }
    }
}

/// Wire status for results without an assessment.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(extend("x-p4kx-vocabularyClass" = "control"))]
pub enum EvidenceStatus {
    /// The caller opted out of optional evidence.
    Unassessed,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::EvidenceMode;

    #[test]
    fn skipping_is_local_and_never_invokes_the_producer() -> Result<(), Box<dyn std::error::Error>>
    {
        let checked = EvidenceMode::default();
        let skipped = serde_json::from_str::<EvidenceMode>(r#""valuesOnly""#)?;
        let result = checked.assess(|| {
            let nested = skipped.assess::<Value, _>(|| Err("unexpected assessment"))?;
            Ok::<_, Box<dyn std::error::Error>>(json!({"nested": nested}))
        })?;
        assert_eq!(
            serde_json::to_value(result)?,
            json!({"nested":{"evidence":"unassessed"}})
        );
        assert!(checked.assess::<(), _>(|| Err("read failed")).is_err());
        for invalid in [
            json!("off"),
            json!(null),
            json!(false),
            json!({"valuesOnly": null}),
            json!(["valuesOnly"]),
        ] {
            assert!(
                serde_json::from_value::<EvidenceMode>(invalid).is_err(),
                "only known strings are valid"
            );
        }
        Ok(())
    }
}
