// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourceValueState;
use serde::Serialize;

use super::ReducedError;
use super::cell::{self, Cell};
use super::entities::ITEMS;
use super::record_identity::{self, RecordIdentity, Variant};
use crate::default_mount_editability::{DefaultMountEditability, DefaultMountIndex};
use crate::item::Item as CanonicalItem;
use crate::{ItemClass, Playability};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Item<'source> {
    #[serde(flatten)]
    identity: RecordIdentity<'source>,
    #[serde(rename = "itemClass")]
    class: Cell<&'source ItemClass>,
    playability: Cell<&'source Playability>,
    variant_of: Cell<Variant<'source>>,
    default_mount_editability: Cell<DefaultMountEditability>,
}

impl<'source> Item<'source> {
    /// Projects one physical Item with its observed vehicle mount counts.
    pub(super) fn read(
        item: &'source CanonicalItem<'source>,
        mounts: &mut DefaultMountIndex,
    ) -> Result<Self, ReducedError> {
        let source = item.source();
        let header = source.source();
        let record = header.record_index();
        let guid = &header.guid;
        let (counts, mount_encryption) = mounts.take_reduced(
            *record.value().ok_or(ReducedError::IncompleteScope(ITEMS))?,
            *guid.value().ok_or(ReducedError::IncompleteScope(ITEMS))?,
        )?;
        let identity_encryption = cell::merge_encryption(
            record.origin().contains_encrypted_source(),
            guid.origin().contains_encrypted_source(),
        );
        Ok(Self {
            identity: header.into(),
            class: source.item_class().into(),
            playability: source.playability().into(),
            variant_of: record_identity::variant(item.variant_of()),
            default_mount_editability: Cell {
                state: SourceValueState::Present,
                value: Some(counts),
                contains_encrypted_source: cell::merge_encryption(
                    identity_encryption,
                    mount_encryption,
                ),
            },
        })
    }
}
