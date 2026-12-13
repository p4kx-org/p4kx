// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::super::super::TestResult;
use super::super::digest_runs::Fingerprint;
use super::present_value;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DefinitionOwner {
    Record,
    Loadout,
    NestedRecord,
    Entry,
    CommodityPresentation,
    Paint,
    BlueprintTier,
    BlueprintPresentation,
    BlueprintPoolWeights,
    BlueprintReward,
}

impl DefinitionOwner {
    pub(in super::super) fn key(self, row: &Value) -> TestResult<Fingerprint> {
        let digest = match self {
            Self::CommodityPresentation | Self::Paint => {
                let path = if self == Self::Paint {
                    "/fieldOrigins/~1itemGuid/sourceUsesRefs"
                } else {
                    "/commodityGuid/sourceUsesRefs"
                };
                return self.header_key(header_reference(row, path)?);
            }
            Self::BlueprintTier | Self::BlueprintReward => {
                let ordinal = self.crafting_ordinal(row)?;
                let mut digest = Sha256::new();
                digest.update(self.physical_index(row)?.to_be_bytes());
                digest.update(ordinal.to_be_bytes());
                digest.finalize()
            }
            _ => Sha256::digest(self.physical_index(row)?.to_be_bytes()),
        };
        Ok(digest.into())
    }

    pub(in super::super) fn header_key(self, reference: &str) -> TestResult<Fingerprint> {
        if !matches!(self, Self::CommodityPresentation | Self::Paint) || reference.is_empty() {
            return Err("this definition requires an original GUID-header source use".into());
        }
        Ok(Sha256::digest(reference.as_bytes()).into())
    }

    pub(crate) fn physical_index(self, row: &Value) -> TestResult<u32> {
        let position = match self {
            Self::Record | Self::BlueprintReward => present_value(row.get("recordIndex")),
            Self::Loadout => present_value(row.get("sourceRecordIndex")),
            Self::NestedRecord => present_value(row.pointer("/source/recordIndex")),
            Self::BlueprintTier | Self::BlueprintPresentation => {
                row.pointer("/blueprint/recordIndex")
            }
            Self::BlueprintPoolWeights => present_value(row.pointer("/pool/recordIndex")),
            Self::CommodityPresentation | Self::Paint => None,
            Self::Entry => row.pointer("/identity/entryIndex"),
        };
        position
            .and_then(Value::as_u64)
            .and_then(|index| u32::try_from(index).ok())
            .ok_or_else(|| "missing or unreadable physical definition owner index".into())
    }

    fn crafting_ordinal(self, row: &Value) -> TestResult<u64> {
        let ordinal = match self {
            Self::BlueprintTier => present_value(row.get("tierIndex"))
                .and_then(Value::as_u64)
                .filter(|value| u32::try_from(*value).is_ok()),
            Self::BlueprintReward => present_value(row.get("sourceOrdinal"))
                .and_then(Value::as_str)
                .and_then(|value| value.parse().ok()),
            _ => None,
        };
        ordinal.ok_or_else(|| "missing or unreadable crafting occurrence ordinal".into())
    }
}

fn header_reference<'row>(row: &'row Value, path: &str) -> TestResult<&'row str> {
    let Some([reference]) = row
        .pointer(path)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    else {
        return Err("the identity lacks one original header use".into());
    };
    reference
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or_else(|| "invalid original header use reference".into())
}
