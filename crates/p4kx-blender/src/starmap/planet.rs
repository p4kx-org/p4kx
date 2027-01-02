// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{ChunkSource, PathIndex};
use p4kx_model::MaterialLibrary;
use serde::Deserialize;

use super::atmosphere::{Atmosphere, CloudLayer};
use super::export::{Appearance, ColourDetail, HeightMapping, Method, SurfaceError};
use super::raster::{self, Grid, HEIGHT, WIDTH};
use super::sources::{self, Body};
use crate::PackageWriteContext;

const MAX_PLANET_BYTES: u64 = 256 << 20;

#[derive(Deserialize)]
struct Document {
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    #[serde(rename = "General")]
    general: General,
    #[serde(rename = "atmoParams")]
    atmosphere: Atmosphere,
    #[serde(rename = "volCloudParams")]
    clouds: Clouds,
    #[serde(rename = "oceanParams")]
    ocean: Ocean,
}

#[derive(Deserialize)]
struct General {
    #[serde(rename = "tSphere")]
    sphere: Sphere,
}

#[derive(Deserialize)]
struct Sphere {
    #[serde(rename = "sMaterialTerrainPlanet")]
    material: String,
    #[serde(rename = "fPlanetTerrainRadius")]
    radius: f64,
    #[serde(rename = "bGasGiant")]
    gas: bool,
    #[serde(rename = "bHemisphereMapping")]
    hemispheres: bool,
    #[serde(rename = "fScaleH")]
    height: f64,
    #[serde(rename = "fNegativeOffsetWorld")]
    offset: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Clouds {
    general: CloudLayer,
    textures: CloudMaps,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CloudMaps {
    global_property_map: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Ocean {
    general: Sea,
    geometry: Level,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Sea {
    enabled: bool,
    frozen: bool,
}

#[derive(Deserialize)]
struct Level {
    #[serde(rename = "OceanRadius")]
    metres: f64,
}

fn profile(index: &PathIndex<'_>, body: &Body) -> Result<Data, SurfaceError> {
    let path = &body.container;
    let entry = index
        .find(path)
        .ok_or_else(|| SurfaceError::Missing(path.clone()))?;
    let container = index
        .archive()
        .open_container(entry)
        .map_err(SurfaceError::source)?;
    let stem = std::path::Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or(SurfaceError::Invalid("invalid body path"))?;
    let source = ChunkSource::from_index_limited(
        &PathIndex::new(&container),
        &format!("{stem}.ale"),
        MAX_PLANET_BYTES,
    )?;
    let file = source.file();
    let mut chunks = file
        .chunks()
        .iter()
        .enumerate()
        .filter(|(_, c)| c.chunk_type().name() == Some("Json"));
    let Some((ordinal, _)) = chunks.next() else {
        return Err(SurfaceError::Invalid("no body JSON"));
    };
    if chunks.next().is_some() {
        return Err(SurfaceError::Invalid("ambiguous body JSON"));
    }
    let bytes = file
        .chunk_data(ordinal)
        .ok_or(SurfaceError::Invalid("incomplete body JSON"))?;
    let data = serde_json::from_slice::<Document>(bytes)?.data;
    if data.general.sphere.radius <= 0.0 || data.general.sphere.height < 0.0 {
        return Err(SurfaceError::Invalid("invalid body dimensions"));
    }
    Ok(data)
}

pub(super) fn texture_slot(path: &str, xml: &[u8], name: &str) -> Result<String, SurfaceError> {
    let library = MaterialLibrary::parse(path, xml).map_err(SurfaceError::source)?;
    let material = library
        .material(0)
        .ok_or(SurfaceError::Invalid("missing planetary material"))?;
    let mut matches = material
        .textures
        .iter()
        .filter(|texture| texture.map.eq_ignore_ascii_case(name));
    let texture = matches
        .next()
        .ok_or_else(|| SurfaceError::Missing(name.to_owned()))?;
    if matches.next().is_some() {
        return Err(SurfaceError::Invalid("ambiguous planetary texture slot"));
    }
    Ok(texture.file.clone())
}

fn map_path(
    index: &PathIndex<'_>,
    material: &str,
    slot: &str,
    sources: &mut Vec<String>,
) -> Result<String, SurfaceError> {
    let mut path = format!("Data/{}", material.replace('\\', "/"));
    if !path.to_ascii_lowercase().ends_with(".mtl") {
        path.push_str(".mtl");
    }
    let file = texture_slot(&path, &sources::read(index, &path)?, slot)?;
    sources.extend([path, file.clone()]);
    Ok(file)
}

fn relief(
    index: &PathIndex<'_>,
    sphere: &Sphere,
    sources: &mut Vec<String>,
    context: &PackageWriteContext<'_>,
) -> Result<Option<String>, SurfaceError> {
    if sphere.gas || sphere.height == 0.0 {
        return Ok(None);
    }
    if sphere.hemispheres {
        return Err(SurfaceError::Invalid("unsupported polar elevation map"));
    }
    let path = map_path(index, &sphere.material, "TexSlot8", sources)?;
    let grid = Grid::elevation(index, &path)?;
    Ok(Some(raster::png(context, |x, y| {
        grid.sample(x, y, WIDTH, HEIGHT).to_be_bytes()
    })?))
}

impl HeightMapping {
    fn new(sphere: &Sphere, sea: &Ocean) -> Self {
        Self {
            scale_metres: sphere.height,
            zero_level: sphere.offset,
            sea_level_metres: sea.general.enabled.then_some(sea.geometry.metres),
            frozen: sea.general.enabled && sea.general.frozen,
        }
    }
}

pub(super) fn render(
    index: &PathIndex<'_>,
    body: &Body,
    detail: ColourDetail,
    context: &PackageWriteContext<'_>,
) -> Result<Appearance, SurfaceError> {
    let data = profile(index, body)?;
    let sphere = data.general.sphere;
    let mut sources = Vec::new();
    let path = map_path(index, &body.binding.material, "TexSlot4", &mut sources)?;
    let (colour_png, native_colour_png) = Grid::starmap(index, &path, detail, context)?;
    let height_png = relief(index, &sphere, &mut sources, context)?;
    let clouds = data.clouds;
    let clouds_png = if clouds.general.enabled && !sphere.gas {
        let path = clouds.textures.global_property_map;
        let cloud = Grid::load(index, &path)?;
        sources.push(path);
        Some(raster::png(context, |x, y| {
            [cloud.sample(x, y, WIDTH, HEIGHT)[0]]
        })?)
    } else {
        None
    };
    let mut atmosphere = data.atmosphere;
    atmosphere.cloud_layer = clouds.general.enabled.then_some(clouds.general);
    Ok(Appearance {
        method: Method::StarmapTexture,
        colour_png,
        native_colour_png,
        atmosphere: Some(atmosphere),
        gas_giant: Some(sphere.gas),
        height_mapping: height_png
            .is_some()
            .then(|| HeightMapping::new(&sphere, &data.ocean)),
        height_png,
        clouds_png,
        radius_metres: Some(sphere.radius),
        sources,
    })
}
