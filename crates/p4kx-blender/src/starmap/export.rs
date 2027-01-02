// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, ArchiveWatch, DataForgeEntry, Entry, PathIndex};
use serde::Serialize;

use super::atmosphere::Atmosphere;
use super::sources::{self, Body, Kind};
use super::{planet, raster, star};
use crate::{BuildInfo, PackageError, PackageInfo, PackageWriteContext};

const MAX_BODIES: usize = 128;

/// An incomplete surface set is never published.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SurfaceError {
    /// A required Entry was absent.
    #[error("missing surface source {0}")]
    Missing(String),
    /// An input violates the surface contract.
    #[error("{0}")]
    Invalid(&'static str),
    /// The Archive or a referenced format could not be read.
    #[error("{0}")]
    Detail(String),
    /// A specific body could not be rendered.
    #[error("{container}: {source}")]
    Body {
        /// Archive path of the body.
        container: String,
        /// Failed read or projection.
        source: Box<Self>,
    },
    /// A texture or chunk could not be read.
    #[error(transparent)]
    Conversion(#[from] p4kx_extraction::ConversionError),
    /// A surface image could not be written.
    #[error(transparent)]
    Image(#[from] png::EncodingError),
    /// The planet document could not be decoded.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// The operation was cancelled.
    #[error(transparent)]
    Package(#[from] PackageError),
}

impl SurfaceError {
    pub(super) fn source(error: impl std::fmt::Display) -> Self {
        Self::Detail(error.to_string())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Method {
    StellarGranulation,
    StarmapTexture,
}

/// Colour detail included with each planet or moon.
#[derive(Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ColourDetail {
    /// Include the compact texture only.
    Compact,
    /// Also preserve the original texture resolution.
    Native,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct HeightMapping {
    pub scale_metres: f64,
    pub zero_level: f64,
    pub sea_level_metres: Option<f64>,
    pub frozen: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Appearance {
    pub method: Method,
    pub colour_png: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_colour_png: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub atmosphere: Option<Atmosphere>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gas_giant: Option<bool>,
    pub height_png: Option<String>,
    pub height_mapping: Option<HeightMapping>,
    pub clouds_png: Option<String>,
    pub radius_metres: Option<f64>,
    pub sources: Vec<String>,
}

#[derive(Serialize)]
struct Surface {
    #[serde(flatten)]
    body: Body,
    #[serde(flatten)]
    appearance: Appearance,
}

/// Build-bound map surfaces for local consumption, with PNGs encoded as base64.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfacePack {
    format: &'static str,
    format_version: u32,
    channel: Option<String>,
    build: Option<BuildInfo>,
    projection: &'static str,
    width: u32,
    height: u32,
    contains_encrypted_source: Option<bool>,
    bodies: Vec<Surface>,
}

impl SurfacePack {
    /// Renders the placed bodies of the selected systems in GUID order.
    ///
    /// # Errors
    /// Fails on an unreadable input, duplicate placement, changed Archive or cancellation.
    pub fn render(
        archive: &Archive,
        info: PackageInfo,
        systems: &[&str],
        detail: ColourDetail,
        context: &PackageWriteContext<'_>,
    ) -> Result<Self, SurfaceError> {
        let watch = ArchiveWatch::new(archive);
        let entry = DataForgeEntry::read_until(archive, &|| context.check().is_err())
            .map_err(SurfaceError::source)?;
        let forge = entry.open().map_err(SurfaceError::source)?;
        let context = context.with_entity_effects_source(&entry, &forge);
        let index = PathIndex::new(archive);
        let mut selected = Vec::new();
        for system in systems {
            context.check()?;
            selected.extend(sources::bodies(&index, &forge, system)?);
        }
        selected.sort_by(|a, b| a.guid.cmp(&b.guid));
        if selected.is_empty()
            || selected.len() > MAX_BODIES
            || selected
                .windows(2)
                .any(|pair| matches!(pair, [a,b] if a.guid == b.guid))
        {
            return Err(SurfaceError::Invalid(
                "empty, oversized or ambiguous surface selection",
            ));
        }
        let encrypted = DataForgeEntry::locate(archive).is_some_and(Entry::is_encrypted)
            || selected
                .iter()
                .any(|body| index.find(&body.container).is_some_and(Entry::is_encrypted));
        let mut bodies = Vec::with_capacity(selected.len());
        for body in selected {
            context.check()?;
            let appearance = match body.binding.kind {
                Kind::Star => star::render(archive, &body, &context),
                Kind::Planet | Kind::Moon => planet::render(&index, &body, detail, &context),
            }
            .map_err(|source| SurfaceError::Body {
                container: body.container.clone(),
                source: Box::new(source),
            })?;
            bodies.push(Surface { body, appearance });
        }
        watch.check().map_err(SurfaceError::source)?;
        Ok(Self {
            format: "p4kx-starmap-surfaces",
            format_version: 1,
            channel: info.channel,
            build: info.build,
            projection: "equirectangular-z-up-north-first-negative-x",
            width: raster::WIDTH,
            height: raster::HEIGHT,
            contains_encrypted_source: encrypted.then_some(true),
            bodies,
        })
    }

    /// Returns the number of exported Starmap Records.
    #[must_use]
    pub const fn count(&self) -> usize {
        self.bodies.len()
    }
}
