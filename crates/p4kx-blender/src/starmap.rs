// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Orbital surface maps keyed by placed Starmap Record GUID.

mod atmosphere;
mod export;
mod planet;
mod raster;
mod sources;
mod star;
#[cfg(test)]
mod tests;

pub use export::{ColourDetail, SurfaceError, SurfacePack};
