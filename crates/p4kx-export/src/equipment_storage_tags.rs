// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};

use p4kx_extraction::{CancelToken, SourcedValue};
use serde::Serialize;

use super::{Key, key};
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_queries::tags::{TagDeclarationRows, TagDefinition, TagRoots};
use crate::catalog_queries::{DatasetAvailability, DefinitionStatus};
use crate::catalog_query_session::checkpoint;
use crate::catalog_record_reference::CatalogRecordReference;
use crate::{CatalogError, ExportAccountingError};

type References = SourcedValue<Vec<SourcedValue<CatalogRecordReference>>>;

/// An exact incoming slot from another Tag or a Tag database root list.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct StorageTagEdge<'row, 'source> {
    /// Physical owner of the original reference.
    pub owner: &'row CanonicalRecordHeader<'source>,
    /// Zero-based slot in the original children or roots array.
    pub ordinal: usize,
    /// Original reference in its selected evidence mode.
    pub reference: &'row SourcedValue<CatalogRecordReference>,
}

/// One reachable Tag. Follow every parent edge to reconstruct all branches.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct StorageTag<'row, 'source> {
    /// Original physical Tag identity.
    pub source: &'row CanonicalRecordHeader<'source>,
    /// Authored segment, independent of its position in any path.
    pub name: &'row SourcedValue<&'source str>,
    /// Whether the entity itself declares this Tag.
    pub direct: bool,
    /// Every physical parent slot, including repeats and cycles.
    pub parents: &'row [StorageTagEdge<'row, 'source>],
    /// Every database slot that lists this Tag as a root.
    pub roots: &'row [StorageTagEdge<'row, 'source>],
}

struct Node<'row, 'source> {
    definition: &'row TagDefinition<'source>,
    parents: Vec<StorageTagEdge<'row, 'source>>,
    roots: Vec<StorageTagEdge<'row, 'source>>,
}

pub(super) struct Graph<'row, 'source> {
    nodes: HashMap<Key, Node<'row, 'source>>,
    pub(super) tag_availability: DatasetAvailability,
    pub(super) root_availability: DatasetAvailability,
    pub(super) unresolved: usize,
}

pub(super) fn target(reference: &SourcedValue<CatalogRecordReference>) -> Option<Key> {
    let link = reference.value()?;
    if !matches!(link.status(), DefinitionStatus::Present) {
        return None;
    }
    Some((
        link.guid().into_value()?,
        *link.target_record_index().value()?,
    ))
}

impl<'row, 'source> Graph<'row, 'source> {
    pub(super) fn new(
        definitions: Option<&'row TagDeclarationRows<TagDefinition<'source>>>,
        roots: Option<&'row TagDeclarationRows<TagRoots<'source>>>,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        let definitions = definitions.ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let roots = roots.ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let mut graph = Self {
            nodes: HashMap::with_capacity(definitions.rows.len()),
            tag_availability: definitions.availability,
            root_availability: roots.availability,
            unresolved: 0,
        };
        for definition in &definitions.rows {
            checkpoint(cancel)?;
            if let Some(id) = key(definition.source()) {
                graph.nodes.insert(
                    id,
                    Node {
                        definition,
                        parents: Vec::new(),
                        roots: Vec::new(),
                    },
                );
            }
        }
        for definition in &definitions.rows {
            graph.index(definition.source(), definition.children(), false, cancel)?;
        }
        for root in &roots.rows {
            graph.index(root.source(), root.tags(), true, cancel)?;
        }
        Ok(graph)
    }

    fn index(
        &mut self,
        owner: &'row CanonicalRecordHeader<'source>,
        references: &'row References,
        root: bool,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        for (ordinal, reference) in references.value().into_iter().flatten().enumerate() {
            checkpoint(cancel)?;
            let Some(node) = target(reference).and_then(|key| self.nodes.get_mut(&key)) else {
                self.unresolved = self
                    .unresolved
                    .checked_add(1)
                    .ok_or(ExportAccountingError::CounterOverflow)?;
                continue;
            };
            let edges = if root {
                &mut node.roots
            } else {
                &mut node.parents
            };
            edges.push(StorageTagEdge {
                owner,
                ordinal,
                reference,
            });
        }
        Ok(())
    }

    pub(super) fn ancestors(
        &self,
        references: &References,
        cancel: Option<&CancelToken>,
    ) -> Result<Vec<StorageTag<'_, 'source>>, CatalogError> {
        let mut pending: Vec<_> = references
            .value()
            .into_iter()
            .flatten()
            .filter_map(target)
            .collect();
        let direct: HashSet<_> = pending.iter().copied().collect();
        pending.reverse();
        let mut seen = HashSet::new();
        let mut result = Vec::new();
        while let Some(id) = pending.pop() {
            checkpoint(cancel)?;
            if !seen.insert(id) {
                continue;
            }
            if let Some(node) = self.nodes.get(&id) {
                pending.extend(node.parents.iter().rev().filter_map(|edge| key(edge.owner)));
                result.push(StorageTag {
                    source: node.definition.source(),
                    name: node.definition.tag_name(),
                    direct: direct.contains(&id),
                    parents: &node.parents,
                    roots: &node.roots,
                });
            }
        }
        Ok(result)
    }
}
