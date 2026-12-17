// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use p4kx_archive::{Archive, Entry};
use p4kx_model::{
    CompanionError, CompanionPath, CompanionResolver, MaterialCompanion, MaterialCompanionUse,
    MaterialReadObservation, MaterialReadOrigin, MaterialRequest, ModelFile,
};
use thiserror::Error;

use crate::archive_material_reference;
use crate::chunk_source::MAX_CHUNK_FILE_LEN;
use crate::disk_case::CaseIndex;
use crate::entry_path::relative_path;
use crate::path_index::PathIndex;
use crate::sound::read_capped;
use crate::source_provenance::ModelArchiveSource;
use crate::source_provenance::model_material_origins::MaterialObservation;
use crate::texture_grey::TextureVerdicts;

/// The largest `.mtl` file a model's material library is read from, in bytes.
pub(crate) const MAX_MATERIAL_LEN: u64 = 16 << 20;

/// A companion a resolver refuses to read.
#[derive(Debug, Error)]
enum RefusedCompanion {
    #[error("{0} is no plain file name")]
    NotAFileName(String),
    #[error("{name} is larger than {limit} bytes")]
    TooLarge { name: String, limit: u64 },
}

/// Fetches the companions of a model Entry from the Entries in the same folder of the Archive and
/// its material library from the corresponding archive mount.
pub(crate) struct ArchiveCompanions<'i, 'a> {
    pub(crate) index: &'i PathIndex<'a>,
    pub(crate) folder: &'i str,
    pub(crate) verdicts: &'i TextureVerdicts,
    pub(crate) model_sources: Option<&'i mut Vec<ModelArchiveSource>>,
    pub(crate) material_observation: Option<MaterialObservation<'i>>,
    pub(crate) material_fields: Option<&'i mut dyn FnMut(MaterialReadObservation<'_>)>,
}

impl CompanionResolver for ArchiveCompanions<'_, '_> {
    fn material_request(&self, name: &str) -> Result<MaterialRequest, CompanionError> {
        let request = archive_material_reference::request(name)?;
        let target = archive_material_reference::target(self.index, self.folder, &request)?;
        Ok(request.with_target(target))
    }

    fn resolve(&mut self, path: CompanionPath<'_>) -> Result<Option<Vec<u8>>, CompanionError> {
        self.read_companion(path, None)
    }

    fn resolve_model_file(
        &mut self,
        file: ModelFile,
        name: &str,
    ) -> Result<Option<Vec<u8>>, CompanionError> {
        self.read_companion(CompanionPath::Sibling(name), Some(file))
    }

    fn resolve_material_file(&mut self, path: CompanionPath<'_>) -> MaterialCompanion {
        let (entry, limit) = match self.companion_entry(path) {
            Ok(Some(selected)) => selected,
            Ok(None) => return MaterialCompanion::unobserved(Ok(None)),
            Err(error) => return MaterialCompanion::unobserved(Err(error)),
        };
        let archive = self.index.archive();
        let origin = self.material_observation.as_ref().and_then(|observation| {
            archive
                .entry_origin(entry)
                .map(|origin| observation.reads.register(origin))
        });
        MaterialCompanion {
            bytes: read_entry(archive, entry, limit).map(Some),
            origin,
        }
    }

    fn observe_material(
        &mut self,
        usage: MaterialCompanionUse,
        origin: Option<&MaterialReadOrigin>,
    ) {
        if let Some(observation) = &mut self.material_observation
            && let Some(used) = observation.used.as_mut()
            && let Some(entry) = origin.and_then(|token| observation.reads.origin(token))
        {
            used.record(usage, entry);
        }
    }

    fn observe_material_fields(&mut self) -> Option<&mut dyn FnMut(MaterialReadObservation<'_>)> {
        self.material_fields
            .as_mut()
            .map(|observer| &mut **observer as _)
    }

    fn texture_is_grey(&mut self, file: &str) -> Option<bool> {
        self.verdicts.is_grey(self.index, file)
    }
}

impl<'a> ArchiveCompanions<'_, 'a> {
    fn read_companion(
        &mut self,
        path: CompanionPath<'_>,
        model_file: Option<ModelFile>,
    ) -> Result<Option<Vec<u8>>, CompanionError> {
        let Some((entry, limit)) = self.companion_entry(path)? else {
            return Ok(None);
        };
        let archive = self.index.archive();
        let bytes = read_entry(archive, entry, limit)?;
        if let (Some(file), Some(sources)) = (model_file, self.model_sources.as_mut()) {
            sources.push(ModelArchiveSource::new(file, archive.entry_origin(entry)));
        }
        Ok(Some(bytes))
    }

    fn companion_entry(
        &self,
        path: CompanionPath<'_>,
    ) -> Result<Option<(&'a Entry, u64)>, CompanionError> {
        let (entry_path, limit) = match path {
            CompanionPath::Sibling(name) => {
                let name = plain_name(name)?;
                let entry_path = if self.folder.is_empty() {
                    name.to_owned()
                } else {
                    format!("{}\\{name}", self.folder)
                };
                (entry_path, MAX_CHUNK_FILE_LEN)
            }
            CompanionPath::Material(library) => (
                archive_material_reference::library_path(library),
                MAX_MATERIAL_LEN,
            ),
            _ => return Ok(None),
        };
        let entry = match path {
            CompanionPath::Material(_) => {
                archive_material_reference::unique_entry(self.index, &entry_path)?
            }
            _ => self.index.find(&entry_path),
        };
        Ok(entry.map(|entry| (entry, limit)))
    }
}

fn read_entry(archive: &Archive, entry: &Entry, limit: u64) -> Result<Vec<u8>, CompanionError> {
    let reader = archive.open_entry(entry)?;
    read_capped(reader, entry.uncompressed_size(), limit)?
        .ok_or_else(|| too_large(entry.path(), limit))
}

/// Fetches the companions of a model file from the files next to it.
pub(crate) struct DiskCompanions<'p> {
    pub(crate) folder: &'p Path,
    pub(crate) read: Vec<PathBuf>,
    pub(crate) absent: Option<PathBuf>,
    pub(crate) case: CaseIndex,
}

impl CompanionResolver for DiskCompanions<'_> {
    fn resolve(&mut self, path: CompanionPath<'_>) -> Result<Option<Vec<u8>>, CompanionError> {
        let (file_name, limit) = match path {
            CompanionPath::Sibling(name) => (plain_name(name)?.to_owned(), MAX_CHUNK_FILE_LEN),
            CompanionPath::Material(library) => {
                let last = library.rsplit('/').next().unwrap_or(library);
                (
                    plain_name(&format!("{last}.mtl"))?.to_owned(),
                    MAX_MATERIAL_LEN,
                )
            }
            _ => return Ok(None),
        };
        let file_path = self.folder.join(file_name);
        if self.absent.as_ref() == Some(&file_path) {
            return Ok(None);
        }
        let (file, file_path) = match File::open(&file_path) {
            Ok(file) => (file, file_path),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let other_case = if cfg!(windows) {
                    None
                } else {
                    self.case.open_variant(&file_path)?
                };
                let Some(found) = other_case else {
                    self.absent = Some(file_path);
                    return Ok(None);
                };
                found
            }
            Err(error) => return Err(error.into()),
        };
        let len = file.metadata()?.len();
        let bytes = read_capped(file, len, limit)?
            .ok_or_else(|| too_large(&file_path.display().to_string(), limit))?;
        self.read.push(file_path);
        Ok(Some(bytes))
    }
}

fn plain_name(name: &str) -> Result<&str, CompanionError> {
    let single = relative_path(name).is_ok_and(|path| path.components().count() == 1);
    if single {
        Ok(name)
    } else {
        Err(RefusedCompanion::NotAFileName(name.to_owned()).into())
    }
}

fn too_large(name: &str, limit: u64) -> CompanionError {
    RefusedCompanion::TooLarge {
        name: name.to_owned(),
        limit,
    }
    .into()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use p4kx_model::{CompanionPath, CompanionResolver};

    use super::DiskCompanions;
    use crate::disk_case::CaseIndex;

    #[test]
    fn a_companion_named_with_other_case_is_read_from_the_file_it_names() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        fs::write(dir.path().join("Ship.CHUNK"), b"chunk")?;
        let mut companions = DiskCompanions {
            folder: dir.path(),
            read: Vec::new(),
            absent: None,
            case: CaseIndex::default(),
        };

        let bytes = companions.resolve(CompanionPath::Sibling("ship.chunk"));

        assert!(
            matches!(bytes, Ok(Some(ref bytes)) if bytes == b"chunk"),
            "{bytes:?}"
        );
        assert_eq!(companions.read.len(), 1);
        if cfg!(target_os = "linux") {
            assert_eq!(companions.read, [dir.path().join("Ship.CHUNK")]);
        }
        let missing = companions.resolve(CompanionPath::Sibling("other.chunk"));
        assert!(matches!(missing, Ok(None)), "{missing:?}");
        Ok(())
    }

    #[test]
    fn two_files_differing_only_in_case_leave_the_companion_absent() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        fs::write(dir.path().join("Ship.chunk"), b"1")?;
        if fs::write(dir.path().join("SHIP.chunk"), b"2").is_err()
            || fs::read_dir(dir.path())?.count() < 2
        {
            return Ok(());
        }
        let mut companions = DiskCompanions {
            folder: dir.path(),
            read: Vec::new(),
            absent: None,
            case: CaseIndex::default(),
        };

        let bytes = companions.resolve(CompanionPath::Sibling("ShIp.chunk"));

        assert!(matches!(bytes, Ok(None)), "{bytes:?}");
        assert_eq!(companions.read.len(), 0);
        Ok(())
    }
}
