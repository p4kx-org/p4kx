// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use p4kx_extraction::ArchiveMaterialRead;
use p4kx_model::{MaterialStatus, material_library_path};
use rayon::iter::{IntoParallelRefIterator, ParallelIterator};

use super::{Key, Loaded, Outcome, javelin_materials};
use crate::build::library_key_of;
use crate::interior::InteriorWatch;
use crate::interior::walk::{LibraryChoice, Placement};
use crate::{ArchiveModels, AssemblyError, ModelProvider};

pub(super) struct Libraries {
    reads: HashMap<Key, Arc<ArchiveMaterialRead>>,
    unnamed: Arc<ArchiveMaterialRead>,
}

impl Libraries {
    pub(super) fn read(
        placements: &[Placement],
        resolved: &[Option<(Key, String)>],
        outcomes: &HashMap<Key, Outcome>,
        providers: &[ArchiveModels<'_>],
        watch: &InteriorWatch<'_>,
    ) -> Result<Self, AssemblyError> {
        // The first placed model supplies the original spelling of a shared library path.
        let mut models = HashSet::with_capacity(outcomes.len());
        let named = resolved.iter().flatten().filter_map(|(key, _)| {
            if !models.insert(key) {
                return None;
            }
            let Outcome::Loaded(loaded) = outcomes.get(key)? else {
                return None;
            };
            let library = library_key(key.0, loaded, None)?;
            let name = loaded.model.material_library.as_deref()?;
            Some((library, loaded.entry.as_str(), name))
        });
        let mut seen = HashSet::new();
        let wanted: Vec<(Key, &str, &str)> = named
            .chain(chosen_libraries(placements, resolved, outcomes))
            .filter(|(key, _, _)| seen.insert(key.clone()))
            .collect();
        let mut libraries: HashMap<_, _> = wanted
            .par_iter()
            .filter_map(|(key, entry, name)| {
                if watch.is_cancelled() {
                    return None;
                }
                let provider = providers.get(key.0)?;
                let mut read = provider.library_observed(entry, name);
                // A packaged brush can name an Engine asset mounted by the outer archive.
                if key.0 != 0
                    && let MaterialStatus::Missing {
                        target: Some(target),
                        ..
                    } = &read.status
                    && target
                        .split_once('/')
                        .is_some_and(|(root, _)| root.eq_ignore_ascii_case("Engine"))
                    && let Some(root) = providers.first()
                {
                    read = root.library_observed(entry, name);
                }
                Some((key.clone(), Arc::new(read)))
            })
            .collect();
        if watch.is_cancelled() {
            return Err(AssemblyError::Cancelled);
        }
        for (key, entry, _) in &wanted {
            if key.0 == 0
                && let Some(base) = javelin_materials::sibling(&key.1)
                && libraries
                    .get(key)
                    .is_some_and(|read| matches!(read.status, MaterialStatus::Missing { .. }))
                && let Some(provider) = providers.first()
            {
                libraries
                    .entry((0, library_key_of(base, entry)))
                    .or_insert_with(|| Arc::new(provider.library_observed(entry, base)));
            }
        }
        Ok(Self {
            reads: libraries,
            unnamed: Arc::new(ArchiveMaterialRead::unobserved(MaterialStatus::Unnamed)),
        })
    }

    pub(super) fn for_placement(
        &self,
        layer: usize,
        loaded: &Loaded,
        placement: &Placement,
    ) -> Arc<ArchiveMaterialRead> {
        let lookup =
            |chosen| library_key(layer, loaded, chosen).and_then(|key| self.reads.get(&key));
        if let Some(LibraryChoice::Entity(name)) = &placement.library {
            return Arc::clone(lookup(Some(name)).unwrap_or(&self.unnamed));
        }
        let original = lookup(None).unwrap_or(&self.unnamed);
        if matches!(original.status, MaterialStatus::Missing { .. })
            && let Some(path) = chosen_path(placement, loaded)
            && let Some(selected) = lookup(Some(path))
            && matches!(selected.status, MaterialStatus::Loaded(_))
        {
            return Arc::clone(selected);
        }
        if layer == 0
            && matches!(original.status, MaterialStatus::Missing { .. })
            && let Some((_, key)) = library_key(layer, loaded, None)
            && let Some(base) = javelin_materials::sibling(&key)
            && let Some(selected) = lookup(Some(base))
            && let Some(library) = selected.status.library()
            && javelin_materials::compatible(&key, &loaded.entry, &loaded.model, library)
        {
            return Arc::clone(selected);
        }
        Arc::clone(original)
    }
}

/// Keys the placement or model library relative to the selected archive entry.
fn library_key(layer: usize, loaded: &Loaded, chosen: Option<&str>) -> Option<Key> {
    let name = chosen.or(loaded.model.material_library.as_deref())?;
    Some((layer, library_key_of(name, &loaded.entry)))
}

/// An included path may qualify a bare model name only when both name the same library.
fn chosen_path<'a>(placement: &'a Placement, loaded: &Loaded) -> Option<&'a str> {
    match placement.library.as_ref()? {
        LibraryChoice::Entity(name) => Some(name),
        LibraryChoice::Included(path) => {
            let name = loaded.model.material_library.as_deref()?;
            if name.contains(['/', '\\']) {
                return None;
            }
            let library = material_library_path(path)?;
            let (_, stem) = library.rsplit_once('/')?;
            stem.eq_ignore_ascii_case(&material_library_path(name)?)
                .then_some(path)
        }
    }
}

/// Returns the libraries the placements choose themselves, for the models that were read.
fn chosen_libraries<'a>(
    placements: &'a [Placement],
    resolved: &'a [Option<(Key, String)>],
    outcomes: &'a HashMap<Key, Outcome>,
) -> impl Iterator<Item = (Key, &'a str, &'a str)> {
    placements
        .iter()
        .zip(resolved)
        .filter_map(move |(placement, found)| {
            let (key, _) = found.as_ref()?;
            let Some(Outcome::Loaded(loaded)) = outcomes.get(key) else {
                return None;
            };
            let name = chosen_path(placement, loaded)?;
            Some((
                library_key(key.0, loaded, Some(name))?,
                loaded.entry.as_str(),
                name,
            ))
        })
}
