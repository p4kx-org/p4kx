// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;

use super::{WeaponActionKind, WeaponActions};
use crate::{CatalogError, ExportAccountingError};

/// Scope of authored action occurrences for a projection.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActionScope {
    FireSlots,
    WithChildren,
}

#[derive(Clone, Copy)]
pub(in crate::catalog_v3) struct FireSlot<'read> {
    pub(in crate::catalog_v3) mode: u32,
    pub(in crate::catalog_v3) root: &'read SourcedValue<u32>,
    pub(in crate::catalog_v3) target: &'read SourcedValue<u32>,
}

impl WeaponActions<'_> {
    /// Visits roots in slot order and their owned descendants in discovery order.
    pub(in crate::catalog_v3) fn visit_fire_slots<'read>(
        &'read self,
        scope: ActionScope,
        mut visit: impl FnMut(FireSlot<'read>) -> Result<(), CatalogError>,
    ) -> Result<(), CatalogError> {
        let Some(slots) = self.fire_actions().value() else {
            return Ok(());
        };
        let mut children = Vec::new();
        for (index, root) in slots.iter().enumerate() {
            let mode = u32::try_from(index).map_err(|_| ExportAccountingError::CounterOverflow)?;
            let slot = FireSlot {
                mode,
                root,
                target: root,
            };
            visit(slot)?;
            if scope == ActionScope::WithChildren {
                self.enqueue_children(slot, &mut children)?;
            }
        }
        let mut next = 0;
        while let Some(&slot) = children.get(next) {
            visit(slot)?;
            self.enqueue_children(slot, &mut children)?;
            next += 1;
        }
        Ok(())
    }

    fn enqueue_children<'read>(
        &'read self,
        slot: FireSlot<'read>,
        children: &mut Vec<FireSlot<'read>>,
    ) -> Result<(), CatalogError> {
        let Some(&index) = slot.target.value() else {
            return Ok(());
        };
        let action = self
            .mode(index)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let mut enqueue = |target: &'read SourcedValue<u32>| {
            if let Some(&child) = target.value() {
                // Owned occurrences receive a fresh index after their parent.
                if child <= index || children.len() >= self.action_nodes().len() {
                    return Err(CatalogError::from(
                        ExportAccountingError::ConflictingSourceDatum,
                    ));
                }
                children.push(FireSlot { target, ..slot });
            }
            Ok(())
        };
        match action.kind() {
            WeaponActionKind::Sequence(sequence) => {
                for entry in sequence.sequence_entries().value().into_iter().flatten() {
                    if let Some(entry) = entry.value() {
                        enqueue(entry.weapon_action())?;
                    }
                }
            }
            WeaponActionKind::Parallel(parallel) => {
                for child in parallel.weapon_actions().value().into_iter().flatten() {
                    enqueue(child)?;
                }
            }
            WeaponActionKind::Conditional(condition)
            | WeaponActionKind::DynamicConditional(condition) => {
                for entry in condition
                    .conditional_weapon_actions()
                    .value()
                    .into_iter()
                    .flatten()
                {
                    if let Some(entry) = entry.value() {
                        enqueue(entry.weapon_action())?;
                    }
                }
                enqueue(condition.default_weapon_action())?;
            }
            WeaponActionKind::Toggle(toggle) => enqueue(toggle.weapon_action())?,
            WeaponActionKind::Charged(charge) => enqueue(charge.weapon_action())?,
            _ => {}
        }
        Ok(())
    }
}
