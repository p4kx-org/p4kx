// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

#[path = "tag_capture.rs"]
mod capture;
#[path = "tag_contract.rs"]
mod contract;
#[path = "tag_declaration.rs"]
mod declaration;
#[path = "tag_dependent_origins.rs"]
pub(crate) mod dependent_origins;
#[path = "tag_diagnostics.rs"]
mod diagnostics;
#[path = "entity_tag_read.rs"]
mod entities;
#[path = "tag_field_read.rs"]
mod fields;
#[path = "tag_header.rs"]
mod header;
#[path = "tag_path_capture.rs"]
mod path_capture;
#[path = "tag_path_row.rs"]
mod path_row;
#[path = "tag_path_value.rs"]
mod tag_path_value;

pub use capture::OriginalTagPath;
pub(crate) use capture::{
    CapturedTagTree, CapturedTags, ContextualTagPath, TagConsumers, TagContextRead, TagDatum,
    TagDependencies, TagNameSelector, TagPathLookup, TagPathMeaning, read, read_context,
    read_contract_context,
};
pub(crate) use contract::TagRows;
pub use contract::{EntityTags, TagDefinition, TagRoots};
pub(crate) use declaration::{Declaration, read_declaration};
pub(crate) use entities::{read as entity, references as entity_references};
pub use path_row::{TagPath, TagPathParentHeader, TagPathRow};
pub use tag_path_value::TagPathValue;
