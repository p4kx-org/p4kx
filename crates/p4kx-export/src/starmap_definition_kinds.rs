// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, DataForge, Guid, RecordTree};
use schemars::JsonSchema;
use serde::Serialize;

use self::ar_marker_configuration::ArMarkerConfiguration;
use super::prepared_definition::PreparedDefinition;
use super::starmap_amenity_definition::{self, StarmapAmenityDefinition};
use super::starmap_object_definition::{self, PreparedStarmapObject, StarmapObjectDefinition};
use super::starmap_preset_definition::{self, StarmapPresetDefinition};
use super::starmap_type_definition::{self, StarmapTypeDefinition};
use crate::catalog_number_capture::CapturedNumber;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_row::CatalogRow;
use crate::catalog_table::CatalogTable;
use crate::record_observation::RecordObservation;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;
use crate::{CatalogError, ExportAccountingError, Kind};

#[path = "ar_marker_configuration.rs"]
pub(crate) mod ar_marker_configuration;

/// The canonical dataset of a concrete standalone starmap Record type.
pub(crate) fn kind_for_type(source_type: &str) -> Option<Kind> {
    match source_type {
        starmap_type_definition::SOURCE_TYPE => Some(Kind::StarmapTypes),
        starmap_preset_definition::SOURCE_TYPE => Some(Kind::StarmapPresets),
        starmap_amenity_definition::SOURCE_TYPE => Some(Kind::StarmapAmenities),
        ar_marker_configuration::SOURCE_TYPE => Some(Kind::ArMarkerConfigurations),
        _ => None,
    }
}

pub(crate) enum StarmapDefinitionPick<'source> {
    Object(Box<PreparedStarmapObject<'source>>),
    Type(Box<PreparedDefinition<'source, StarmapTypeDefinition<'source>>>),
    Preset(Box<PreparedDefinition<'source, StarmapPresetDefinition<'source>>>),
    Amenity(Box<PreparedDefinition<'source, StarmapAmenityDefinition<'source>>>),
    ArMarkerConfiguration(Box<PreparedDefinition<'source, ArMarkerConfiguration<'source>>>),
}

impl<'source> StarmapDefinitionPick<'source> {
    pub(crate) fn read(
        kind: Kind,
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<(Self, Vec<FieldError>), CatalogError> {
        if kind == Kind::StarmapObjects {
            return starmap_object_definition::prepare(tree, projection, admission, cancel, None)
                .map(|(row, notes)| (Self::Object(Box::new(row)), notes));
        }
        if kind_for_type(tree.type_name()) != Some(kind) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        match kind {
            Kind::StarmapTypes => PreparedDefinition::read(
                tree,
                projection,
                admission,
                cancel,
                StarmapTypeDefinition::read,
            )
            .map(|(row, notes)| (Self::Type(Box::new(row)), notes)),
            Kind::StarmapPresets => PreparedDefinition::read(
                tree,
                projection,
                admission,
                cancel,
                StarmapPresetDefinition::read,
            )
            .map(|(row, notes)| (Self::Preset(Box::new(row)), notes)),
            Kind::StarmapAmenities => PreparedDefinition::read(
                tree,
                projection,
                admission,
                cancel,
                StarmapAmenityDefinition::read,
            )
            .map(|(row, notes)| (Self::Amenity(Box::new(row)), notes)),
            Kind::ArMarkerConfigurations => PreparedDefinition::read_original(
                tree,
                projection.original(),
                admission,
                cancel,
                ArMarkerConfiguration::read,
            )
            .map(|(row, notes)| (Self::ArMarkerConfiguration(Box::new(row)), notes)),
            _ => Err(ExportAccountingError::ConflictingSourceDatum.into()),
        }
    }
}

#[derive(Default)]
pub(crate) struct StarmapDefinitions<'source> {
    objects: Vec<PreparedDefinition<'source, StarmapObjectDefinition<'source>>>,
    types: Vec<PreparedDefinition<'source, StarmapTypeDefinition<'source>>>,
    presets: Vec<PreparedDefinition<'source, StarmapPresetDefinition<'source>>>,
    amenities: Vec<PreparedDefinition<'source, StarmapAmenityDefinition<'source>>>,
    ar_marker_configurations: Vec<PreparedDefinition<'source, ArMarkerConfiguration<'source>>>,
}

/// Canonical starmap definition tables.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub(crate) struct StarmapDefinitionTables<'source> {
    #[serde(rename = "starmapObjects")]
    pub(crate) objects: CatalogTable<StarmapObjectDefinition<'source>>,
    #[serde(rename = "starmapTypes")]
    pub(crate) types: CatalogTable<StarmapTypeDefinition<'source>>,
    #[serde(rename = "starmapPresets")]
    pub(crate) presets: CatalogTable<StarmapPresetDefinition<'source>>,
    #[serde(rename = "starmapAmenities")]
    pub(crate) amenities: CatalogTable<StarmapAmenityDefinition<'source>>,
    pub(crate) ar_marker_configurations: CatalogTable<ArMarkerConfiguration<'source>>,
}

impl<'source> StarmapDefinitions<'source> {
    pub(crate) fn push_object(
        &mut self,
        row: PreparedDefinition<'source, StarmapObjectDefinition<'source>>,
    ) {
        self.objects.push(row);
    }

    pub(crate) fn push(&mut self, pick: StarmapDefinitionPick<'source>) {
        match pick {
            StarmapDefinitionPick::Object(row) => self.push_object(*row),
            StarmapDefinitionPick::Type(row) => self.types.push(*row),
            StarmapDefinitionPick::Preset(row) => self.presets.push(*row),
            StarmapDefinitionPick::Amenity(row) => self.amenities.push(*row),
            StarmapDefinitionPick::ArMarkerConfiguration(row) => {
                self.ar_marker_configurations.push(*row);
            }
        }
    }

    pub(crate) fn order(&mut self) {
        PreparedDefinition::order(&mut self.objects);
        PreparedDefinition::order(&mut self.types);
        PreparedDefinition::order(&mut self.presets);
        PreparedDefinition::order(&mut self.amenities);
        PreparedDefinition::order(&mut self.ar_marker_configurations);
    }

    pub(crate) const fn count(&self, kind: Kind) -> usize {
        match kind {
            Kind::StarmapTypes => self.types.len(),
            Kind::StarmapPresets => self.presets.len(),
            Kind::StarmapAmenities => self.amenities.len(),
            Kind::ArMarkerConfigurations => self.ar_marker_configurations.len(),
            _ => 0,
        }
    }

    pub(crate) fn catalog_rows(&self) -> impl Iterator<Item = CatalogRow> + '_ {
        PreparedDefinition::catalog_rows(&self.objects, Kind::StarmapObjects)
            .chain(PreparedDefinition::catalog_rows(
                &self.types,
                Kind::StarmapTypes,
            ))
            .chain(PreparedDefinition::catalog_rows(
                &self.presets,
                Kind::StarmapPresets,
            ))
            .chain(PreparedDefinition::catalog_rows(
                &self.amenities,
                Kind::StarmapAmenities,
            ))
            .chain(PreparedDefinition::catalog_rows(
                &self.ar_marker_configurations,
                Kind::ArMarkerConfigurations,
            ))
    }

    fn sources(&self) -> impl Iterator<Item = (Kind, Guid, &'source str, &[CapturedNumber])> {
        PreparedDefinition::sources(Kind::StarmapObjects, &self.objects)
            .chain(PreparedDefinition::sources(Kind::StarmapTypes, &self.types))
            .chain(PreparedDefinition::sources(
                Kind::StarmapPresets,
                &self.presets,
            ))
            .chain(PreparedDefinition::sources(
                Kind::StarmapAmenities,
                &self.amenities,
            ))
            .chain(PreparedDefinition::sources(
                Kind::ArMarkerConfigurations,
                &self.ar_marker_configurations,
            ))
    }

    pub(crate) fn number_groups(&self) -> impl Iterator<Item = (Kind, &[CapturedNumber])> {
        self.sources().map(|(kind, _, _, numbers)| (kind, numbers))
    }

    pub(crate) fn into_tables(self, forge: &DataForge<'_>) -> StarmapDefinitionTables<'source> {
        StarmapDefinitionTables {
            objects: PreparedDefinition::table(
                forge,
                starmap_object_definition::SOURCE_TYPE,
                self.objects,
            ),
            types: PreparedDefinition::table(
                forge,
                starmap_type_definition::SOURCE_TYPE,
                self.types,
            ),
            presets: PreparedDefinition::table(
                forge,
                starmap_preset_definition::SOURCE_TYPE,
                self.presets,
            ),
            amenities: PreparedDefinition::table(
                forge,
                starmap_amenity_definition::SOURCE_TYPE,
                self.amenities,
            ),
            ar_marker_configurations: PreparedDefinition::table(
                forge,
                ar_marker_configuration::SOURCE_TYPE,
                self.ar_marker_configurations,
            ),
        }
    }
}
