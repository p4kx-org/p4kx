// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The components of the P4KX design, drawn with egui after its component contracts and the
//! desktop metrics of `docs/design/desktop-spec.md`.

pub(crate) mod button;
#[cfg(test)]
mod button_tests;
pub(crate) mod chip;
pub(crate) mod details;
pub(crate) mod field;
pub(crate) mod focus;
pub(crate) mod frames;
pub(crate) mod indicator;
pub(crate) mod number;
pub(crate) mod placement;
pub(crate) mod rows;
pub(crate) mod scroll_region;
pub(crate) mod slider;
pub(crate) mod summary;
#[cfg(test)]
mod summary_tests;
pub(crate) mod tab;
pub(crate) mod table_row;
pub(crate) mod text;
pub(crate) mod toggle;
pub(crate) mod tooltip;
