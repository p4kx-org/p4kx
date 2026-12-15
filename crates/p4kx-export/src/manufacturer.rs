// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

#[path = "manufacturer_display.rs"]
mod display;
#[path = "manufacturer_definition.rs"]
mod manufacturer_definition;
#[path = "manufacturer_read.rs"]
mod manufacturer_read;

pub use display::{ManufacturerAudioTrigger, ManufacturerDisplayFeatures};
pub(crate) use manufacturer_definition::Manufacturer;
pub use manufacturer_definition::{ManufacturerDefinition, ManufacturerLocalization};
pub(crate) use manufacturer_read::{ManufacturerRead, read, read_name, selected_table, table};
