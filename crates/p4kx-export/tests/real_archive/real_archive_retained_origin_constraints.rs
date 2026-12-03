// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;
use std::collections::HashSet;

use serde_json::Value;

use super::TestResult;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct ContributorCounts {
    pub(super) uses: usize,
    pub(super) inputs: usize,
    pub(super) nonlocalized: usize,
}

#[derive(Default)]
pub(super) struct NonlocalizedOrigins(RefCell<HashSet<String>>);

impl NonlocalizedOrigins {
    pub(super) fn record(&self, references: &HashSet<&str>) {
        let mut constrained = self.0.borrow_mut();
        for &reference in references {
            if !constrained.contains(reference) {
                constrained.insert(reference.to_owned());
            }
        }
    }

    pub(super) fn len(&self) -> usize {
        self.0.borrow().len()
    }

    pub(super) fn verify(&self, id: &str, row: &Value) -> TestResult {
        if self.0.borrow().contains(id)
            && matches!(
                row.pointer("/location/type").and_then(Value::as_str),
                None | Some("localizationLookup" | "opaque")
            )
        {
            return Err(
                "a nonlocalized row has a localization lookup or unknown source coordinate".into(),
            );
        }
        Ok(())
    }
}
