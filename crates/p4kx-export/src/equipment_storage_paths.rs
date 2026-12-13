// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};

use p4kx_extraction::CancelToken;

use super::{ItemStorageRow, Key, StorageTag, key, tags};
use crate::CatalogError;
use crate::catalog_query_session::checkpoint;

/// Why a branch of the original Tag hierarchy ends here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StoragePathEnd {
    /// A database lists the final node as a root. Other parent paths may also exist.
    ListedRoot,
    /// No parent or database slot was found in the observed graph.
    UnlistedRoot,
    /// The last node repeats an earlier node on the same branch.
    Cycle,
    /// The next reference could not be resolved, including a missing direct Tag.
    Unresolved,
}

enum Step {
    Enter(Option<Key>),
    Leave(Key),
}

impl ItemStorageRow<'_, '_, '_, '_> {
    /// Visits paths from each direct Tag towards its roots in physical slot order.
    ///
    /// Repeated edges yield repeated paths. Root slots remain on the terminal node.
    /// An unresolved direct reference yields an empty path. Path counts can be exponential.
    ///
    /// # Errors
    /// Returns cancellation or visitor errors. A visitor can stop at its own path budget.
    pub fn visit_tag_paths<E: From<CatalogError>>(
        &self,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(StoragePathEnd, &[&StorageTag<'_, '_>]) -> Result<(), E>,
    ) -> Result<(), E> {
        checkpoint(cancel)?;
        let nodes: HashMap<_, _> = self
            .hierarchy
            .iter()
            .filter_map(|node| Some((key(node.source)?, node)))
            .collect();
        let mut steps: Vec<_> = self
            .item
            .tags
            .value()
            .into_iter()
            .flatten()
            .rev()
            .map(|slot| Step::Enter(tags::target(slot)))
            .collect();
        let mut path = Vec::new();
        let mut active = HashSet::new();
        while let Some(step) = steps.pop() {
            checkpoint(cancel)?;
            let id = match step {
                Step::Leave(id) => {
                    active.remove(&id);
                    path.pop();
                    continue;
                }
                Step::Enter(id) => id,
            };
            let Some((id, node)) = id.and_then(|id| Some((id, *nodes.get(&id)?))) else {
                visit(StoragePathEnd::Unresolved, &path)?;
                continue;
            };
            path.push(node);
            if !active.insert(id) {
                visit(StoragePathEnd::Cycle, &path)?;
                path.pop();
                continue;
            }
            if !node.roots.is_empty() {
                visit(StoragePathEnd::ListedRoot, &path)?;
            } else if node.parents.is_empty() {
                visit(StoragePathEnd::UnlistedRoot, &path)?;
            }
            steps.push(Step::Leave(id));
            steps.extend(
                node.parents
                    .iter()
                    .rev()
                    .map(|edge| Step::Enter(key(edge.owner))),
            );
        }
        Ok(())
    }
}
