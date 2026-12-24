// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForge, DataForgeEntry, EvidenceMode, EvidenceStatus, Guid,
    SourceValueState, SourcedValue,
};
use serde::Serialize;

use super::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogQuerySource, CatalogRecordSelection,
    DefinitionBatch, ParsedCatalogQueries, Query, StarmapDefinitionFamily, StarmapDefinitionRows,
    StarmapDefinitionSelection, VisibilityFields, checkpoint,
};
use crate::catalog_queries::ValuesOnly;
use crate::catalog_record_reference::CatalogRecordReference;
use crate::catalog_v3::{
    starmap_object_definition, starmap_preset_definition, starmap_type_definition,
};
use crate::{CatalogError, ExportAccountingError};

/// Authored navigation settings of one object or preset.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct NavigationSettings {
    /// Physical definition path.
    pub record_path: SourcedValue<String>,
    /// Object flags or the preset's optional visibility settings.
    pub visibility: Option<VisibilityFields>,
    /// Object fields belong directly to the record. Presets preserve the enclosing field state.
    pub visibility_state: SourceValueState,
    /// Original type link with its independent resolution status.
    pub object_type: SourcedValue<CatalogRecordReference>,
}

/// Authored map type settings, independent of the placement's visibility.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct NavigationType {
    /// Physical type path.
    pub record_path: SourcedValue<String>,
    /// Original type name.
    pub name: SourcedValue<String>,
    /// Type eligibility alone cannot establish a route.
    pub valid_quantum_travel_destination: SourcedValue<bool>,
}

/// Classification of one physical candidate, including records outside the projection.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum NavigationData {
    /// Authored object in catalog scope.
    Object(Box<NavigationSettings>),
    /// Reusable preset.
    Preset(Box<NavigationSettings>),
    /// Map object type.
    Type(Box<NavigationType>),
    /// A different record family.
    Other,
    /// Excluded by the canonical definition reader.
    Excluded,
    /// The header or body could not be read.
    Unreadable,
}

impl NavigationData {
    /// Returns authored object or preset settings when available.
    #[must_use]
    pub fn settings(&self) -> Option<&NavigationSettings> {
        match self {
            Self::Object(settings) | Self::Preset(settings) => Some(settings),
            _ => None,
        }
    }
}

/// One physical candidate for a requested GUID or its direct object type.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct NavigationRecord {
    /// Physical DataForge ordinal, including duplicate GUIDs.
    pub record_index: u32,
    /// Whether the canonical definition reader reported incomplete fields.
    pub incomplete_fields: bool,
    /// Typed settings or the reason they are unavailable.
    pub data: NavigationData,
    /// Explicit unassessed status on values-only candidates, including unreadable ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<EvidenceStatus>,
}

type Candidates = HashMap<Guid, Vec<NavigationRecord>>;

/// Requested targets and their immediate type links from one Archive.
#[derive(Debug)]
#[must_use]
pub struct NavigationTargets {
    /// Archive Build when installed.
    pub build: Option<Build>,
    rows: Candidates,
}

impl NavigationTargets {
    /// Returns all physical matches in record order.
    /// An empty slice denotes an absent GUID. `None` means it was never queried.
    #[must_use]
    pub fn candidates(&self, guid: Guid) -> Option<&[NavigationRecord]> {
        self.rows.get(&guid).map(Vec::as_slice)
    }
}

/// Selected physical navigation candidates without optional assessments.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct NavigationTargetValues {
    /// Archive Build when installed.
    pub build: Option<Build>,
    /// Field origins and dependency coverage are unassessed even for absent targets.
    pub evidence: EvidenceStatus,
    rows: Candidates,
}

impl NavigationTargetValues {
    /// Returns physical matches in source order, or `None` for an unqueried GUID.
    #[must_use]
    pub fn candidates(&self, guid: Guid) -> Option<&[NavigationRecord]> {
        self.rows.get(&guid).map(Vec::as_slice)
    }
}

/// Reads distinct navigation target GUIDs and their direct object types without localization.
///
/// # Errors
/// Returns archive, projection or cancellation errors.
pub fn read_navigation_targets(
    archive: &Archive,
    targets: &[Guid],
    cancel: Option<&CancelToken>,
) -> Result<NavigationTargets, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .read_navigation_targets(targets, cancel)
}

/// Reads navigation targets using a decoded entry of the same Archive.
///
/// # Errors
/// Returns the errors of [`read_navigation_targets`] or an entry origin mismatch.
pub fn read_navigation_targets_from(
    archive: &Archive,
    entry: &DataForgeEntry,
    targets: &[Guid],
    cancel: Option<&CancelToken>,
) -> Result<NavigationTargets, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .read_navigation_targets(targets, cancel)
}

impl CatalogQuerySession<'_> {
    /// Reads navigation settings independently of the session's locale selection.
    ///
    /// # Errors
    /// Returns the errors of [`read_navigation_targets`].
    pub fn read_navigation_targets(
        &self,
        targets: &[Guid],
        cancel: Option<&CancelToken>,
    ) -> Result<NavigationTargets, CatalogError> {
        self.parsed(cancel)?
            .read_navigation_targets(targets, cancel)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Reads navigation settings from the parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`read_navigation_targets`].
    pub fn read_navigation_targets(
        &self,
        targets: &[Guid],
        cancel: Option<&CancelToken>,
    ) -> Result<NavigationTargets, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            let rows = read(
                archive,
                entry,
                forge,
                targets,
                EvidenceMode::Checked,
                cancel,
            )?;
            Ok(NavigationTargets {
                build: archive.build().cloned(),
                rows,
            })
        })
    }
}

impl ValuesOnly<'_, '_> {
    /// Reads selected navigation targets and direct type links without optional assessments.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn read_navigation_targets(
        &self,
        targets: &[Guid],
        cancel: Option<&CancelToken>,
    ) -> Result<NavigationTargetValues, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let rows = read(
                archive,
                entry,
                forge,
                targets,
                EvidenceMode::ValuesOnly,
                cancel,
            )?;
            Ok(NavigationTargetValues {
                build: archive.build().cloned(),
                rows,
                evidence: EvidenceStatus::Unassessed,
            })
        })
    }
}

fn read(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &DataForge<'_>,
    targets: &[Guid],
    mode: EvidenceMode,
    cancel: Option<&CancelToken>,
) -> Result<Candidates, CatalogError> {
    let mut rows = targets.iter().map(|&id| (id, Vec::new())).collect();
    read_pass(archive, entry, forge, &mut rows, mode, cancel)?;
    let mut types = rows
        .values()
        .flatten()
        .filter_map(|record| {
            record
                .data
                .settings()?
                .object_type
                .value()?
                .guid()
                .value()
                .copied()
        })
        .filter(|guid| !rows.contains_key(guid))
        .map(|guid| (guid, Vec::new()))
        .collect();
    read_pass(archive, entry, forge, &mut types, mode, cancel)?;
    rows.extend(types);
    Ok(rows)
}

fn read_pass(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &DataForge<'_>,
    rows: &mut Candidates,
    mode: EvidenceMode,
    cancel: Option<&CancelToken>,
) -> Result<(), CatalogError> {
    if rows.is_empty() {
        return Ok(());
    }
    for record in forge.records() {
        checkpoint(cancel)?;
        let Some(candidates) = rows.get_mut(&record.guid()) else {
            continue;
        };
        let record_index = record.index();
        let evidence = (mode == EvidenceMode::ValuesOnly).then_some(EvidenceStatus::Unassessed);
        let family = match record.type_name() {
            Ok(starmap_object_definition::SOURCE_TYPE) => StarmapDefinitionFamily::Objects,
            Ok(starmap_preset_definition::SOURCE_TYPE) => StarmapDefinitionFamily::Presets,
            Ok(starmap_type_definition::SOURCE_TYPE) => StarmapDefinitionFamily::Types,
            other => {
                let data = if other.is_ok() {
                    NavigationData::Other
                } else {
                    NavigationData::Unreadable
                };
                candidates.push(NavigationRecord {
                    record_index,
                    incomplete_fields: false,
                    data,
                    evidence,
                });
                continue;
            }
        };
        let selection = StarmapDefinitionSelection::new(
            family,
            CatalogRecordSelection::RecordIndex(record_index),
        );
        let query = Query {
            selection,
            requested_languages: &[],
            cancel,
        };
        candidates.push(query.read(archive, entry, forge, mode, |batch, uses| {
            if mode == EvidenceMode::Checked {
                uses.finish_with(|| checkpoint(cancel))?;
            }
            checkpoint(cancel)?;
            candidate(batch, record_index, evidence)
        })?);
    }
    Ok(())
}

fn candidate(
    snapshot: DefinitionBatch<'_>,
    record_index: u32,
    evidence: Option<EvidenceStatus>,
) -> Result<NavigationRecord, CatalogError> {
    let coverage = snapshot.coverage;
    let missing = if coverage.unreadable_headers.contains(&record_index)
        || coverage.unreadable_bodies.contains(&record_index)
    {
        NavigationData::Unreadable
    } else {
        NavigationData::Excluded
    };
    let data = match snapshot.rows {
        StarmapDefinitionRows::Objects(rows) => rows.into_iter().next().map_or(missing, |row| {
            let record_path = row.source.record_path.map(str::to_owned);

            NavigationData::Object(Box::new(NavigationSettings {
                record_path,
                visibility: Some(row.visibility),
                visibility_state: SourceValueState::Present,
                object_type: row.links.r#type.map(|link| link.into_catalog()),
            }))
        }),
        StarmapDefinitionRows::Presets(rows) => rows.into_iter().next().map_or(missing, |row| {
            let record_path = row
                .header()
                .record_path()
                .map_ref(|path| (*path).to_owned());
            let (visibility, object_type) = row.into_navigation();
            NavigationData::Preset(Box::new(NavigationSettings {
                record_path,
                visibility_state: visibility.state(),
                visibility: visibility.into_value(),
                object_type,
            }))
        }),
        StarmapDefinitionRows::Types(rows) => rows.into_iter().next().map_or(missing, |row| {
            NavigationData::Type(Box::new(NavigationType {
                record_path: row
                    .header()
                    .record_path()
                    .map_ref(|path| (*path).to_owned()),
                name: row.name().map_ref(|name| (*name).to_owned()),
                valid_quantum_travel_destination: row.valid_quantum_travel_destination().clone(),
            }))
        }),
        StarmapDefinitionRows::Amenities(_) | StarmapDefinitionRows::ArMarkerConfigurations(_) => {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
    };
    Ok(NavigationRecord {
        record_index,
        incomplete_fields: coverage.incomplete_fields.contains(&record_index),
        data,
        evidence,
    })
}
