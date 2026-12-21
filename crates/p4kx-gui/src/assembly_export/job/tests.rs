// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, Write};
use std::path::PathBuf;

use p4kx_assembly::LoadoutChanges;
use p4kx_extraction::{
    CancelToken, GlbOptions, Guid, LoadedTexture, MaterialMode, TextureLoadError, TextureLoader,
};
use p4kx_settings::ModelMaterials;

use super::stop::StoppableTextures;
use super::{AssemblyExportForm, Observed, Request, Shared, Subject};

#[test]
fn only_entity_glbs_in_colour_mode_sample_textures() {
    let mut request = Request {
        blender: crate::assembly_export::BlenderOptions::default(),
        subject: Subject::Entity {
            guid: Guid::default(),
            changes: LoadoutChanges::default(),
            interior: false,
        },
        name: String::new(),
        file: PathBuf::new(),
        form: AssemblyExportForm::Glb,
        lod: 2,
        materials: ModelMaterials::Colours,
        texture_mip: 3,
        vertex_colours: false,
        #[cfg(feature = "test-hooks")]
        pause: crate::hold::Pause::default(),
    };
    let colours = GlbOptions::default()
        .with_lod(request.lod)
        .with_materials(MaterialMode::Colours)
        .with_texture_mip(request.texture_mip)
        .without_vertex_colours();
    assert_eq!(request.options(), colours.with_colour_samples());

    request.materials = ModelMaterials::Textures;
    assert_eq!(
        request.options(),
        colours.with_materials(MaterialMode::Textures)
    );

    request.materials = ModelMaterials::Colours;
    request.form = AssemblyExportForm::Package;
    assert_eq!(request.options(), colours, "Blender package");

    request.form = AssemblyExportForm::Glb;
    request.subject = Subject::Container { chain: Vec::new() };
    assert_eq!(request.options(), colours, "standalone interior");
}

/// A writer that cancels the export while it takes the first chunk.
struct Cancelling(CancelToken);

impl Write for Cancelling {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.0.cancel();
        Ok(buffer.len().min(2))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_write_after_the_cancel_fails_instead_of_being_retried_forever() {
    let cancel = CancelToken::new();
    let shared = Shared::default();
    let mut observed = Observed {
        inner: Cancelling(cancel.clone()),
        cancel: &cancel,
        written: &shared.done,
    };

    let result = observed.write_all(b"glTF binary");

    let error = result.expect_err("the second chunk meets the cancel");
    assert_eq!(error.kind(), io::ErrorKind::Other, "no retry by write_all");
    assert_eq!(shared.progress().done, 2, "only the first chunk counted");
}

struct FourByFour;

impl TextureLoader for FourByFour {
    fn load(&self, _path: &str, _mip: u32) -> Result<LoadedTexture, TextureLoadError> {
        Err(TextureLoadError::NotFound)
    }

    fn dimensions(&self, _path: &str, _mip: u32) -> Result<Option<(u32, u32)>, TextureLoadError> {
        Ok(Some((4, 4)))
    }
}

#[test]
fn header_reads_stop_after_the_cancel() {
    let cancel = CancelToken::new();
    let inner = FourByFour;
    let textures = StoppableTextures {
        textures: &inner,
        cancel: &cancel,
    };

    assert!(matches!(textures.dimensions("a.dds", 0), Ok(Some((4, 4)))));
    cancel.cancel();

    assert!(textures.dimensions("a.dds", 0).is_err(), "stopped");
}

#[test]
fn an_export_that_is_not_cancelled_counts_what_it_wrote() {
    let cancel = CancelToken::new();
    let shared = Shared::default();
    let mut observed = Observed {
        inner: Vec::new(),
        cancel: &cancel,
        written: &shared.done,
    };

    observed.write_all(b"abcd").expect("a vector takes it");

    assert_eq!(shared.progress().done, 4);
}
