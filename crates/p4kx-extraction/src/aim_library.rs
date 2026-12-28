// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use p4kx_model::{AimDefinition, AimDirection, AimMotion, AimPose, Animation, Bone};

use crate::animation_set::{names, stem};
use crate::sound::read_capped;
use crate::{AnimationSet, PathIndex};

const IMAGE: &str = "Data/Animations/DirectionalBlends.img";
const MAX_PARAMETERS: u64 = 4 << 20;
const MAX_IMAGE: u64 = 64 << 20;

/// How a directional pose is applied to an animation selection.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum AimRequest {
    /// Apply a single sample to the bind pose.
    Still(AimMotion),
    /// Add a baked version of the single selected base clip.
    Overlay(AimMotion),
}

impl From<AimDirection> for AimRequest {
    fn from(direction: AimDirection) -> Self {
        Self::Still(AimMotion::Angles(direction))
    }
}

/// Why an explicit directional pose selection failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum AimSelectionError {
    /// One of the requested angles is outside neutral aim space.
    #[error("AIM yaw must be within ±180° and pitch within ±90°")]
    Angles,
    /// No registered pose matches the selector.
    #[error("no compatible AIM pose named {0}")]
    Missing(String),
    /// The selector matches several registered paths.
    #[error("ambiguous AIM name, specify its full path")]
    Ambiguous,
    /// The requested blend has an invalid transform.
    #[error("degenerate AIM blend")]
    Degenerate,
    /// The overlay needs one matching base.
    #[error("select exactly one timed animation for the AIM overlay")]
    Selection,
    /// The requested layer cannot be evaluated.
    #[error(transparent)]
    Motion(#[from] p4kx_model::AimError),
}

/// Directional records bound by the model's sibling CHRPARAMS.
#[derive(Debug)]
pub struct AimLibrary {
    poses: Vec<AimPose>,
    inputs: Vec<PathBuf>,
}

impl AimLibrary {
    /// Reads the model's directional definition and shared image within separate byte limits.
    ///
    /// # Errors
    /// Returns an error when the pair is missing, too large or incompatible.
    pub fn from_archive(index: &PathIndex<'_>, model: &str, bones: &[Bone]) -> io::Result<Self> {
        let (stem, _) = model.rsplit_once('.').ok_or_else(missing_definition)?;
        let params = archive_bytes(index, &format!("{stem}.chrparams"), MAX_PARAMETERS)?;
        let definition = AimDefinition::read(&params, bones).ok_or_else(missing_definition)?;
        let image = archive_bytes(index, IMAGE, MAX_IMAGE)?;
        Self::read(&definition, &image, Vec::new())
    }

    /// Reads the sibling CHRPARAMS and the directional image in the extracted Data tree.
    ///
    /// # Errors
    /// Returns an error when the pair is missing, too large or incompatible.
    pub fn from_disk(model: &Path, bones: &[Bone]) -> io::Result<Self> {
        let model = model.canonicalize()?;
        let params = model.with_extension("chrparams");
        let bytes = disk_bytes(&params, MAX_PARAMETERS)?;
        let definition = AimDefinition::read(&bytes, bones).ok_or_else(missing_definition)?;
        let data = model.ancestors().find(|dir| {
            dir.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("Data"))
        });
        let image = data.map_or_else(
            || model.with_file_name("DirectionalBlends.img"),
            |dir| dir.join("Animations/DirectionalBlends.img"),
        );
        Self::read(
            &definition,
            &disk_bytes(&image, MAX_IMAGE)?,
            vec![params, image],
        )
    }

    fn read(definition: &AimDefinition, image: &[u8], inputs: Vec<PathBuf>) -> io::Result<Self> {
        let poses = definition.poses(image).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid directional blend image",
            )
        })?;
        Ok(Self { poses, inputs })
    }

    /// Returns the compatible directional records in image order.
    #[must_use]
    pub fn into_poses(self) -> Vec<AimPose> {
        self.poses
    }

    /// Adds one uniquely named direction to the export, protecting its disk inputs.
    ///
    /// # Errors
    /// Fails for a missing or ambiguous name or an invalid blend.
    pub fn append(
        self,
        set: &mut AnimationSet,
        name: &str,
        request: impl Into<AimRequest>,
    ) -> Result<(), AimSelectionError> {
        let mut matches = self
            .poses
            .iter()
            .filter(|pose| names(name, stem(pose.path()), &format!("Data/{}", pose.path())));
        let pose = matches
            .next()
            .ok_or_else(|| AimSelectionError::Missing(name.to_owned()))?;
        if matches.next().is_some() {
            return Err(AimSelectionError::Ambiguous);
        }
        let animation = match request.into() {
            AimRequest::Still(AimMotion::Angles(direction)) => pose
                .sample(direction)
                .ok_or(AimSelectionError::Degenerate)?,
            AimRequest::Still(motion) => pose.bake(None, motion)?,
            AimRequest::Overlay(motion) => {
                let [base] = set.animations.as_slice() else {
                    return Err(AimSelectionError::Selection);
                };
                pose.bake(Some(base), motion)?
            }
        };
        set.inputs.extend(self.inputs);
        set.push_aim(animation);
        Ok(())
    }
}

impl AnimationSet {
    /// Appends a sampled directional pose without treating its source as a timed clip.
    pub fn push_aim(&mut self, animation: Animation) {
        self.origins.push(animation.path.clone());
        self.animations.push(animation);
    }
}

fn missing_definition() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "no compatible CHRPARAMS directional definition",
    )
}

fn archive_bytes(index: &PathIndex<'_>, path: &str, limit: u64) -> io::Result<Vec<u8>> {
    let entry = index
        .find(path)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.to_owned()))?;
    let reader = index
        .archive()
        .open_entry(entry)
        .map_err(io::Error::other)?;
    capped(reader, entry.uncompressed_size(), limit)
}

fn disk_bytes(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    capped(file, len, limit)
}

fn capped(reader: impl io::Read, len: u64, limit: u64) -> io::Result<Vec<u8>> {
    read_capped(reader, len, limit)?.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("directional input exceeds {limit} bytes"),
        )
    })
}
