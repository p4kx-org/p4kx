// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{ChunkSource, PathIndex};
use p4kx_model::MaterialLibrary;
use serde::Deserialize;

use super::export::{Appearance, HeightMapping, Method, SurfaceError};
use super::raster::{self, Colour, Grid, HEIGHT, WIDTH};
use super::sources::{self, Body};
use crate::PackageWriteContext;

const MAX_PLANET_BYTES: u64 = 256 << 20;
const WATER: [u8; 3] = [18, 59, 76];
const ICE: [u8; 3] = [184, 209, 218];

#[derive(Deserialize)]
struct Document {
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    #[serde(rename = "General")]
    general: General,
    #[serde(rename = "nearColorGlossLUT")]
    colours: Table,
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
struct Table {
    mip0: Vec<Vec<Colour>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Clouds {
    general: Switch,
    textures: CloudMaps,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Switch {
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CloudMaps {
    global_property_map: String,
    #[serde(default)]
    tint_gradient_map: String,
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

struct Terrain {
    climate: Grid<Colour>,
    elevation: Option<Grid<u16>>,
    hemispheres: bool,
}

impl Terrain {
    fn sample<T: Copy>(&self, grid: &Grid<T>, x: u32, y: u32) -> T {
        if self.hemispheres {
            grid.hemisphere(x, y)
        } else {
            grid.sample(x, y, WIDTH, HEIGHT)
        }
    }
}

fn terrain(
    index: &PathIndex<'_>,
    sphere: &Sphere,
    inputs: &mut Vec<String>,
) -> Result<Terrain, SurfaceError> {
    let mut path = sphere.material.replace('\\', "/");
    if !path.to_ascii_lowercase().ends_with(".mtl") {
        path.push_str(".mtl");
    }
    let path = format!("Data/{path}");
    let xml = sources::read(index, &path)?;
    let library = MaterialLibrary::parse(&path, &xml).map_err(SurfaceError::source)?;
    let material = library
        .material(0)
        .ok_or(SurfaceError::Invalid("missing terrain material"))?;
    let slot = |name: &str| {
        material
            .textures
            .iter()
            .find(|t| t.map.eq_ignore_ascii_case(name))
            .map(|texture| texture.file.as_str())
            .ok_or_else(|| SurfaceError::Missing(name.to_owned()))
    };
    let climate = slot("TexSlot4")?;
    inputs.extend([path, climate.to_owned()]);
    let elevation = if sphere.height > 0.0 {
        let file = slot("TexSlot8")?;
        inputs.push(file.to_owned());
        Some(Grid::elevation(index, file)?)
    } else {
        None
    };
    Ok(Terrain {
        climate: Grid::load(index, climate)?,
        elevation,
        hemispheres: sphere.hemispheres,
    })
}

fn palette(table: Table) -> Result<Grid<Colour>, SurfaceError> {
    let size = table.mip0.len();
    if size > 1024 || table.mip0.iter().any(|row| row.len() != size) {
        return Err(SurfaceError::Invalid("invalid climate colour table"));
    }
    let width = u32::try_from(size).map_err(SurfaceError::source)?;
    Grid::new(width, width, table.mip0.into_iter().flatten().collect())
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

    pub(super) fn sea_colour(&self, sample: u16) -> Option<[u8; 3]> {
        let level = self.sea_level_metres?;
        let height = f64::from(sample) / f64::from(u16::MAX);
        ((height - self.zero_level) * self.scale_metres < level).then_some(if self.frozen {
            ICE
        } else {
            WATER
        })
    }
}

fn gas_giant(
    index: &PathIndex<'_>,
    context: &PackageWriteContext<'_>,
    sphere: &Sphere,
    field: &Grid<Colour>,
    gradient: String,
    mut sources: Vec<String>,
) -> Result<Appearance, SurfaceError> {
    let tint = Grid::load(index, &gradient)?;
    sources.push(gradient);
    let colour_png = raster::png(context, |x, y| {
        let [_, kind, ..] = field.sample(x, y, WIDTH, HEIGHT);
        let [r, g, b, _] = tint.lookup(kind, 0);
        [r, g, b]
    })?;
    Ok(Appearance {
        method: Method::CloudGradient,
        colour_png,
        height_png: None,
        height_mapping: None,
        clouds_png: None,
        radius_metres: Some(sphere.radius),
        sources,
    })
}

pub(super) fn render(
    index: &PathIndex<'_>,
    body: &Body,
    context: &PackageWriteContext<'_>,
) -> Result<Appearance, SurfaceError> {
    let data = profile(index, body)?;
    let sphere = data.general.sphere;
    let mut sources = Vec::new();
    let cloud_maps = data.clouds.textures;
    let clouds = if data.clouds.general.enabled {
        let map = Grid::load(index, &cloud_maps.global_property_map)?;
        sources.push(cloud_maps.global_property_map);
        Some(map)
    } else {
        None
    };
    if sphere.gas {
        let field = clouds.ok_or(SurfaceError::Invalid("gas giant has no cloud field"))?;
        return gas_giant(
            index,
            context,
            &sphere,
            &field,
            cloud_maps.tint_gradient_map,
            sources,
        );
    }
    let terrain = terrain(index, &sphere, &mut sources)?;
    let palette = palette(data.colours)?;
    let mapping = HeightMapping::new(&sphere, &data.ocean);
    let colour_png = raster::png(context, |x, y| {
        if let Some(colour) = terrain
            .elevation
            .as_ref()
            .and_then(|grid| mapping.sea_colour(terrain.sample(grid, x, y)))
        {
            return colour;
        }
        let [humidity, temperature, ..] = terrain.sample(&terrain.climate, x, y);
        let [r, g, b, _] = palette.lookup(humidity, temperature);
        [r, g, b]
    })?;
    let height_png = terrain
        .elevation
        .as_ref()
        .map(|grid| raster::png(context, |x, y| terrain.sample(grid, x, y).to_be_bytes()))
        .transpose()?;
    let clouds_png = clouds
        .map(|cloud| raster::png(context, |x, y| [cloud.sample(x, y, WIDTH, HEIGHT)[0]]))
        .transpose()?;
    Ok(Appearance {
        method: if sphere.hemispheres {
            Method::HemispherePalette
        } else {
            Method::ClimatePalette
        },
        colour_png,
        height_mapping: height_png.is_some().then_some(mapping),
        height_png,
        clouds_png,
        radius_metres: Some(sphere.radius),
        sources,
    })
}
