// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::{CancelToken, DataForge, SourceValueState, Value};
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::component::{self, Component, ComponentKey};
use super::record_link::RecordLink;
use crate::CatalogError;
use crate::catalog_queries::equipment::jump_points::JumpPointConfiguration;
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_rows::staged::StagedCatalogTable;
use crate::source_value_catalog::SourceRecordReference;

pub(super) const PATH: &str = "configurations.jumpPointConfigurations";

pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
) -> Result<StagedCatalogTable, ReducedError> {
    parsed.with_jump_point_configurations(CatalogRecordSelection::All, cancel, |input| {
        parsed.project_fallible(cancel, |_, _, forge| {
            component::stage_selected(PATH, &input, scratch, cancel, |row| Row::read(forge, row))
        })
    })?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Row<'read> {
    #[serde(flatten)]
    owner: Component<'read>,
    largest_ship_size: Cell<RecordLink<'read>>,
    largest_ship_size_code: Cell<PadSize>,
}

impl<'read> Row<'read> {
    fn read(
        forge: &DataForge<'_>,
        value: &'read JumpPointConfiguration<'_>,
    ) -> Result<Self, ReducedError> {
        ComponentKey::read(value.owner(), PATH)?;
        let size = completeness::cell(PATH, value.largest_ship_size())?.map(Box::as_ref);
        Ok(Self {
            owner: value.owner().into(),
            largest_ship_size_code: PadSize::cell(forge, &size)?,
            largest_ship_size: size
                .try_map(|reference| RecordLink::from_source(PATH, reference))?,
        })
    }
}

#[derive(Serialize)]
enum PadSize {
    #[serde(rename = "TINY")]
    Tiny,
    #[serde(rename = "XS")]
    ExtraSmall,
    #[serde(rename = "S")]
    Small,
    #[serde(rename = "M")]
    Medium,
    #[serde(rename = "L")]
    Large,
    #[serde(rename = "XL")]
    ExtraLarge,
}

impl PadSize {
    fn cell(
        forge: &DataForge<'_>,
        source: &Cell<&SourceRecordReference<'_>>,
    ) -> Result<Cell<Self>, ReducedError> {
        let mut code = Cell {
            state: source.state,
            value: None,
            contains_encrypted_source: source.contains_encrypted_source,
        };
        if let Some(link) = source.value {
            code.value = Self::resolve(forge, link)?;
            if code.value.is_none() {
                code.state = SourceValueState::Unsupported;
            }
        }
        Ok(code)
    }

    fn resolve(
        forge: &DataForge<'_>,
        link: &SourceRecordReference<'_>,
    ) -> Result<Option<Self>, ReducedError> {
        let (Some(index), Some(guid), Some(&"LandingPadSize")) = (
            link.resolved_index(),
            link.guid.value(),
            link.target_type().value(),
        ) else {
            return Ok(None);
        };
        let mut matches = forge.records_by_guid(guid.get());
        let Some(record) = matches.next() else {
            return Ok(None);
        };
        if matches.next().is_some() || record.index() != index {
            return Ok(None);
        }
        let path = record.record_path().map_err(CatalogError::DataForge)?;
        let Some(suffix) = path.strip_prefix("libs/foundry/records/landingpadsize/landingpadsize.")
        else {
            return Ok(None);
        };
        let tree = record.tree().map_err(CatalogError::DataForge)?;
        let mut ids = tree.fields().iter().filter(|field| field.name() == "id");
        let (Some(field), None) = (ids.next(), ids.next()) else {
            return Ok(None);
        };
        Ok(match (field.value(), suffix) {
            (Value::Int32(1), "tiny") => Some(Self::Tiny),
            (Value::Int32(2), "xsmall") => Some(Self::ExtraSmall),
            (Value::Int32(3), "small") => Some(Self::Small),
            (Value::Int32(4), "medium") => Some(Self::Medium),
            (Value::Int32(5), "large") => Some(Self::Large),
            (Value::Int32(6), "xlarge") => Some(Self::ExtraLarge),
            (Value::Error(_), _) => return Err(ReducedError::IncompleteScope(PATH)),
            _ => None,
        })
    }
}
