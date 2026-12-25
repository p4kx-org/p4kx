// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::mem;
use std::sync::Arc;

use rayon::iter::Either;
use schemars::JsonSchema;
use serde::{Serialize, Serializer};
use thiserror::Error;

use crate::{FieldOrigin, FieldPath};

/// Immediate per-value origins addressed inside one complete unchanged output record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(transparent)]
pub struct FieldOrigins {
    #[schemars(with = "BTreeMap<FieldPath, FieldOrigin>")]
    entries: Entries,
}

/// Shares equal field paths across completed records in one projection.
#[derive(Debug, Default)]
pub struct FieldPathPool {
    paths: HashSet<Arc<FieldPath>>,
}

#[derive(Clone)]
enum Entries {
    Owned(BTreeMap<FieldPath, FieldOrigin>),
    Shared(Vec<SharedField>),
}

#[derive(Clone)]
struct SharedField {
    path: Arc<FieldPath>,
    origin: FieldOrigin,
}

/// A field-origin companion cannot be represented without ambiguous ownership.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum FieldOriginsError {
    /// An output field was assigned conflicting origin ownership.
    #[error("field origin is already present")]
    DuplicateField,
}

impl FieldOrigins {
    /// Starts an empty field-addressed companion without asserting source coverage.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: Entries::Owned(BTreeMap::new()),
        }
    }

    /// Adds one already-derived shared origin without replacing existing field ownership.
    ///
    /// # Errors
    /// Returns an error when the same field already has an origin owner.
    pub fn insert(
        &mut self,
        path: FieldPath,
        origin: FieldOrigin,
    ) -> Result<(), FieldOriginsError> {
        match &mut self.entries {
            Entries::Owned(entries) => {
                let Entry::Vacant(slot) = entries.entry(path) else {
                    return Err(FieldOriginsError::DuplicateField);
                };
                slot.insert(origin);
            }
            Entries::Shared(entries) => {
                let Err(index) = SharedField::search(entries, &path) else {
                    return Err(FieldOriginsError::DuplicateField);
                };
                entries.insert(
                    index,
                    SharedField {
                        path: Arc::new(path),
                        origin,
                    },
                );
            }
        }
        Ok(())
    }

    /// Returns the immediate origin at an exact field path.
    #[must_use]
    pub fn get(&self, path: &FieldPath) -> Option<&FieldOrigin> {
        match &self.entries {
            Entries::Owned(entries) => entries.get(path),
            Entries::Shared(entries) => {
                let index = SharedField::search(entries, path).ok()?;
                Some(&entries.get(index)?.origin)
            }
        }
    }

    /// Iterates stable escaped field paths and their already-materialized shared origins.
    pub fn iter(&self) -> impl Iterator<Item = (&FieldPath, &FieldOrigin)> {
        self.entries.iter()
    }
}

impl FieldPathPool {
    /// Packs a completed map in path order, retaining one key per distinct path until pool drop.
    /// Compacted maps outlive the pool, accept linear-time inserts and skip repeat compaction.
    pub fn compact(&mut self, fields: &mut FieldOrigins) {
        let Entries::Owned(entries) = &mut fields.entries else {
            return;
        };
        let mut shared = Vec::with_capacity(entries.len());
        for (path, origin) in mem::take(entries) {
            shared.push(SharedField {
                path: self.intern(path),
                origin,
            });
        }
        fields.entries = Entries::Shared(shared);
    }

    fn intern(&mut self, path: FieldPath) -> Arc<FieldPath> {
        if let Some(shared) = self.paths.get(&path) {
            return Arc::clone(shared);
        }
        let shared = Arc::new(path);
        self.paths.insert(Arc::clone(&shared));
        shared
    }
}

impl SharedField {
    fn search(entries: &[Self], path: &FieldPath) -> Result<usize, usize> {
        entries.binary_search_by_key(&path, |field| field.path.as_ref())
    }
}

impl Entries {
    fn iter(&self) -> impl ExactSizeIterator<Item = (&FieldPath, &FieldOrigin)> {
        match self {
            Self::Owned(entries) => Either::Left(entries.iter()),
            Self::Shared(entries) => Either::Right(
                entries
                    .iter()
                    .map(|field| (field.path.as_ref(), &field.origin)),
            ),
        }
    }
}

impl Default for FieldOrigins {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for Entries {
    fn eq(&self, other: &Self) -> bool {
        self.iter().eq(other.iter())
    }
}

impl Eq for Entries {}

impl fmt::Debug for Entries {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_map().entries(self.iter()).finish()
    }
}

impl Serialize for Entries {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.iter())
    }
}
