// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};

use crate::exit::EXIT_CODES_HELP;

/// The deepest level of detail a model can have, as `Model::read` probes them.
const MAX_LOD: u32 = 15;

/// Parses a level of detail from 0 to the deepest one.
pub(crate) fn lod_range() -> clap::builder::RangedI64ValueParser<u32> {
    clap::value_parser!(u32).range(0..=i64::from(MAX_LOD))
}

/// Arguments of `p4kx model`.
#[derive(Debug, Args)]
pub(crate) struct ModelArgs {
    /// What to do with the model.
    #[command(subcommand)]
    pub(crate) action: ModelAction,
}

/// The actions of `p4kx model`.
#[derive(Debug, Subcommand)]
pub(crate) enum ModelAction {
    /// Prints the nodes, LODs, meshes, materials and bones of a model, the animations found for it
    /// with their duration, and every chunk of its files with whether the model was read from it,
    /// skipped it or does not know its type.
    #[command(after_help = EXIT_CODES_HELP)]
    Info(ModelFileSource),
    /// Writes a model as one glTF 2.0 binary file (GLB): Y up, in metres, one glTF node per node
    /// and one primitive per submesh, with the normals, tangents, texture coordinates and vertex
    /// colours the meshes have; the materials come from the model's .mtl file; with --anim the
    /// animations of .caf files and .dba databases move the bone nodes of a skinned model or
    /// skeleton, or the nodes a static model's helper bones drive; unknown chunks and a missing
    /// or unreadable .mtl file are listed.
    #[command(after_help = EXIT_CODES_HELP)]
    Glb {
        /// The model.
        #[command(flatten)]
        source: ModelFileSource,
        /// The GLB file to write; an existing file is replaced.
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// The level of detail to export: 0 is the most detailed, level n from 1 on comes from
        /// the geometry companion `<name>_lod<n>.<extension>m`; the model's nodes are those of
        /// the model file whatever the level. A level the model lacks is invalid input.
        #[arg(long, value_name = "N", default_value_t = 0, value_parser = lod_range())]
        lod: u32,
        /// How to write the materials. colours: one glTF material per sub-material of the
        /// model's .mtl file, with base colour, opacity, roughness, metalness and emissive colour
        /// and no textures; textures: the same, with the materials' diffuse, normal and specular
        /// maps embedded as PNG images, the smoothness in the normal map's alpha channel as
        /// roughness and the specular map as metalness (the model must come from an Archive); a
        /// texture that is missing or cannot be decoded leaves the plain colour and is listed.
        /// Submeshes whose material draws nothing (collision, shield and helper geometry) are
        /// left out, and a material ID without a sub-material, or a model without a readable
        /// .mtl file, gets a grey default material.
        #[arg(long, value_enum, value_name = "MODE", default_value_t = MaterialsArg::Colours)]
        materials: MaterialsArg,
        /// The mip level of the textures with --materials textures: 0 is the largest, each level
        /// halves the width and height; a texture with fewer mips gives its smallest.
        #[arg(long, value_name = "N", default_value_t = 0)]
        texture_mip: u32,
        /// Leaves the vertex colours out; viewers multiply the material's base colour by them.
        #[arg(long)]
        no_vertex_colours: bool,
        /// The most bones a vertex is weighted to, 1 to 8: the strongest ones are kept and their
        /// weights scaled to add up to 1. 4 writes the first set of joints and weights only, for
        /// viewers such as Three.js that ignore the second set; the default keeps all eight and
        /// writes the rest as the second set.
        #[arg(long, value_name = "N", default_value_t = 8, value_parser = clap::value_parser!(u8).range(1..=8))]
        max_influences: u8,
        /// Includes an animation; repeat the option for more, or use `all` for every animation
        /// found. NAME is the name of an animation (a .caf file name without extension, or a
        /// name inside a .dba), its file name, or the end of its path, ignoring case; or the
        /// path of a .caf or .dba Entry or file, which includes all of its animations. Animations
        /// are looked for in the .caf and .dba files in the model's folder, in the folder at the
        /// same place below Data\Animations, and in the files named by --anim-from. Tracks whose
        /// controller no bone of the skeleton has are left out and listed. Additive animations,
        /// whose keys are offsets to a base animation, are left out and listed unless named
        /// (a .caf given with --anim-from counts as named). A NAME that no animation has is
        /// invalid input.
        #[arg(long = "anim", value_name = "NAME")]
        animations: Vec<String>,
        #[command(flatten)]
        aim: AimArgs,
    },
}

/// A named directional blend sampled relative to neutral aim.
#[derive(Debug, Args)]
pub(crate) struct AimArgs {
    /// Include a registered AIM pose, sampled on the bind pose by default.
    /// Use a stem or path. Requires sibling .chrparams and DirectionalBlends.img.
    #[arg(long, value_name = "NAME")]
    aim: Option<String>,
    /// Horizontal direction in degrees, positive left (−180 to 180, default 0).
    #[arg(
        long,
        requires = "aim",
        allow_negative_numbers = true,
        value_name = "DEGREES"
    )]
    aim_yaw: Option<f32>,
    /// Vertical direction in degrees, positive down (−90 to 90, default 0).
    #[arg(
        long,
        requires = "aim",
        allow_negative_numbers = true,
        value_name = "DEGREES"
    )]
    aim_pitch: Option<f32>,
    /// Add a combined clip using exactly one selected timed animation as the base.
    #[arg(long, requires = "aim")]
    aim_overlay: bool,
    /// Track a point in model metres (X right, Y forward, Z up).
    #[arg(
        long,
        requires = "aim",
        conflicts_with_all = ["aim_yaw", "aim_pitch"],
        value_name = "X,Y,Z",
        allow_hyphen_values = true,
        value_parser = point
    )]
    aim_target: Option<[f32; 3]>,
    /// Move the target linearly to this point over the base clip.
    #[arg(
        long,
        requires_all = ["aim_target", "aim_overlay"],
        value_name = "X,Y,Z",
        allow_hyphen_values = true,
        value_parser = point
    )]
    aim_target_end: Option<[f32; 3]>,
    /// Apply approximate spine and hand IK on compatible directional rigs.
    #[arg(long, requires = "aim_target")]
    aim_ik: bool,
    /// Damp the direction in source time (milliseconds, zero disables smoothing).
    #[arg(long, requires_all = ["aim_target", "aim_overlay"], value_name = "MS")]
    aim_smooth_ms: Option<u16>,
}

fn point(value: &str) -> Result<[f32; 3], &'static str> {
    const ERROR: &str = "expected three finite coordinates X,Y,Z";
    let mut parts = value.split(',');
    let mut result = [0.0; 3];
    for coordinate in &mut result {
        *coordinate = parts
            .next()
            .and_then(|part| part.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .ok_or(ERROR)?;
    }
    if parts.next().is_some() {
        return Err(ERROR);
    }
    Ok(result)
}

impl AimArgs {
    pub(crate) fn selection(&self) -> anyhow::Result<Option<(&str, p4kx_extraction::AimRequest)>> {
        let Some(name) = self.aim.as_deref() else {
            return Ok(None);
        };
        let direction = p4kx_extraction::model::AimDirection::new(
            self.aim_yaw.unwrap_or_default(),
            self.aim_pitch.unwrap_or_default(),
        )
        .ok_or(p4kx_extraction::AimSelectionError::Angles)?;
        let motion = self.aim_target.map_or(
            p4kx_extraction::model::AimMotion::Angles(direction),
            |start| {
                let mut target = p4kx_extraction::model::AimTarget::new(start, self.aim_target_end);
                target.procedural = self.aim_ik;
                target.smooth_ms = self.aim_smooth_ms.unwrap_or_default();
                p4kx_extraction::model::AimMotion::Tracking(target)
            },
        );
        let request = if self.aim_overlay {
            p4kx_extraction::AimRequest::Overlay(motion)
        } else {
            p4kx_extraction::AimRequest::Still(motion)
        };
        Ok(Some((name, request)))
    }
}

/// The material modes of `p4kx model glb --materials`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum MaterialsArg {
    /// Plain colours without textures.
    Colours,
    /// Plain colours and the textures of the materials as embedded PNG images.
    Textures,
}

/// Where a model is.
#[derive(Debug, Args)]
pub(crate) struct ModelFileSource {
    /// A Data.p4k Archive when ENTRY is given; otherwise the model file, a static #ivo .cgf, with
    /// its geometry companion .cgfm in the same folder.
    #[arg(value_name = "ARCHIVE_OR_FILE")]
    pub(crate) path: PathBuf,
    /// Path of the model Entry in the Archive, with `\` or `/` as separator, ignoring case; its
    /// companions are taken from the same folder of the Archive.
    pub(crate) entry: Option<String>,
    /// A .caf or .dba Entry (or file, when the model is a file) to look for animations in, in
    /// addition to the model's folders; repeatable. A file that is no .caf or .dba is invalid
    /// input, and one that cannot be read is an error.
    #[arg(long = "anim-from", value_name = "ENTRY_OR_FILE")]
    pub(crate) animation_sources: Vec<String>,
}
