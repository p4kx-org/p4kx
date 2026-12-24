// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_assembly::audio::{TriggerHit, TriggerOccurrence, TriggerUserValues, TriggerUsers};
use p4kx_extraction::{DataForge, EvidenceMode, Record};

use crate::audio_shapes::EntitiesShape;
use crate::budget::Budget;
use crate::error::ToolError;

use super::header;
use crate::forge_origins::EvidenceError;

enum Index {
    Checked(TriggerUsers<Option<TriggerOccurrence>>),
    Values(TriggerUserValues),
}

pub(super) struct Users<'forge> {
    forge: &'forge DataForge<'forge>,
    index: Index,
    listed: usize,
}

impl<'forge> Users<'forge> {
    pub(super) fn new(
        forge: &'forge DataForge<'forge>,
        hits: &[TriggerHit<'_>],
        listed: usize,
        mode: EvidenceMode,
    ) -> Self {
        let wanted: HashSet<String> = hits
            .iter()
            .map(|hit| hit.trigger().name().to_ascii_lowercase())
            .collect();
        let filter = |name: &str| wanted.contains(name);
        let index = match mode {
            EvidenceMode::Checked => Index::Checked(TriggerUsers::build_positioned(forge, &filter)),
            EvidenceMode::ValuesOnly => Index::Values(TriggerUserValues::build(forge, &filter)),
        };
        Self {
            forge,
            index,
            listed,
        }
    }

    pub(super) const fn unreadable_records(&self) -> usize {
        match &self.index {
            Index::Checked(index) => index.unreadable_records(),
            Index::Values(index) => index.unreadable_records(),
        }
    }

    pub(super) const fn index(
        &self,
    ) -> Result<&TriggerUsers<Option<TriggerOccurrence>>, EvidenceError> {
        match &self.index {
            Index::Checked(index) => Ok(index),
            Index::Values(_) => Err(EvidenceError::MissingSurvey),
        }
    }

    pub(super) const fn record_count(&self) -> usize {
        self.forge.record_count()
    }

    pub(super) fn observed(
        &self,
        trigger: &str,
    ) -> Result<impl Iterator<Item = (Record<'forge>, Option<&TriggerOccurrence>)>, EvidenceError>
    {
        Ok(self
            .index()?
            .observed_entities(self.forge, trigger)
            .map(|(record, use_)| (record, use_.as_ref())))
    }

    pub(super) fn shape(&self, name: &str, text: &mut Budget) -> Result<EntitiesShape, ToolError> {
        match &self.index {
            Index::Checked(index) => {
                self.list(index.count(name), index.entities(self.forge, name), text)
            }
            Index::Values(index) => {
                self.list(index.count(name), index.entities(self.forge, name), text)
            }
        }
    }

    fn list(
        &self,
        count: usize,
        records: impl Iterator<Item = Record<'forge>>,
        text: &mut Budget,
    ) -> Result<EntitiesShape, ToolError> {
        Ok(EntitiesShape {
            count,
            listed: records
                .take(self.listed)
                .map(|record| header::reference(&record, text))
                .collect::<Result<_, _>>()?,
        })
    }
}
