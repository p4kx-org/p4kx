// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;
use std::io;

use effect_cache::select::ShaderSource;
use effect_cache::{GenMasks, Permutation, ShaderCacheError, ShaderPak, name};
use p4kx_extraction::{Archive, find_entry, read_bytes};

const MAX_BIN: usize = 16 << 20;
const MAX_FLAGS: usize = 32 << 20;

struct Store {
    archive: Archive,
    permutations: Vec<Permutation>,
    blocks: HashMap<String, usize>,
    bins: HashMap<String, usize>,
}

fn container(archive: &Archive, path: &str) -> Result<Archive, String> {
    let entry = find_entry(archive, path).ok_or_else(|| format!("missing {path}"))?;
    archive
        .open_container(entry)
        .map_err(|error| error.to_string())
}

fn bytes(archive: &Archive, index: usize) -> Result<Vec<u8>, ShaderCacheError> {
    let entry = archive
        .entries()
        .get(index)
        .ok_or_else(|| io::Error::other("invalid shader entry"))?;
    if entry.uncompressed_size() > MAX_BIN as u64 {
        return Err(io::Error::other("shader entry exceeds 16 MiB").into());
    }
    let data = read_bytes(archive, entry, 0, MAX_BIN).map_err(io::Error::other)?;
    if data.bytes.len() as u64 != entry.uncompressed_size() {
        return Err(io::Error::other("incomplete shader entry").into());
    }
    Ok(data.bytes)
}

fn masks(archive: &Archive) -> Result<GenMasks, String> {
    let mut files = Vec::new();
    let mut left = MAX_FLAGS;
    for (index, entry) in archive.entries().iter().enumerate() {
        if entry
            .path()
            .rsplit_once('.')
            .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("ext"))
        {
            let data = bytes(archive, index).map_err(|e| e.to_string())?;
            left = left
                .checked_sub(data.len())
                .ok_or("shader flags exceed 32 MiB")?;
            files.push((entry.path(), String::from_utf8_lossy(&data).into_owned()));
        }
    }
    Ok(GenMasks::from_ext_files(
        files.iter().map(|(path, text)| (*path, text.as_str())),
    ))
}

pub(super) fn open(archive: &Archive) -> Result<ShaderSource, String> {
    let flags = masks(&container(archive, "Engine/ShaderCache_EXT.pak")?)?;
    let archive = container(archive, "Engine/ShaderCache_Vulkan.pak")?;
    let mut permutations = Vec::new();
    let mut blocks = HashMap::new();
    let mut bins = HashMap::new();
    for (index, entry) in archive.entries().iter().enumerate() {
        let path = entry.path();
        if let Some(perm) = name::parse(path) {
            blocks.insert(perm.path.clone(), index);
            permutations.push(perm);
        } else if let Some((stem, ext)) = path
            .rsplit(['/', '\\'])
            .next()
            .and_then(|f| f.rsplit_once('.'))
            && (ext.eq_ignore_ascii_case("cfxb") || ext.eq_ignore_ascii_case("cfib"))
        {
            bins.entry(stem.to_owned()).or_insert(index);
        }
    }
    if permutations.is_empty() {
        return Err("shader cache contains no permutations".to_owned());
    }
    ShaderSource::open(
        Box::new(Store {
            archive,
            permutations,
            blocks,
            bins,
        }),
        flags,
    )
}

impl ShaderPak for Store {
    fn permutations(&self) -> &[Permutation] {
        &self.permutations
    }

    fn read_block(&self, perm: &Permutation) -> Result<Vec<u8>, ShaderCacheError> {
        let index = self
            .blocks
            .get(&perm.path)
            .ok_or_else(|| ShaderCacheError::EntryNotFound(perm.path.clone()))?;
        bytes(&self.archive, *index)
    }

    fn read_shader_bin(&self, stem: &str) -> Result<Vec<u8>, ShaderCacheError> {
        let index = bin(&self.bins, stem)
            .ok_or_else(|| ShaderCacheError::EntryNotFound(stem.to_owned()))?;
        bytes(&self.archive, index)
    }
}

fn bin(bins: &HashMap<String, usize>, stem: &str) -> Option<usize> {
    bins.get(stem).copied().or_else(|| {
        let mut matches = bins
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case(stem));
        let (_, &index) = matches.next()?;
        matches.next().is_none().then_some(index)
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn includes_need_an_exact_or_unique_case_insensitive_name() {
        let mut bins = std::collections::HashMap::from([("Common".into(), 1)]);
        assert_eq!(super::bin(&bins, "common"), Some(1));
        bins.insert("COMMON".into(), 2);
        assert_eq!(super::bin(&bins, "common"), None);
        assert_eq!(super::bin(&bins, "Common"), Some(1));
    }
}
