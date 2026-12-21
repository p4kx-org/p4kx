// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Diogo Trindade

mod compiled;
mod hair_lobes;
pub mod lower;
pub mod select;
pub use compiled::*;
pub mod cfxb;
pub mod defaults;
pub mod error;
pub mod genmask;
pub mod grammar;
pub mod hlsl;

pub mod name;

pub mod reflect;
pub mod shcb;

pub use cfxb::ShaderBin;
pub use error::ShaderCacheError;
pub use genmask::{Dependency, GenMask, GenMasks};
pub use grammar::{Grammar, SUPPORTED_CACHE_VERSIONS};
pub use name::{Masks, Permutation, Stage};

pub use reflect::{Binding, EntryPoint, Member, Reflection, ResourceClass, StageVar, reflect};
pub use shcb::{SHCB_HEADER_LEN, SPIRV_MAGIC, Shcb};

/// Read a shader permutation or source bin from an indexed cache.
pub trait ShaderPak: Send + Sync {
    fn permutations(&self) -> &[Permutation];
    fn read_block(&self, perm: &Permutation) -> Result<Vec<u8>, ShaderCacheError>;
    fn read_shader_bin(&self, stem: &str) -> Result<Vec<u8>, ShaderCacheError>;

    fn read_spirv(&self, perm: &Permutation) -> Result<Vec<u8>, ShaderCacheError> {
        let block = self.read_block(perm)?;
        Ok(shcb::spirv_payload(&block)?.payload.to_vec())
    }

    fn reflect(&self, perm: &Permutation) -> Result<Reflection, ShaderCacheError> {
        reflect(&self.read_spirv(perm)?)
    }
}

impl dyn ShaderPak {
    pub fn family<'a>(&'a self, shader: &'a str) -> impl Iterator<Item = &'a Permutation> + 'a {
        self.permutations()
            .iter()
            .filter(move |p| p.shader == shader)
    }
}
