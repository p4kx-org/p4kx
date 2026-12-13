// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use anyhow::Result;
use p4kx_assembly::{Interior, InteriorOptions, Issue};
use p4kx_extraction::{
    Archive, ArchiveDefaultMaterial, ConversionError, DefaultMaterialReceipt, GlbMeshOrigins,
    GlbOptions, GlbSummary, GltfError, is_same_file,
};
use serde::Serialize;
use thiserror::Error;

use crate::cli_interior::{InteriorGlbArgs, InteriorMaterialsArg};
use crate::container_selection;
use crate::entity_glb_json::IssueJson;
use crate::file_receipt::FileReceipt;
use crate::json;
use crate::layers_json::LayersJson;
use crate::query_table::one_line;

#[path = "interior_glb_origins.rs"]
mod origins;

use origins::Origins;

/// The output of `p4kx interior glb` is the Archive it reads.
#[derive(Debug, Error)]
#[error("{} is the Archive the Interior is read from", .0.display())]
pub(crate) struct InteriorOutputIsArchive(pub(crate) PathBuf);

#[derive(Serialize)]
struct GlbJson<'a> {
    archive: String,
    containers: &'a [String],
    out: String,
    #[serde(rename = "originReceipt")]
    origin_receipt: String,
    #[serde(flatten)]
    origins: &'a Origins,
    lod: u32,
    parts: usize,
    containers_opened: usize,
    model_parts: usize,
    modelled_parts: usize,
    props: usize,
    lights: usize,
    nodes: usize,
    meshes: usize,
    primitives: usize,
    materials: usize,
    default_material_ids: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    default_material: Option<DefaultMaterialReceipt>,
    hidden_primitives: usize,
    lod_fallbacks: usize,
    shared_meshes: usize,
    shared_materials: usize,
    shared_textures: usize,
    vertices: usize,
    triangles: usize,
    bytes: u64,
    skipped: usize,
    #[serde(flatten)]
    layers: LayersJson,
    issues: Vec<IssueJson<'a>>,
}

/// Opens the Archive and every container of the chain in turn; returns all of them, outermost
/// first, and the Entry paths of the chain as the Archive and the containers store them.
pub(crate) fn open(archive: &Path, containers: &[String]) -> Result<(Vec<Archive>, Vec<String>)> {
    let mut layers = vec![crate::key::open(archive)?];
    let mut chain = Vec::with_capacity(containers.len());
    for path in containers {
        let Some(current) = layers.last() else {
            break;
        };
        let entry = container_selection::select(current, path, chain.len())?;
        chain.push(entry.path().to_owned());
        let next = current.open_container(entry)?;
        layers.push(next);
    }
    Ok((layers, chain))
}

/// Runs `p4kx interior glb`.
pub(crate) fn run(args: &InteriorGlbArgs, as_json: bool) -> Result<()> {
    if is_same_file(&args.out, &args.archive) {
        return Err(InteriorOutputIsArchive(args.out.clone()).into());
    }
    let (layers, chain) = open(&args.archive, &args.containers)?;
    let outer = layers
        .first()
        .ok_or_else(|| anyhow::anyhow!("the Archive was not opened"))?;
    let cancel = crate::extract::cancel_on_interrupt()?;
    let protection = p4kx_extraction::ArchiveWriteProtection::new(outer.path(), cancel.flag())?;
    let entry = chain.last().map_or("", String::as_str);
    let options = InteriorOptions::default()
        .with_lod(args.lod)
        .with_container_sources();
    let interior = crate::interior_forge::build(&layers, entry, &options)?;
    let origins = as_json
        .then(|| Origins::capture(&layers, &chain, &interior, args.lod))
        .transpose()?;
    let receipt = FileReceipt::for_staged_replacement(&args.out, Some(&protection), cancel)
        .map_err(|source| ConversionError::Write {
            path: args.out.clone(),
            source,
        })?;
    let summary = write(&interior, args, entry, &receipt, &layers)?;
    if let Some(origins) = origins {
        return print_json(args, &chain, &interior, &summary, receipt.path(), &origins);
    }
    match print_report(&interior, &summary, &args.out, entry) {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => Err(error.into()),
        _ => Ok(()),
    }
}

fn print_json(
    args: &InteriorGlbArgs,
    chain: &[String],
    interior: &Interior,
    summary: &GlbSummary,
    receipt: &Path,
    origins: &Origins,
) -> Result<()> {
    json::print(&GlbJson {
        archive: json::path(&args.archive),
        containers: chain,
        out: json::path(&args.out),
        origin_receipt: json::path(receipt),
        origins,
        lod: args.lod,
        parts: interior.parts().len(),
        containers_opened: interior.containers(),
        model_parts: interior.model_parts(),
        modelled_parts: interior.modelled_parts(),
        props: interior.props(),
        lights: summary.lights,
        nodes: summary.nodes,
        meshes: summary.meshes,
        primitives: summary.primitives,
        materials: summary.materials,
        default_material_ids: summary.default_material_ids,
        default_material: interior
            .default_material(args.lod)
            .map(ArchiveDefaultMaterial::receipt),
        hidden_primitives: summary.hidden_primitives,
        lod_fallbacks: summary.lod_fallbacks,
        shared_meshes: summary.shared_meshes,
        shared_materials: summary.shared_materials,
        shared_textures: summary.shared_textures,
        vertices: summary.vertices,
        triangles: summary.triangles,
        bytes: summary.bytes,
        skipped: interior
            .issues()
            .iter()
            .filter(|issue| issue.kind().skips())
            .count(),
        layers: LayersJson::from(&interior.unresolved_layers()),
        issues: interior.issues().iter().map(IssueJson::from).collect(),
    })?;
    Ok(())
}

fn write(
    interior: &Interior,
    args: &InteriorGlbArgs,
    entry: &str,
    receipt: &FileReceipt<'_>,
    opened: &[Archive],
) -> Result<GlbSummary, ConversionError> {
    let mut options = GlbOptions::default().with_lod(args.lod);
    if args.no_vertex_colours {
        options = options.without_vertex_colours();
    }
    receipt
        .publish(
            |mut writer| {
                let mut origins = GlbMeshOrigins::new();
                origins.observe_containers(opened)?;
                let summary = match args.materials {
                    InteriorMaterialsArg::Colours => interior.write_glb_colours_with_mesh_origins(
                        &options,
                        &mut writer,
                        &mut origins,
                    ),
                }
                .map_err(io::Error::other)?;
                Ok((summary, origins.finish()?))
            },
            |writer, binding, (_, origins)| origins.write_companion(writer, binding),
        )
        .map(|(summary, _)| summary)
        .map_err(|error| match error.downcast::<GltfError>() {
            Ok(GltfError::Write(source)) | Err(source) => ConversionError::Write {
                path: args.out.clone(),
                source,
            },
            Ok(source) => ConversionError::Glb {
                file: entry.to_owned(),
                source,
            },
        })
}

fn print_issue(out: &mut impl Write, issue: &Issue) -> io::Result<()> {
    let what = if issue.kind().skips() {
        "skipped"
    } else {
        "note"
    };
    let path = if issue.path().is_empty() {
        issue.name().to_owned()
    } else {
        format!("{} ({})", issue.path(), issue.name())
    };
    writeln!(
        out,
        "{what} {}: {}",
        one_line(&path),
        one_line(&issue.kind().to_string())
    )
}

fn print_report(
    interior: &Interior,
    summary: &GlbSummary,
    out: &Path,
    entry: &str,
) -> io::Result<()> {
    let mut stdout = BufWriter::new(io::stdout().lock());
    writeln!(
        stdout,
        "wrote {} of {}: {} parts ({} models of which {} props, {} with geometry, {} lights) in {} containers, {} nodes, {} meshes, {} primitives, {} materials, {} vertices, {} triangles, {} bytes",
        out.display(),
        one_line(entry),
        interior.parts().len(),
        interior.model_parts(),
        interior.props(),
        interior.modelled_parts(),
        summary.lights,
        interior.containers(),
        summary.nodes,
        summary.meshes,
        summary.primitives,
        summary.materials,
        summary.vertices,
        summary.triangles,
        summary.bytes
    )?;
    if summary.lod_fallbacks > 0 {
        writeln!(
            stdout,
            "{} models lack LOD{} and are written at the nearest lower level",
            summary.lod_fallbacks,
            interior.lod()
        )?;
    }
    if summary.shared_meshes + summary.shared_materials + summary.shared_textures > 0 {
        writeln!(
            stdout,
            "shared {} meshes, {} materials and {} textures instead of writing them again",
            summary.shared_meshes, summary.shared_materials, summary.shared_textures
        )?;
    }
    if summary.hidden_primitives > 0 {
        writeln!(
            stdout,
            "left out {} submeshes whose material draws nothing",
            summary.hidden_primitives
        )?;
    }
    for issue in interior.issues() {
        print_issue(&mut stdout, issue)?;
    }
    stdout.flush()
}
