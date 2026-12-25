// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{LoadoutDocumentKind, LoadoutFileObservation, VehicleXmlSite};
use p4kx_extraction::{
    EntryOrigin, FieldOrigin, InputScope, SourceCoordinateOmission, SourceInput, SourceLocation,
    SourceScope, SourceUse, SourceUseRole, SourceUses, SourceValue,
};

#[cfg(test)]
use super::super::health_entry_metadata::count_optional_observation;
use super::{AuthoredEntryPath, FileGraph};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original::{EntryCapture, EntryFrame, OriginalDatum, RecordSubject};
use crate::{CatalogError, ExportAccountingError};

#[path = "health_loadout_vehicle_sites.rs"]
mod sites;

use sites::VehicleXmlSites;

/// Original recipes belonging to one current physical vehicle caller.
#[derive(Debug, Clone)]
pub(crate) struct VehicleCaller {
    subject: RecordSubject,
    definition: AuthoredEntryPath,
    modification: Option<AuthoredEntryPath>,
    class_name: AuthoredEntryPath,
}

impl VehicleCaller {
    pub(crate) fn read(
        input: &OriginalCatalogInput<'_, '_>,
        subject: &RecordSubject,
        definition: AuthoredEntryPath,
        modification: Option<AuthoredEntryPath>,
        class_name: AuthoredEntryPath,
    ) -> Result<Self, CatalogError> {
        let caller = Self {
            subject: subject.clone(),
            definition,
            modification,
            class_name,
        };
        caller.check_input(input)?;
        Ok(caller)
    }

    pub(crate) fn record_index(&self) -> Result<u32, ExportAccountingError> {
        self.subject
            .key()
            .map(crate::catalog_read::original::RecordSubjectKey::index)
            .ok_or(ExportAccountingError::UnboundHealthSubject)
    }

    fn paths(&self) -> impl Iterator<Item = &AuthoredEntryPath> {
        std::iter::once(&self.definition)
            .chain(self.modification.iter())
            .chain(std::iter::once(&self.class_name))
    }

    pub(crate) fn check_input(
        &self,
        input: &OriginalCatalogInput<'_, '_>,
    ) -> Result<(), ExportAccountingError> {
        self.subject.check_input(input)?;
        let index = self.record_index()?;
        for path in self.paths() {
            path.check_input(input)?;
            if path.record_owner()? != index {
                return Err(ExportAccountingError::ConflictingSourceDatum);
            }
        }
        Ok(())
    }

    pub(crate) const fn modification(&self) -> Option<&AuthoredEntryPath> {
        self.modification.as_ref()
    }

    pub(crate) fn selection(&self) -> Result<OriginalDatum<()>, CatalogError> {
        let mut inputs = Vec::new();
        let mut complete = true;
        for path in self.paths() {
            let (selected, known) = path.selector_inputs()?;
            inputs.extend(selected);
            complete &= known;
        }
        Ok(OriginalDatum::observed(
            SourceValue::Present(()),
            inputs,
            complete,
        ))
    }

    pub(crate) fn is_same_call(&self, other: &Self) -> bool {
        self.subject.key() == other.subject.key()
            && self.definition.is_same_recipe(&other.definition)
            && self.class_name.is_same_recipe(&other.class_name)
            && match (&self.modification, &other.modification) {
                (Some(left), Some(right)) => left.is_same_recipe(right),
                (None, None) => true,
                _ => false,
            }
    }
}

/// An actual file event with the current caller rather than the first cached caller.
#[derive(Debug, Clone)]
pub(crate) struct VehicleFileSelection {
    original: LoadoutFileObservation,
    caller: VehicleCaller,
    sites: VehicleXmlSites,
}

impl FileGraph {
    pub(crate) fn vehicle_selection(
        &self,
        original: &LoadoutFileObservation,
        caller: VehicleCaller,
    ) -> Result<VehicleFileSelection, CatalogError> {
        let state = crate::export_evidence_lock::lock(&self.state)?;
        state.open()?;
        if state.position(original).is_none()
            || !matches!(
                original.kind(),
                LoadoutDocumentKind::VehicleImplementation | LoadoutDocumentKind::VehiclePatch
            )
        {
            return Err(ExportAccountingError::UnobservedFailure.into());
        }
        drop(state);
        Ok(VehicleFileSelection {
            original: original.clone(),
            caller,
            sites: VehicleXmlSites::default(),
        })
    }
}

impl VehicleFileSelection {
    pub(crate) const fn operation(&self) -> &LoadoutFileObservation {
        &self.original
    }
    pub(crate) const fn caller(&self) -> &VehicleCaller {
        &self.caller
    }

    pub(crate) fn needs_directory(&self) -> bool {
        self.original.source().is_missing_archive()
    }

    pub(crate) fn missing_archive_path(&self, kind: LoadoutDocumentKind) -> Option<&str> {
        (self.original.kind() == kind
            && self.original.source().is_missing_archive()
            && matches!(
                self.original.read_outcome(),
                Err(p4kx_assembly::LoadoutFileError::NotFound)
            ))
        .then(|| self.original.source().identity().path)
    }

    pub(crate) fn matches(
        &self,
        original: &LoadoutFileObservation,
        caller: &VehicleCaller,
    ) -> bool {
        self.original.is_same_operation(original) && self.caller.is_same_call(caller)
    }

    pub(crate) fn site(
        &self,
        capture: &EntryCapture<'_>,
        site: &VehicleXmlSite,
        role: SourceUseRole,
    ) -> Result<OriginalDatum<()>, CatalogError> {
        if !self.original.is_same_operation(site.file()) {
            return Err(ExportAccountingError::UnobservedFailure.into());
        }
        self.sites
            .recorded(capture.frame_handle(), site.location(), role, || {
                capture.vehicle_xml_inputs(site)
            })
    }
    pub(crate) fn projected_payload(
        &self,
        capture: &EntryCapture<'_>,
        role: SourceUseRole,
    ) -> Result<Option<OriginalDatum<()>>, CatalogError> {
        let Some(original) = self.original.source().entry_origin() else {
            return Ok(None);
        };
        if self.original.read_outcome().is_err()
            || !matches!(self.original.projection_outcome(), Some(Ok(())))
        {
            return Ok(None);
        }
        capture.check_origin(original)?;
        let payload = capture
            .source_uses()
            .observe(SourceInput::Archive(original), InputScope::Payload)?
            .at(
                SourceLocation::Subresource {
                    namespace: "loadoutFileRead".to_owned(),
                    indices: Vec::new(),
                    field: "content".to_owned(),
                },
                role,
            )?;
        Ok(Some(OriginalDatum::observed(
            SourceValue::Present(()),
            vec![payload],
            true,
        )))
    }

    pub(crate) fn attempt(
        &self,
        capture: &EntryCapture<'_>,
        directory: Option<&SourceUse>,
        directory_complete: bool,
    ) -> Result<OriginalDatum<()>, CatalogError> {
        let source = self.original.source();
        if let Some(input) = source.archive_input_origin() {
            capture.check_archive(input)?;
        }
        let uses = capture.source_uses();
        let mut inputs = Vec::new();
        let complete = if let Some(origin) = source.entry_origin() {
            capture.check_origin(origin)?;
            inputs.push(
                uses.observe(
                    SourceInput::Archive(origin),
                    InputScope::ArchiveDirectoryMetadata,
                )?
                .at(
                    SourceLocation::Metadata {
                        field: "path".to_owned(),
                    },
                    SourceUseRole::Selector,
                )?,
            );
            let good = self.original.read_outcome().is_ok()
                && matches!(self.original.projection_outcome(), Some(Ok(())));
            if !good {
                inputs.push(
                    uses.observe(SourceInput::Archive(origin), InputScope::Payload)?
                        .at(
                            SourceLocation::Subresource {
                                namespace: "loadoutFileRead".to_owned(),
                                indices: Vec::new(),
                                field: "content".to_owned(),
                            },
                            SourceUseRole::Attempted,
                        )?,
                );
            }
            good
        } else if source.is_missing_archive()
            && matches!(
                self.original.read_outcome(),
                Err(p4kx_assembly::LoadoutFileError::NotFound)
            )
        {
            inputs.extend(directory.cloned());
            directory.is_some() && directory_complete
        } else {
            return Err(ExportAccountingError::UnboundHealthSubject.into());
        };
        Ok(OriginalDatum::observed(
            SourceValue::Present(()),
            inputs,
            complete,
        ))
    }
}

impl EntryCapture<'_> {
    pub(crate) fn vehicle_xml_site(
        &self,
        site: &VehicleXmlSite,
        role: SourceUseRole,
    ) -> Result<OriginalDatum<()>, CatalogError> {
        self.vehicle_xml_inputs(site)?
            .recorded(site.location(), role)
    }

    pub(crate) fn vehicle_xml_marker(
        &self,
        site: &VehicleXmlSite,
        role: SourceUseRole,
    ) -> Result<FieldOrigin, CatalogError> {
        self.vehicle_xml_inputs(site)?
            .marker(self.source_uses(), site.location(), role)
    }

    fn vehicle_xml_inputs(&self, site: &VehicleXmlSite) -> Result<VehicleXmlInputs, CatalogError> {
        let file = site.file();
        if file.read_outcome().is_err() || !matches!(file.projection_outcome(), Some(Ok(()))) {
            return Err(ExportAccountingError::UnobservedFailure.into());
        }
        let origin = file
            .source()
            .entry_origin()
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        VehicleXmlInputs::observe(self.frame_handle(), origin)
    }
}

#[derive(Debug)]
struct VehicleXmlInputs {
    directory: SourceScope,
    payload: SourceScope,
}

impl VehicleXmlInputs {
    fn observe(frame: &EntryFrame, origin: &EntryOrigin) -> Result<Self, CatalogError> {
        frame.check_origin(origin)?;
        let directory = frame.sources().observe(
            SourceInput::Archive(origin),
            InputScope::ArchiveDirectoryMetadata,
        )?;
        let payload = directory.for_scope(InputScope::Payload);
        Ok(Self { directory, payload })
    }

    fn recorded(
        &self,
        location: Option<&SourceLocation>,
        role: SourceUseRole,
    ) -> Result<OriginalDatum<()>, CatalogError> {
        self.recorded_at(self.path()?, location, role)
    }

    fn path(&self) -> Result<SourceUse, CatalogError> {
        Ok(self
            .directory
            .at(Self::path_location(), SourceUseRole::Selector)?)
    }

    fn recorded_at(
        &self,
        path: SourceUse,
        location: Option<&SourceLocation>,
        role: SourceUseRole,
    ) -> Result<OriginalDatum<()>, CatalogError> {
        let original = self.payload.at(Self::payload_location(location), role)?;
        #[cfg(test)]
        count_optional_observation(role);
        Ok(OriginalDatum::observed(
            SourceValue::Present(()),
            vec![path, original],
            location.is_some(),
        ))
    }

    fn marker(
        &self,
        sources: &SourceUses,
        location: Option<&SourceLocation>,
        role: SourceUseRole,
    ) -> Result<FieldOrigin, CatalogError> {
        let path = sources.value_at(
            &self.directory,
            Self::path_location(),
            SourceUseRole::Selector,
            SourceValue::Present(()),
            true,
        )?;
        let original = sources.value_at(
            &self.payload,
            Self::payload_location(location),
            role,
            SourceValue::Present(()),
            location.is_some(),
        )?;
        #[cfg(test)]
        count_optional_observation(role);
        Ok(sources.origin_with_origins([path.origin(), original.origin()], true)?)
    }

    fn path_location() -> SourceLocation {
        SourceLocation::Metadata {
            field: "path".to_owned(),
        }
    }

    fn payload_location(location: Option<&SourceLocation>) -> SourceLocation {
        location.cloned().unwrap_or(SourceLocation::Opaque {
            reason: SourceCoordinateOmission::Unavailable,
        })
    }
}

#[cfg(test)]
#[path = "health_loadout_vehicle_marker_tests.rs"]
mod marker_tests;
