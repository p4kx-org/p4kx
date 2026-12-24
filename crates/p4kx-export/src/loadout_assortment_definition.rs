// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, DataForge, Guid, RecordTree, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use super::authored_fields::Observed;
use super::catalog_unit_source::UnitSource;
use super::prepared_definition::PreparedDefinition;
use crate::build::original_input::OriginalCatalogInput;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_number_capture::CapturedNumber;
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::catalog_row::CatalogRow;
use crate::catalog_table::CatalogTable;
use crate::record_observation::RecordObservation;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;
use crate::source_value_catalog::SourceArenaOutput;
use crate::{CatalogError, Kind};

pub(crate) const SOURCE_TYPE: &str = "SLoadoutAssortment";
const GROUP_TYPE: &str = "SGroupedLoadouts";
const REQUIREMENT_BASE: &str = "SLoadoutRequirementBase";
const LOADOUT_BASE: &str = "SItemPortLoadoutBaseParams";

pub(crate) type PreparedLoadoutAssortment<'source> =
    PreparedDefinition<'source, LoadoutAssortmentDefinition<'source>>;

/// One physical assortment and all of its authored loadout alternatives.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct LoadoutAssortmentDefinition<'source> {
    /// The original physical Record header.
    #[serde(flatten)]
    pub source: CanonicalRecordHeader<'source>,
    /// The original assortment-level requirement pointer.
    pub requirement: SourcedValue<UnitSource<'source>>,
    /// The original groups in physical array order.
    pub grouped_loadouts: SourcedValue<Vec<SourcedValue<LoadoutAssortmentGroup<'source>>>>,
    /// Original fields outside the typed assortment fields.
    pub authored_fields: SourceArenaOutput<'source>,
}

impl<'source> LoadoutAssortmentDefinition<'source> {
    fn read(
        source: CanonicalRecordHeader<'source>,
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let requirement = requirement(fields, notes)?;
        let grouped_loadouts = fields.class_array_to(
            "GroupedLoadouts",
            GROUP_TYPE,
            notes,
            LoadoutAssortmentGroup::read,
        )?;
        let authored_fields = fields.authored_members_except([
            ("Requirement", requirement.state()),
            ("GroupedLoadouts", grouped_loadouts.state()),
        ])?;
        Ok(Self {
            source,
            requirement,
            grouped_loadouts,
            authored_fields,
        })
    }
}

/// One authored assortment group and its ordered alternative slots.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct LoadoutAssortmentGroup<'source> {
    /// The original technical group label.
    pub group: SourcedValue<&'source str>,
    /// The original group-level requirement pointer.
    pub requirement: SourcedValue<UnitSource<'source>>,
    /// Every original alternative, including unavailable slots.
    pub loadouts: SourcedValue<Vec<SourcedValue<UnitSource<'source>>>>,
    /// Original fields outside the typed group fields.
    pub authored_fields: SourceArenaOutput<'source>,
}

impl<'source> LoadoutAssortmentGroup<'source> {
    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let group = fields.borrowed_enum_to("Group", "ELoadoutGroup", notes)?;
        let requirement = requirement(fields, notes)?;
        let loadouts = fields.strong_pointer_family_array_to(
            "Loadouts",
            LOADOUT_BASE,
            notes,
            |alternative, _| UnitSource::read(alternative, []),
        )?;
        let authored_fields = fields.authored_members_except([
            ("Group", group.state()),
            ("Requirement", requirement.state()),
            ("Loadouts", loadouts.state()),
        ])?;
        Ok(Self {
            group,
            requirement,
            loadouts,
            authored_fields,
        })
    }
}

fn requirement<'source>(
    fields: Observed<'_, '_, '_, 'source>,
    notes: &mut Vec<FieldError>,
) -> Result<SourcedValue<UnitSource<'source>>, CatalogError> {
    fields.strong_pointer_family_to("Requirement", REQUIREMENT_BASE, notes, |source, _| {
        UnitSource::read(source, [])
    })
}

pub(crate) fn read<'source>(
    tree: &RecordTree<'source>,
    input: &OriginalCatalogInput<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<PreparedLoadoutAssortment<'source>>, CatalogError> {
    let mut complete = false;
    let (row, notes) = PreparedDefinition::read_original(
        tree,
        input,
        admission,
        cancel,
        |source, fields, notes| {
            complete = input.collects_evidence() && fields.retained_values_complete();
            LoadoutAssortmentDefinition::read(source, fields, notes)
        },
    )?;
    Ok(ScopedSourceRead::new(row, notes, complete))
}

pub(crate) fn table<'source>(
    forge: &DataForge<'_>,
    rows: Vec<PreparedLoadoutAssortment<'source>>,
) -> CatalogTable<LoadoutAssortmentDefinition<'source>> {
    PreparedDefinition::table(forge, SOURCE_TYPE, rows)
}

pub(crate) fn catalog_rows<'rows>(
    rows: &'rows [PreparedLoadoutAssortment<'_>],
) -> impl Iterator<Item = CatalogRow> + 'rows {
    PreparedDefinition::catalog_rows(rows, Kind::LoadoutAssortments)
}

pub(crate) fn sources<'rows, 'source>(
    rows: &'rows [PreparedLoadoutAssortment<'source>],
) -> impl Iterator<Item = (Kind, Guid, &'source str, &'rows [CapturedNumber])> {
    PreparedDefinition::sources(Kind::LoadoutAssortments, rows)
}

pub(crate) fn order(rows: &mut [PreparedLoadoutAssortment<'_>]) {
    PreparedDefinition::order(rows);
}
