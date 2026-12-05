// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;

use p4kx_extraction::{RecordTree, StructValue, TagTree};

use crate::guid_text::CatalogGuid;
use crate::mission_property_set::{MissionPropertySet, MissionPropertySets};
use crate::record_observation::RecordObservation;
use crate::record_read::ReadError;
use crate::source_fields::FieldCapture;
use crate::spawn_pools::SpawnPools;
use crate::spawn_read::Reader;
use crate::template_property_read::PropertyReader;
use crate::{CatalogError, ExportAccountingError};

#[path = "mission_property_set_links.rs"]
pub(crate) mod links;

use links::MissionPropertySetLinks;
pub(crate) use links::identity;

/// Canonical property-set registration for one immutable owning Record.
pub(crate) struct MissionPropertySetRegistry<'r, 'f> {
    links: MissionPropertySetLinks<'r, 'f>,
    capture: &'r dyn FieldCapture<'f>,
    spawns: SpawnPools<'f>,
    sets: MissionPropertySets<'f>,
}

impl<'r, 'f> MissionPropertySetRegistry<'r, 'f> {
    pub(crate) fn new_observed(
        admission: &RecordObservation<'_, '_>,
        tree: &'r RecordTree<'f>,
        tags: &TagTree,
        capture: &'r dyn FieldCapture<'f>,
    ) -> Result<Self, ReadError> {
        admission.check_tree(tree)?;
        capture.check_parent(tree.root())?;
        let links = MissionPropertySetLinks::new(tree)?;
        let reader = Reader::for_observed(tags, tree, capture)?;
        let spawns = RefCell::new(SpawnPools::default());
        let properties = PropertyReader::new(&reader, &spawns);
        let mut sets = MissionPropertySets::default();
        crate::mission_property_sources::visit(tree.root(), capture, |level, params| {
            let Some(source) = links.source(params, capture)? else {
                return Ok(());
            };
            if sets.contains(source.guid) {
                return Ok(());
            }
            let values = properties.source_properties(source.parameters, source.values)?;
            let body = capture.record_field(source.parameters, source.value, &source.location)?;
            sets.insert_subject(
                admission.subject().clone(),
                MissionPropertySet {
                    guid: source.guid,
                    record_guid: CatalogGuid(tree.guid()),
                    record_path: tree.record_path(),
                    source_type: tree.type_name(),
                    source_location: source.location,
                    level,
                    properties: values,
                },
                body,
            )?;
            Ok(())
        })?;
        Ok(Self {
            links,
            capture,
            spawns: spawns.into_inner(),
            sets,
        })
    }

    /// Returns authored handler, contract and sub-contract set links in that order.
    pub(crate) fn links(
        &self,
        handler: &'r StructValue<'f>,
        contract: &'r StructValue<'f>,
        sub: Option<&'r StructValue<'f>>,
    ) -> Result<Vec<CatalogGuid>, ReadError> {
        let links = self.links.row(handler, contract, sub, self.capture)?;
        // The source walk covers every scope that can contribute a derived row.
        if links.iter().any(|&guid| !self.sets.contains(guid)) {
            return Err(CatalogError::from(ExportAccountingError::ConflictingSourceDatum).into());
        }
        Ok(links)
    }

    /// Returns canonical rows and any spawn definitions referenced by their typed values.
    pub(crate) fn finish(self) -> (MissionPropertySets<'f>, SpawnPools<'f>) {
        (self.sets, self.spawns)
    }
}
