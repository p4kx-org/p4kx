// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::LoadoutTargetGuid;
use p4kx_dataforge::Guid;

use crate::plan::Plan;
use crate::{LoadoutError, MAX_LOADOUT_DEPTH};

/// The Entities on the current branch, nested Loadout levels and changes being applied.
pub(crate) struct Walk {
    pub(crate) ancestors: Vec<Guid>,
    pub(crate) nesting: usize,
    pub(crate) plan: Option<Plan>,
    pub(crate) interrupted: bool,
}

impl Walk {
    pub(crate) fn new(root: Guid, plan: Option<Plan>) -> Self {
        Self {
            ancestors: vec![root],
            nesting: 0,
            plan,
            interrupted: false,
        }
    }

    pub(crate) const fn interrupt_if(&mut self, stopped: bool) -> bool {
        self.interrupted |= stopped;
        self.interrupted
    }

    /// Steps into the port `name` for the changes.
    pub(crate) fn enter(&mut self, name: &str) {
        if let Some(plan) = self.plan.as_mut() {
            plan.enter(name);
        }
    }

    /// Steps out of the port entered last.
    pub(crate) fn leave(&mut self) {
        if let Some(plan) = self.plan.as_mut() {
            plan.leave();
        }
    }

    /// Tells the changes that the Entity at the port entered last is not expanded.
    pub(crate) fn stopped_here(&mut self) {
        if let Some(plan) = self.plan.as_mut() {
            plan.stopped_here();
        }
    }

    /// Returns whether the Entity being built is the root of the tree.
    pub(crate) const fn is_root(&self) -> bool {
        self.ancestors.len() == 1
    }

    /// Returns the depth of the current branch: attached Entities plus nested Loadout levels.
    pub(crate) const fn depth(&self) -> usize {
        self.ancestors.len().saturating_add(self.nesting)
    }

    /// Returns why the Entity `guid` may not be attached below the current branch, if it may not.
    pub(crate) fn limit(&self, guid: Guid, refines_parent: bool) -> Option<LoadoutError> {
        if self.ancestors.contains(&guid)
            && !(refines_parent && self.ancestors.last() == Some(&guid))
        {
            Some(LoadoutError::Cycle {
                guid: LoadoutTargetGuid::unbound(guid),
            })
        } else if self.depth() > MAX_LOADOUT_DEPTH {
            Some(LoadoutError::TooDeep)
        } else {
            None
        }
    }
}
