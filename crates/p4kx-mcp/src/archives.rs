// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::time::SystemTime;

use p4kx_assembly::audio::{ArchiveAudio, AudioIndex};
use p4kx_channels::ChannelKind;
use p4kx_extraction::{
    Archive, Build, DataForge, DataForgeOrigin, DataForgeSource, EntryTree, FileStamp, PathIndex,
    PathKeys, is_dataforge_file,
};

use crate::container::Containers;
use crate::error::ToolError;
use crate::forge_file::{ForgeFile, ForgeSource};
use crate::forge_state::ForgeState;
use crate::gate::Gate;
use crate::key_report;
use crate::key_stamp::Replaceable;
use crate::keys::KeyChoice;
use crate::loadout_cache::LoadoutCache;
use crate::query_selection_sources::SelectionReceipt;

/// How many opened Archives stay in memory.
const CAPACITY: usize = 2;

/// Cursor identity for an opened archive or a standalone DataForge file.
#[derive(Hash)]
pub(crate) struct InputVersion<'input> {
    pub(crate) path: &'input Path,
    pub(crate) len: u64,
    pub(crate) modified: Option<SystemTime>,
    pub(crate) build: Option<&'input Build>,
}

/// The Archives opened so far; an Archive whose file changed on disk is opened again.
///
/// The most recently used ones are kept. One that was dropped from them while a call still uses
/// it is found again as long as that call holds it, so an Archive and its DataForge are never
/// in memory twice. One Archive is opened at a time, so concurrent calls for the same Archive
/// read its directory once.
#[derive(Debug, Default)]
pub(crate) struct Archives {
    kept: Mutex<Kept>,
    opening: Mutex<()>,
    keys: KeyChoice,
    decoders: Gate,
    files: Mutex<Vec<(PathBuf, Arc<ForgeFile>)>>,
}

#[derive(Debug, Default)]
struct Kept {
    recent: Vec<(PathBuf, Arc<Opened>)>,
    alive: Vec<(PathBuf, Weak<Opened>)>,
}

/// An opened Archive with what is built from it once and kept while it stays open: its
/// [`EntryTree`], its DataForge and the selection of the last Query.
#[derive(Debug)]
pub(crate) struct Opened {
    archive: Archive,
    notice: Option<String>,
    tree: OnceLock<EntryTree>,
    keys: OnceLock<PathKeys>,
    building: Mutex<()>,
    audio: Replaceable<AudioIndex>,
    forge: ForgeState,
    containers: Containers,
    loadouts: LoadoutCache,
}

impl Opened {
    /// Returns the containers opened from this Archive.
    pub(crate) const fn containers(&self) -> &Containers {
        &self.containers
    }

    /// Returns the Loadout trees resolved from this Archive.
    pub(crate) const fn loadouts(&self) -> &LoadoutCache {
        &self.loadouts
    }

    fn new(archive: Archive, decoders: Gate) -> Self {
        Self {
            notice: ChannelKind::of_archive(archive.path()).notice(),
            archive,
            tree: OnceLock::new(),
            keys: OnceLock::new(),
            building: Mutex::new(()),
            audio: Replaceable::default(),
            forge: ForgeState::default(),
            containers: Containers::new(decoders),
            loadouts: LoadoutCache::default(),
        }
    }

    /// Returns the Archive.
    pub(crate) const fn archive(&self) -> &Archive {
        &self.archive
    }

    /// Returns the notice that the Archive belongs to a test build, or `None` for any other.
    pub(crate) fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// Binds a cursor to both the archive file and its full build manifest identity.
    pub(crate) fn version(&self) -> InputVersion<'_> {
        InputVersion {
            path: self.archive.path(),
            len: self.archive.file_len(),
            modified: self.archive.file_modified(),
            build: self.archive.build(),
        }
    }

    fn is_version(&self, stamp: FileStamp, build: Option<&Build>) -> bool {
        let version = self.version();
        version.len == stamp.size()
            && version.modified == stamp.modified()
            && version.build == build
    }

    /// Returns the folder tree, building it on first use.
    pub(crate) fn tree(&self) -> &EntryTree {
        if let Some(tree) = self.tree.get() {
            return tree;
        }
        let _turn = self.building.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(tree) = self.tree.get() {
            return tree;
        }
        let built = EntryTree::build(&self.archive);
        self.tree.get_or_init(|| built)
    }

    /// Returns the audio index, reading every ATL definition and soundbank on first use; calls
    /// meanwhile wait for that read. An index built with encrypted Entries unread is read again
    /// once the Archive has another key; a call that reuses an index reports the key use of its
    /// build.
    pub(crate) fn audio_index(&self) -> Arc<AudioIndex> {
        self.audio
            .get_or_build(&self.archive, || AudioIndex::build(&self.archive))
    }

    /// Returns the audio of the Archive over `index`, which [`Opened::audio_index`] returned.
    pub(crate) const fn audio<'a>(&'a self, index: &'a AudioIndex) -> ArchiveAudio<'a> {
        ArchiveAudio::with_index(&self.archive, index)
    }

    /// Returns the Entries by path, hashing the paths on first use.
    pub(crate) fn index(&self) -> PathIndex<'_> {
        self.keys
            .get_or_init(|| PathKeys::new(&self.archive))
            .index(&self.archive)
    }

    /// Runs work against the DataForge and its retained original input.
    pub(crate) fn with_dataforge_origin<T, F>(&self, work: F) -> Result<T, ToolError>
    where
        T: Send + 'static,
        F: FnOnce(&DataForge<'_>, String, &DataForgeOrigin) -> Result<T, ToolError>
            + Send
            + 'static,
    {
        let archive = self.archive.path().display().to_string();
        let carry = key_report::carry();
        self.forge.with_origin(
            || self.forge_source().load(),
            archive,
            move |forge, archive, origin| key_report::adopt(carry, || work(forge, archive, origin)),
        )
    }

    /// Returns the selection of the last Query run if it was of `query`.
    pub(crate) fn selection(&self, query: &str) -> Option<Arc<SelectionReceipt>> {
        self.forge.selection(query)
    }

    /// Keeps `records` as the selection of the last Query run, which was of `query`.
    pub(crate) fn keep_selection(&self, query: &str, records: Arc<SelectionReceipt>) {
        self.forge.keep_selection(query, records);
    }

    /// Reads the DataForge if that has not happened yet, without running any work on it.
    pub(crate) fn load_dataforge(&self) -> Result<(), ToolError> {
        self.forge.load(|| self.forge_source().load())
    }

    const fn forge_source(&self) -> DataForgeSource<'_> {
        DataForgeSource::Archive(&self.archive)
    }
}

impl Archives {
    /// Creates the cache; Archives are opened with the key `keys` chooses, and their containers
    /// are decoded under a permit of `decoders`.
    pub(crate) fn new(keys: KeyChoice, decoders: Gate) -> Self {
        Self {
            keys,
            decoders,
            ..Self::default()
        }
    }

    /// Returns the Archive at `path`, opening it unless it is open and unchanged. An Archive that
    /// has no key yet, or whose key was found not to fit, gets the one chosen now, so a key stored
    /// since it was opened applies.
    pub(crate) fn get(&self, path: &Path) -> Result<Arc<Opened>, ToolError> {
        let opened = self.opened(path)?;
        let archive = opened.archive();
        if (!archive.has_key() || archive.take_key_request())
            && let Some(key) = self.keys.current()?
        {
            archive.set_key(key);
        }
        Ok(opened)
    }

    /// Returns the DataForge input at `path`: the file itself when its content is a DataForge
    /// header, otherwise the Archive at `path` as [`Archives::get`] opens it.
    pub(crate) fn forge(&self, path: &Path) -> Result<ForgeSource, ToolError> {
        if is_dataforge_file(path).unwrap_or(false) {
            return Ok(ForgeSource::File(self.file(path)));
        }
        self.get(path).map(ForgeSource::Archive)
    }

    /// Returns the DataForge file at `path`, kept while the file stays unchanged.
    fn file(&self, path: &Path) -> Arc<ForgeFile> {
        let key = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let stamp = FileStamp::of(&key).ok();
        let mut files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(index) = files
            .iter()
            .position(|(known, file)| *known == key && file.is_stamp(stamp))
        {
            let item = files.remove(index);
            let file = Arc::clone(&item.1);
            files.insert(0, item);
            return file;
        }
        let file = Arc::new(ForgeFile::new(path.to_path_buf(), stamp));
        files.retain(|(known, _)| *known != key);
        files.insert(0, (key, Arc::clone(&file)));
        files.truncate(CAPACITY);
        file
    }

    fn opened(&self, path: &Path) -> Result<Arc<Opened>, ToolError> {
        let key = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if let Some(opened) = self.cached(&key, path) {
            return Ok(opened);
        }
        let opening = self.opening.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(opened) = self.cached(&key, path) {
            return Ok(opened);
        }
        let archive = Archive::open(path).map_err(|source| ToolError::Open {
            path: path.to_path_buf(),
            source,
        })?;
        let opened = Arc::new(Opened::new(archive, self.decoders.clone()));
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.recent.retain(|(known, _)| *known != key);
        kept.alive.push((key.clone(), Arc::downgrade(&opened)));
        kept.recent.insert(0, (key, Arc::clone(&opened)));
        kept.recent.truncate(CAPACITY);
        drop(kept);
        drop(opening);
        Ok(opened)
    }

    fn cached(&self, key: &Path, path: &Path) -> Option<Arc<Opened>> {
        let stamp = FileStamp::of(key).ok()?;
        // The manifest sits next to the requested path, including when it is a symlink.
        let build = Build::read_from(path.parent()?).ok()?;
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.alive.retain(|(_, weak)| weak.strong_count() > 0);
        if let Some(index) = kept
            .recent
            .iter()
            .position(|(known, opened)| known == key && opened.is_version(stamp, build.as_ref()))
        {
            let item = kept.recent.remove(index);
            let opened = Arc::clone(&item.1);
            kept.recent.insert(0, item);
            return Some(opened);
        }
        let opened = kept.alive.iter().find_map(|(known, weak)| {
            (known == key)
                .then(|| weak.upgrade())
                .flatten()
                .filter(|opened| opened.is_version(stamp, build.as_ref()))
        })?;
        kept.recent.retain(|(known, _)| known != key);
        kept.recent
            .insert(0, (key.to_path_buf(), Arc::clone(&opened)));
        kept.recent.truncate(CAPACITY);
        drop(kept);
        Some(opened)
    }
}

#[cfg(test)]
mod tests;
