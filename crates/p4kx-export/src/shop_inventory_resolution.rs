// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};

use p4kx_extraction::{EvidenceMode, SourceUse, SourceValue, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use crate::catalog_read::original::{
    AuthoredEntryPath, EntryCapture, OriginalDatum, PhysicalEntryRef,
};
use crate::schema_fields::{compact_string_enum, every_field_required};
use crate::shop_containers::{Component, Containers, Inventory};
use crate::shop_inventories::{self, Inventories, ItemList};
#[path = "shop_inventory_candidate.rs"]
mod candidates;

use crate::shop_inventory_file::InventoryFileEvidence;
use crate::shop_prefabs::Prefabs;
use crate::shop_registry::RegistryShop;
use crate::{CatalogError, ExportAccountingError, HealthText};
use candidates::CapturedCandidates;
pub use candidates::InventoryCandidate;

/// One actual shop's inventory declaration and resolution.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ShopInventoryResolution {
    pub(crate) shop_key: SourcedValue<String>,
    status: SourcedValue<ResolutionStatus>,
    candidates: SourcedValue<Vec<SourcedValue<InventoryCandidate>>>,
    physical_targets: SourcedValue<Vec<SourcedValue<PhysicalEntryRef>>>,
    #[serde(skip)]
    verified_no_observed_declaration: bool,
}

impl ShopInventoryResolution {
    /// Borrows the normalized full registry ID chain.
    #[must_use]
    pub const fn shop_key(&self) -> &SourcedValue<String> {
        &self.shop_key
    }

    /// Borrows the resolution outcome and its observed source evidence.
    #[must_use]
    pub const fn status(&self) -> &SourcedValue<ResolutionStatus> {
        &self.status
    }

    /// Borrows the original declaration occurrences contributing to resolution.
    #[must_use]
    pub const fn candidates(&self) -> &SourcedValue<Vec<SourcedValue<InventoryCandidate>>> {
        &self.candidates
    }

    /// Borrows the physical Archive candidates contributing to resolution.
    #[must_use]
    pub const fn physical_targets(&self) -> &SourcedValue<Vec<SourcedValue<PhysicalEntryRef>>> {
        &self.physical_targets
    }

    /// Reports a registry owner with no observation in the complete declaration survey.
    pub(crate) const fn has_verified_no_observed_declaration(&self) -> bool {
        self.verified_no_observed_declaration
    }
}

/// Resolution of an offline inventory declaration against observed source Entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = compact_string_enum, extend("x-p4kx-vocabularyClass" = "control"))]
#[non_exhaustive]
pub enum ResolutionStatus {
    /// The unique target supplied a usable offline list.
    Resolved,
    /// The original declaration names a recognized placeholder.
    Placeholder,
    /// Multiple declarations or physical targets could resolve the inventory.
    Ambiguous,
    /// The target was absent from a complete directory.
    Missing,
    /// The selected target could not supply a readable offline list.
    Unreadable,
    /// The unique physical target had an empty payload.
    EmptySource,
    /// The observations did not establish a determination.
    Unscanned,
    /// A shop component was observed without an inventory declaration.
    NoDeclaredFile,
}

#[path = "shop_inventory_compatibility_cells.rs"]
mod compatibility_cells;
pub(crate) use compatibility_cells::ShopInventoryCells;

pub(crate) struct InventoryResolver<'read, 'input> {
    containers: &'read Containers,
    inventories: &'read Inventories,
    lists: &'read HashMap<&'read str, ItemList>,
    prefabs: &'read Prefabs,
    capture: &'read EntryCapture<'input>,
    declaration_complete: bool,
}

struct Decision<'read> {
    status: ResolutionStatus,
    files: TargetFiles<'read>,
    complete: bool,
}

#[derive(Clone, Copy)]
enum TargetFiles<'read> {
    None,
    Stem(&'read [InventoryFileEvidence]),
    Candidates,
}

#[derive(Default)]
struct Targets {
    references: Vec<SourcedValue<PhysicalEntryRef>>,
    uses: Vec<SourceUse>,
}

impl Targets {
    fn append(
        &mut self,
        files: &[InventoryFileEvidence],
        capture: &EntryCapture<'_>,
    ) -> Result<(), CatalogError> {
        self.references
            .try_reserve(files.len())
            .map_err(CatalogError::SourceUseAllocation)?;
        for file in files {
            let reference = file.reference(capture)?;
            let (uses, _) = reference.contributions();
            candidates::extend(&mut self.uses, uses)?;
            self.references
                .push(reference.into_cell(capture.source_uses()));
        }
        Ok(())
    }
}

impl<'read, 'input> InventoryResolver<'read, 'input> {
    pub(crate) const fn new(
        containers: &'read Containers,
        inventories: &'read Inventories,
        lists: &'read HashMap<&'read str, ItemList>,
        prefabs: &'read Prefabs,
        capture: &'read EntryCapture<'input>,
        declaration_complete: bool,
    ) -> Self {
        Self {
            containers,
            inventories,
            lists,
            prefabs,
            capture,
            declaration_complete,
        }
    }

    pub(crate) fn row(
        &self,
        registry: &RegistryShop,
        shop_key: &str,
        entity_guid: &str,
    ) -> Result<ShopInventoryResolution, CatalogError> {
        let key = (self.capture.source_uses().evidence_mode() == EvidenceMode::Checked)
            .then(|| {
                let authored = registry
                    .id
                    .authored()
                    .ok_or(ExportAccountingError::UnboundHealthSubject)?;
                AuthoredEntryPath::derived(self.capture, &[authored], shop_key)?
                    .retain_in(self.capture)
            })
            .transpose()?;
        let observation = self.containers.inventory_observations(entity_guid);
        let mut captured =
            CapturedCandidates::read(observation, self.capture, self.declaration_complete)?;
        let rejected = self.prefabs.rejected.get(entity_guid);
        if let Some(rejected) = rejected {
            captured.rejected(rejected, self.capture)?;
        }
        let decision = self.decide(entity_guid, observation.map(|(components, _)| components));
        let Some(key) = key else {
            return self.observed_row(shop_key, captured, &decision);
        };
        self.checked_row(
            &key,
            captured,
            &decision,
            observation.is_none() && rejected.is_none(),
        )
    }

    fn checked_row(
        &self,
        key: &OriginalDatum<HealthText>,
        mut captured: CapturedCandidates,
        decision: &Decision<'_>,
        no_declaration: bool,
    ) -> Result<ShopInventoryResolution, CatalogError> {
        let sources = self.capture.source_uses();
        let (key_uses, key_complete) = key.contributions();
        candidates::extend(&mut captured.uses, key_uses)?;
        let basis = sources.shared_origin(&captured.uses, captured.complete && key_complete);
        let verified_no_observed_declaration = decision.status == ResolutionStatus::Unscanned
            && self.declaration_complete
            && self.inventories.complete_directory()
            && key_complete
            && no_declaration;
        let Targets {
            references,
            mut uses,
        } = self.targets(decision.files, &captured.values)?;
        let from_candidates = matches!(decision.files, TargetFiles::Candidates);
        let target_complete =
            decision.complete && (!from_candidates || self.inventories.complete_directory());
        let physical_targets = sources.value_with_shared_origin(
            SourceValue::Present(references),
            &basis,
            &uses,
            target_complete,
        )?;
        if from_candidates {
            uses.clear();
        }
        decision.add_content(&mut uses)?;
        let status = sources.value_with_shared_origin(
            SourceValue::Present(decision.status),
            &basis,
            &uses,
            decision.complete,
        )?;
        Ok(ShopInventoryResolution {
            shop_key: candidates::text_cell(key, sources)?,
            status,
            candidates: sources.value_with_shared_origin(
                SourceValue::Present(captured.values),
                &basis,
                &[],
                true,
            )?,
            physical_targets,
            verified_no_observed_declaration,
        })
    }

    fn observed_row(
        &self,
        key: &str,
        captured: CapturedCandidates,
        decision: &Decision<'_>,
    ) -> Result<ShopInventoryResolution, CatalogError> {
        let sources = self.capture.source_uses();
        let targets = self.targets(decision.files, &captured.values)?;
        Ok(ShopInventoryResolution {
            shop_key: sources.value(SourceValue::Present(key.to_owned()), &[], false),
            status: sources.value(SourceValue::Present(decision.status), &[], false),
            candidates: sources.value(SourceValue::Present(captured.values), &[], false),
            physical_targets: sources.value(SourceValue::Present(targets.references), &[], false),
            verified_no_observed_declaration: false,
        })
    }

    fn targets(
        &self,
        files: TargetFiles<'_>,
        candidates: &[SourcedValue<InventoryCandidate>],
    ) -> Result<Targets, CatalogError> {
        let mut targets = Targets::default();
        match files {
            TargetFiles::None => {}
            TargetFiles::Stem(files) => targets.append(files, self.capture)?,
            TargetFiles::Candidates => {
                let mut seen = HashSet::new();
                for candidate in candidates {
                    let Some(InventoryCandidate::File { stem, .. }) = candidate.value() else {
                        continue;
                    };
                    let stem = stem
                        .value()
                        .ok_or(ExportAccountingError::ConflictingSourceDatum)?
                        .as_str();
                    if seen.contains(stem) {
                        continue;
                    }
                    seen.try_reserve(1)
                        .map_err(CatalogError::SourceUseAllocation)?;
                    seen.insert(stem);
                    targets.append(self.inventories.files(stem), self.capture)?;
                }
            }
        }
        Ok(targets)
    }

    fn decide(&self, entity: &str, components: Option<&[Component]>) -> Decision<'read> {
        let status = match self.containers.inventory(entity) {
            Inventory::One(stem) => return self.file(stem),
            Inventory::Ambiguous => ResolutionStatus::Ambiguous,
            Inventory::None
                if components.is_some_and(|parts| parts.contains(&Component::NoFile)) =>
            {
                ResolutionStatus::NoDeclaredFile
            }
            Inventory::Unknown | Inventory::None => ResolutionStatus::Unscanned,
        };
        Decision {
            status,
            files: if status == ResolutionStatus::Ambiguous {
                TargetFiles::Candidates
            } else {
                TargetFiles::None
            },
            complete: status != ResolutionStatus::Unscanned,
        }
    }

    fn file(&self, stem: &str) -> Decision<'read> {
        let files = self.inventories.files(stem);
        let directory_complete = self.inventories.complete_directory();
        let status = if files.len() > 1 {
            ResolutionStatus::Ambiguous
        } else if shop_inventories::is_placeholder(stem) {
            ResolutionStatus::Placeholder
        } else {
            match self.lists.get(stem) {
                Some(ItemList::Items { .. }) if !files.is_empty() => ResolutionStatus::Resolved,
                Some(ItemList::Unreadable(_)) => ResolutionStatus::Unreadable,
                Some(ItemList::EmptySource(_)) if !files.is_empty() => {
                    ResolutionStatus::EmptySource
                }
                Some(ItemList::Missing) if directory_complete => ResolutionStatus::Missing,
                _ => ResolutionStatus::Unscanned,
            }
        };
        let complete = directory_complete
            && !matches!(
                status,
                ResolutionStatus::Unscanned | ResolutionStatus::Unreadable
            );
        Decision {
            status,
            files: TargetFiles::Stem(files),
            complete,
        }
    }
}

impl Decision<'_> {
    fn add_content(&self, uses: &mut Vec<SourceUse>) -> Result<(), CatalogError> {
        if !matches!(
            self.status,
            ResolutionStatus::Resolved | ResolutionStatus::EmptySource
        ) {
            return Ok(());
        }
        let TargetFiles::Stem([file]) = self.files else {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        };
        let content = file
            .content
            .as_ref()
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        candidates::extend(uses, std::slice::from_ref(content))
    }
}
