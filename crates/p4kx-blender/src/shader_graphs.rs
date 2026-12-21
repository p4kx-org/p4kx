// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Translate cache permutations to checked, declarative material graphs.

mod images;
mod store;
#[cfg(test)]
mod tests;
mod values;
pub(crate) mod volume;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use effect_cache::lower::{Lower, input_values};
use effect_cache::select::{EntryError, ShaderSource};
use effect_cache::{Translated, translate_spirv};
use p4kx_gltf::TextureLoader;
use serde::Serialize;
use surface_graph::ShaderGraph;
use surface_graph::binding::{Pass, Table, TableBinding, tables};
use surface_graph::variant::specialize;

use crate::package_receipt::{self, PackageFile};
use crate::{
    Manifest, MaterialDescription, PackageError, PackageResult, PackageWriteContext, Texture,
};

pub(crate) const FILE: &str = "shader-graphs.json";

pub(crate) fn request_tables(
    collected: &mut crate::collect::Collected,
    staging: &Path,
) -> PackageResult<()> {
    let tables = tables().map_err(|why| PackageError::write(staging, io::Error::other(why)))?;
    for table in tables {
        if collected
            .descriptions
            .iter()
            .any(|d| d.description.shader.eq_ignore_ascii_case(&table.family))
        {
            for path in table
                .engine_textures
                .values()
                .filter(|path| path.starts_with("Engine/EngineAssets/"))
            {
                collected.want(
                    path,
                    path,
                    crate::texture_encoding::TextureMode::Data,
                    &table.family,
                );
            }
        }
    }
    Ok(())
}

#[derive(Serialize)]
struct Record {
    variant: String,
    parameters: serde_json::Value,
    textures: BTreeMap<String, String>,
}

#[derive(Default, Serialize)]
struct Bundle {
    schema: u8,
    graphs: BTreeMap<String, ShaderGraph>,
    materials: BTreeMap<String, Record>,
    fallback: BTreeMap<String, String>,
}

struct Compiler<'a> {
    loader: Option<&'a dyn TextureLoader>,
    defaults: BTreeMap<&'static str, Option<[f32; 4]>>,
    source: ShaderSource,
    tables: Vec<Table>,
    library: BTreeMap<&'a str, &'a MaterialDescription>,
    textures: BTreeMap<&'a str, &'a Texture>,
    translated: BTreeMap<String, Result<Translated, String>>,
}

impl Compiler<'_> {
    fn compile(
        &mut self,
        desc: &MaterialDescription,
        has_palette: bool,
    ) -> Result<(Record, ShaderGraph), String> {
        let table = self
            .tables
            .iter()
            .find(|t| t.family.eq_ignore_ascii_case(&desc.shader))
            .ok_or_else(|| format!("no binding table for {}", desc.shader))?;
        let source = &self.source;
        let (flags, pass, compiled) = select(desc, source, table)?;
        let mut values = values::resolve(desc, &self.library, source, &flags, has_palette, table);
        values::bind_mesh(&mut values, source, table, &pass, &compiled)?;
        let mut images = images::resolve(desc, &self.library, &self.textures, table, &mut values);
        defaults(
            self.loader,
            &mut self.defaults,
            desc,
            table,
            source,
            &flags,
            (&mut values, &images),
        );
        let binding = TableBinding::new(table, &values);
        copy_layers(&binding, &mut images, table);
        let translated = translate(
            &mut self.translated,
            &compiled,
            table,
            &pass,
            &flags,
            &values,
        )?;
        let variant = specialize(&translated.graph, &translated.roots, &binding)
            .map_err(|e| e.to_string())?;
        let parameters = input_values(&variant.live);
        let graph = Lower {
            source,
            compiled: &compiled,
            table,
            flags: &flags,
            blend: pass.blend,
            mesh: &values.mesh,
            translated,
        }
        .checked(variant, images.inputs)?;
        images
            .files
            .retain(|name, _| graph.inputs.iter().any(|i| i.name == *name));
        Ok((
            Record {
                variant: graph.variant_key.clone(),
                parameters,
                textures: images.files,
            },
            graph,
        ))
    }
}

fn painted_materials(manifest: &Manifest) -> BTreeSet<&str> {
    let mut painted = BTreeSet::new();
    for mesh in &manifest.meshes {
        if mesh.palette_id.is_some() {
            painted.extend(
                mesh.materials
                    .iter()
                    .filter_map(|slot| slot.material.as_deref()),
            );
        }
        if let Some(rig) = &mesh.rig {
            for (key, material) in &rig.surfaces {
                if let Some((part, _)) = key.split_once('/')
                    && let Ok(index) = part.parse::<usize>()
                    && rig
                        .parts
                        .get(index)
                        .is_some_and(|part| part.palette_id.is_some())
                {
                    painted.insert(material.as_str());
                }
            }
        }
    }
    painted
}

pub(crate) fn write(
    manifest: &mut Manifest,
    staging: &Path,
    context: &PackageWriteContext<'_>,
) -> PackageResult<Option<PackageFile>> {
    let Some(archive) = context.shader_source else {
        return Ok(None);
    };
    let path = staging.join(FILE);
    let error = |why: String| PackageError::write(&path, io::Error::other(why));
    let mut compiler = Compiler {
        loader: context.texture_source.map(|s| s as &dyn TextureLoader),
        defaults: BTreeMap::new(),
        source: store::open(archive).map_err(error)?,
        tables: tables().map_err(error)?,
        library: manifest
            .materials
            .iter()
            .map(|m| (m.id.as_str(), m))
            .collect(),
        textures: manifest
            .textures
            .iter()
            .map(|t| (t.id.as_str(), t))
            .collect(),
        translated: BTreeMap::new(),
    };
    let mut bundle = Bundle {
        schema: 1,
        ..Bundle::default()
    };
    let painted = painted_materials(manifest);
    for desc in &manifest.materials {
        context.check()?;
        if desc.no_draw || desc.shader.eq_ignore_ascii_case("Layer") {
            continue;
        }
        let palette = painted.contains(desc.id.as_str());
        match effect_cache::on_translator_stack(|| compiler.compile(desc, palette)) {
            Ok((record, graph)) => {
                bundle.graphs.entry(record.variant.clone()).or_insert(graph);
                bundle.materials.insert(desc.id.clone(), record);
            }
            Err(why) => {
                bundle.fallback.insert(desc.id.clone(), why);
            }
        }
    }
    let digest = package_receipt::write_json(&path, &bundle, context, false)?;
    manifest.shader_graphs = Some(FILE.to_owned());
    Ok(Some(PackageFile::new(FILE.to_owned(), &digest)))
}

fn authored_layers(desc: &MaterialDescription) -> impl Iterator<Item = &crate::MaterialLayer> {
    desc.layers.iter().filter(|layer| {
        !desc.shader.eq_ignore_ascii_case("LayerBlend_V2")
            || layer.material.is_some()
            || !layer.path.is_empty()
            || layer.sub_material.as_deref().is_some_and(|s| !s.is_empty())
    })
}

fn shader_mask(desc: &MaterialDescription, table: &Table) -> Vec<String> {
    let mut mask = desc.gen_mask.clone();
    if let Some(scale) = &table.parallax_scale
        && desc
            .parameters
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(scale) && p.value.trim().parse::<f32>() == Ok(0.0))
        && let Some(height) = table.material_textures.get("heightMapTexture")
        && !desc
            .textures
            .iter()
            .any(|t| t.slot.eq_ignore_ascii_case(&height.slot) && !t.file.is_empty())
    {
        mask.retain(|flag| flag != "PARALLAX_OCCLUSION_MAPPING");
    }
    mask
}

fn select(
    desc: &MaterialDescription,
    source: &ShaderSource,
    table: &Table,
) -> Result<
    (
        Vec<String>,
        Pass,
        std::sync::Arc<effect_cache::select::Compiled>,
    ),
    String,
> {
    let flags = source.engine_flags(
        &table.family,
        shader_mask(desc, table),
        |key| {
            table
                .material_textures
                .get(key)
                .filter(|rule| !rule.attached)
                .map(|rule| rule.slot.clone())
        },
        |slot| {
            desc.textures
                .iter()
                .any(|t| t.slot.eq_ignore_ascii_case(slot) && !t.file.is_empty())
        },
    );
    let additive = desc.flags & 4 != 0;
    let read = |mut pass: Pass| {
        if desc.alpha_test > 0.0 {
            pass.runtime_flags
                .extend(table.alpha_test_flag.iter().cloned());
        }
        let compiled = source.spirv_selected(
            &table.family,
            &pass.entry,
            &flags,
            &pass.runtime_flags,
            pass.selector.as_deref(),
        )?;
        Ok::<_, EntryError>((pass, compiled))
    };
    let pass = table
        .pass(&flags, additive, desc.opacity)
        .ok_or("no matching shader pass")?;
    let (pass, compiled) = match read(pass) {
        Err(EntryError::MissingEntry(why)) => read(
            table
                .fallback_pass(&flags, additive, desc.opacity)
                .ok_or(why)?,
        ),
        result => result,
    }
    .map_err(|e| e.to_string())?;
    if pass.alpha_entry.is_some() {
        return Err("separate coverage pass".into());
    }
    Ok((flags, pass, compiled))
}

fn defaults(
    loader: Option<&dyn TextureLoader>,
    cache: &mut BTreeMap<&'static str, Option<[f32; 4]>>,
    desc: &MaterialDescription,
    table: &Table,
    source: &ShaderSource,
    flags: &[String],
    bound: (&mut surface_graph::binding::MaterialValues, &images::Maps),
) {
    let (values, images) = bound;
    let declarations = source.texture_slots(&table.family, flags);
    if let Some(loader) = loader {
        for (name, slot) in &declarations.slots {
            if images.inputs.contains_key(name) || values.constant_textures.contains_key(name) {
                continue;
            }
            let Some(rule) = table.material_textures.get(name) else {
                continue;
            };
            if desc
                .textures
                .iter()
                .any(|t| t.slot.eq_ignore_ascii_case(&rule.slot) && !t.file.is_empty())
            {
                continue;
            }
            let usage = declarations.usages.get(name).map(String::as_str);
            if let Some(default) = surface_graph::binding::declaration_default(slot, usage) {
                let constant = cache
                    .entry(default.file)
                    .or_insert_with(|| images::uniform(loader, default.file));
                if let Some(colour) = constant {
                    values.constant_textures.insert(name.clone(), *colour);
                }
            }
        }
    }
}

fn copy_layers(binding: &TableBinding<'_>, images: &mut images::Maps, table: &Table) {
    for (missing, copy) in binding.copied_layers() {
        for suffix in table.layer_textures.keys() {
            let from = format!("{copy}_{suffix}");
            let to = format!("{missing}_{suffix}");
            if let (Some(input), Some(file)) = (images.inputs.get(&from), images.files.get(&from)) {
                let mut input = input.clone();
                input.name.clone_from(&to);
                images.inputs.insert(to.clone(), input);
                images.files.insert(to, file.clone());
            }
        }
    }
}

fn translate<'a>(
    cache: &'a mut BTreeMap<String, Result<Translated, String>>,
    compiled: &effect_cache::select::Compiled,
    table: &Table,
    pass: &Pass,
    flags: &[String],
    values: &surface_graph::binding::MaterialValues,
) -> Result<&'a Translated, String> {
    let lit = table
        .lit
        .as_ref()
        .filter(|rule| rule.lights(flags) && pass.blend.is_some());
    let key = format!(
        "{} {:?} {:?}",
        compiled.hash,
        pass.blend,
        lit.map(|_| &values.mesh)
    );
    cache
        .entry(key)
        .or_insert_with(|| {
            translate_spirv(&compiled.spirv, pass.blend, lit.map(|r| (r, &values.mesh)))
        })
        .as_ref()
        .map_err(Clone::clone)
}
