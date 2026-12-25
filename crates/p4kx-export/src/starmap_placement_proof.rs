// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::iter;
use std::sync::Arc;

use p4kx_extraction::{EvidenceMode, SharedFieldOrigin, SourceUse, SourceUseRole, SourceUses};

use super::terrain::RadiusProof;
use crate::CatalogError;
use crate::catalog_read::original::AuthoredEntryPath;

#[path = "starmap_child_origins.rs"]
mod child_origins;
pub(crate) use child_origins::{ChildNames, ChildOrigins};

#[derive(Debug)]
pub(crate) struct PlacementStep {
    pub(crate) preceding: Option<Arc<Self>>,
    pub(crate) via: Option<AuthoredEntryPath>,
    pub(crate) child: Arc<ChildOrigins>,
    pub(crate) has_record: bool,
}

impl Drop for PlacementStep {
    fn drop(&mut self) {
        let mut preceding = self.preceding.take();
        while let Some(mut step) = preceding.and_then(Arc::into_inner) {
            preceding = step.preceding.take();
        }
    }
}

impl PlacementStep {
    pub(crate) fn steps(&self) -> impl Iterator<Item = &Self> {
        iter::successors(Some(self), |step| step.preceding.as_deref())
    }

    pub(crate) fn child_index(&self) -> u32 {
        self.child.node.index()
    }

    pub(crate) fn selection(&self, uses: &mut Vec<SourceUse>) -> Result<bool, CatalogError> {
        uses.push(self.child.proof()?.list.selected()?);
        uses.push(self.child.node.selected()?);
        if let Some(via) = &self.via {
            let (selectors, known) = via.selector_inputs()?;
            uses.extend(selectors);
            return Ok(known && self.original_complete());
        }
        Ok(self.original_complete())
    }

    pub(crate) fn original_complete(&self) -> bool {
        self.child.complete()
    }

    pub(crate) fn record_ancestor_uses(
        &self,
        uses: &mut Vec<SourceUse>,
    ) -> Result<(), CatalogError> {
        append_record_ancestors(self.steps(), uses)
    }

    pub(crate) fn position(&self, role: SourceUseRole) -> Result<SourceUse, CatalogError> {
        self.child.proof()?.position.observe(role)
    }

    pub(crate) fn rotation(&self, role: SourceUseRole) -> Result<SourceUse, CatalogError> {
        self.child.proof()?.rotation.observe(role)
    }

    pub(crate) fn position_uses(&self) -> Result<Vec<SourceUse>, CatalogError> {
        let mut uses = vec![self.position(SourceUseRole::Conversion)?];
        for step in self.steps().skip(1) {
            uses.push(step.position(SourceUseRole::Conversion)?);
            uses.push(step.rotation(SourceUseRole::Conversion)?);
        }
        Ok(uses)
    }
}

/// Observes the source selectors for one reached container route.
pub(crate) fn container_route_uses(
    root_inputs: &[SourceUse],
    route: Option<&PlacementStep>,
    declared: Option<&AuthoredEntryPath>,
) -> Result<(Vec<SourceUse>, bool), CatalogError> {
    let mut inputs = root_inputs.to_vec();
    let mut complete = true;
    for step in route.into_iter().flat_map(PlacementStep::steps) {
        complete &= step.selection(&mut inputs)?;
    }
    if let Some(declared) = declared {
        let (selectors, known) = declared.selector_inputs()?;
        inputs.extend(selectors);
        complete &= known;
    }
    Ok((inputs, complete))
}

/// Original route selectors and transform inputs for an emitted occurrence.
#[derive(Default)]
pub(crate) struct RouteInputs {
    pub(crate) selection: Vec<SourceUse>,
    pub(crate) complete: bool,
    pub(crate) local_position: Option<SourceUse>,
    pub(crate) local_rotation: Option<SourceUse>,
    pub(crate) world_position: Vec<SourceUse>,
    pub(crate) world_rotation: Vec<SourceUse>,
}

impl RouteInputs {
    pub(crate) fn observe(
        sources: &SourceUses,
        root: &[SourceUse],
        route: Option<&PlacementStep>,
        declared: Option<&AuthoredEntryPath>,
        descriptor: Option<&SourceUse>,
    ) -> Result<Self, CatalogError> {
        if sources.evidence_mode() == EvidenceMode::ValuesOnly {
            return Ok(Self::default());
        }
        let Some(last) = route else {
            let (mut selection, complete) = container_route_uses(root, None, declared)?;
            selection.extend(descriptor.cloned());
            return Ok(Self {
                selection,
                complete,
                local_position: descriptor.cloned(),
                local_rotation: descriptor.cloned(),
                ..Self::default()
            });
        };
        let mut inputs = Self::world(sources, root, last, declared)?;
        inputs.local_position = Some(last.position(SourceUseRole::Payload)?);
        inputs.local_rotation = Some(last.rotation(SourceUseRole::Payload)?);
        Ok(inputs)
    }

    pub(crate) fn world(
        sources: &SourceUses,
        root: &[SourceUse],
        last: &PlacementStep,
        declared: Option<&AuthoredEntryPath>,
    ) -> Result<Self, CatalogError> {
        if sources.evidence_mode() == EvidenceMode::ValuesOnly {
            return Ok(Self::default());
        }
        let (selection, complete) = container_route_uses(root, Some(last), declared)?;
        Ok(Self {
            selection,
            complete,
            world_position: last.position_uses()?,
            world_rotation: last
                .steps()
                .map(|step| step.rotation(SourceUseRole::Conversion))
                .collect::<Result<_, _>>()?,
            ..Self::default()
        })
    }
}

/// The actual root choice and ordered Child route of one placement occurrence.
#[derive(Debug, Clone)]
pub(crate) struct PlacementProof {
    pub(crate) root: Arc<[SourceUse]>,
    pub(crate) last: Arc<PlacementStep>,
    pub(crate) radius: Option<Arc<RadiusProof>>,
}

#[derive(Debug)]
pub(crate) enum PlacementEvidence {
    Selected(PlacementProof),
    Ambiguous(Arc<[PlacementProof; 2]>),
}

impl PlacementEvidence {
    pub(crate) fn shared(
        &self,
        sources: &SourceUses,
        owner: Option<SourceUse>,
    ) -> Result<SharedFieldOrigin, CatalogError> {
        let mut uses = Vec::new();
        uses.extend(owner);
        let complete = match self {
            Self::Selected(proof) => proof.route_uses(&mut uses)?,
            Self::Ambiguous(pair) => {
                let mut complete = true;
                for proof in pair.iter() {
                    complete &= proof.route_uses(&mut uses)?;
                    uses.extend(proof.position_uses()?);
                }
                complete
            }
        };
        Ok(sources.shared_origin(&uses, complete))
    }

    pub(crate) fn parent_selection_inputs(&self) -> Result<Vec<SourceUse>, CatalogError> {
        let Self::Selected(proof) = self else {
            return Ok(Vec::new());
        };
        let mut uses = Vec::new();
        for step in proof.last.steps() {
            uses.push(step.position(SourceUseRole::Selector)?);
            uses.push(step.rotation(SourceUseRole::Selector)?);
        }
        Ok(uses)
    }

    pub(crate) fn parent_complete(&self) -> bool {
        let complete =
            |proof: &PlacementProof| proof.last.steps().all(PlacementStep::original_complete);
        match self {
            Self::Selected(proof) => complete(proof),
            Self::Ambiguous(pair) => pair.iter().all(complete),
        }
    }

    pub(crate) fn uses(&self, field: PlacementField) -> Result<Vec<SourceUse>, CatalogError> {
        match self {
            Self::Selected(proof) => proof.uses(field),
            Self::Ambiguous(_) => Ok(Vec::new()),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum PlacementField {
    System,
    Entity,
    Parent,
    Position,
}

impl PlacementProof {
    fn route_uses(&self, uses: &mut Vec<SourceUse>) -> Result<bool, CatalogError> {
        uses.extend_from_slice(&self.root);
        let mut complete = true;
        for step in self.last.steps() {
            complete &= step.selection(uses)?;
        }
        uses.push(self.last.child.record_selector()?);
        Ok(complete)
    }

    fn uses(&self, field: PlacementField) -> Result<Vec<SourceUse>, CatalogError> {
        match field {
            PlacementField::System => Ok(Vec::new()),
            PlacementField::Entity => Ok(vec![
                self.last
                    .child
                    .proof()?
                    .entity
                    .observe(SourceUseRole::Payload)?,
            ]),
            PlacementField::Parent => self.parent_uses(),
            PlacementField::Position => self.position_uses(),
        }
    }

    fn parent_uses(&self) -> Result<Vec<SourceUse>, CatalogError> {
        let mut uses = Vec::new();
        append_record_ancestors(self.last.steps().skip(1), &mut uses)?;
        Ok(uses)
    }

    fn position_uses(&self) -> Result<Vec<SourceUse>, CatalogError> {
        self.last.position_uses()
    }
}

fn append_record_ancestors<'route>(
    steps: impl Iterator<Item = &'route PlacementStep>,
    uses: &mut Vec<SourceUse>,
) -> Result<(), CatalogError> {
    for step in steps {
        let role = if step.has_record {
            SourceUseRole::Conversion
        } else {
            SourceUseRole::Selector
        };
        uses.push(step.child.proof()?.record.observe(role)?);
        if step.has_record {
            break;
        }
    }
    Ok(())
}
