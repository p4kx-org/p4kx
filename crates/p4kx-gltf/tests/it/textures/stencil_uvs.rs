// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::num::NonZeroU64;

use p4kx_chunks::ChunkFile;
use p4kx_gltf::{GlbOptions, GltfError};
use p4kx_model::{CompanionError, CompanionPath, Mesh, Model};
use p4kx_testkit::gltf::Semantic;
use p4kx_testkit::gltf::binary::Glb;
use p4kx_testkit::{CUBE_MATERIAL_LIBRARY, TestModel, TestMtl, TestMtlMaterial, TestNormals};

use super::support::TestResult;

const MASK: &str = "objects/test/hull_mask.dds";
const CAP_VERTICES: usize = 8;

fn stencil() -> TestMtlMaterial {
    TestMtlMaterial::new("hull")
        .shader("HardSurface")
        .string_gen_mask("%STENCIL_MAP%VERTCOLORS")
}

fn surface() -> TestMtlMaterial {
    stencil()
        .public_param("UseUV2ForStencil", "1")
        .texture("TexSlot7", MASK)
}

fn skin(material: &TestMtlMaterial) -> Result<Model, Box<dyn Error>> {
    let source = TestModel::two_bone_skin()
        .with_normals(TestNormals::Compressed)
        .with_second_uvs([[0.5, 0.25], [0.75, 0.5], [0.0, 0.0], [1.0, 0.0]].repeat(6));
    let mut companions = |path: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> {
        Ok(match path {
            CompanionPath::Sibling("ship.skinm") => Some(source.cgfm()),
            CompanionPath::Material(CUBE_MATERIAL_LIBRARY) => {
                Some(TestMtl::single(material).cryxml())
            }
            _ => None,
        })
    };
    Ok(Model::read(
        "ship.skin",
        &ChunkFile::parse(source.cgf())?,
        &mut companions,
    )?)
}

fn mesh_of(model: &mut Model) -> Result<&mut Mesh, Box<dyn Error>> {
    Ok(model
        .lods
        .first_mut()
        .and_then(|lod| lod.meshes.first_mut())
        .ok_or("skin mesh")?)
}

fn bytes(model: &Model, options: &GlbOptions) -> Result<Vec<u8>, GltfError> {
    let mut output = Vec::new();
    p4kx_gltf::write_glb(model, options, &mut output)?;
    Ok(output)
}

#[test]
fn one_shared_accessor_preserves_coordinates_weights_and_indices() -> TestResult {
    let mut model = skin(&surface())?;
    let options = GlbOptions::default();
    let plain = p4kx_testkit::check_glb(&bytes(&model, &options)?)?;
    let glb = p4kx_testkit::check_glb(&bytes(&model, &options.with_stencil_uvs())?)?;
    assert_eq!(
        glb.document.accessors().len(),
        plain.document.accessors().len() + 1
    );
    let source = mesh_of(&mut model)?;
    let expected = source.second_uvs.as_deref().ok_or("second UVs")?;
    let before = plain.document.meshes().next().ok_or("plain mesh")?;
    let mesh = glb.document.meshes().next().ok_or("stencilled mesh")?;
    assert_eq!(mesh.primitives().len(), 2);
    for (old, new) in before.primitives().zip(mesh.primitives()) {
        let coords = new.get(&Semantic::TexCoords(1)).ok_or("stencil UVs")?;
        assert_eq!(glb.floats(&coords), expected.as_flattened());
        for semantic in [
            Semantic::TexCoords(0),
            Semantic::Joints(0),
            Semantic::Weights(0),
            Semantic::Tangents,
        ] {
            let previous = old.get(&semantic).ok_or("plain attribute")?;
            let current = new.get(&semantic).ok_or("stencilled attribute")?;
            assert_eq!(glb.bytes(&current), plain.bytes(&previous), "{semantic:?}");
        }
        assert_eq!(
            glb.indices(&new.indices().ok_or("stencilled indices")?),
            plain.indices(&old.indices().ok_or("plain indices")?),
        );
    }
    Ok(())
}

#[test]
fn constant_caps_do_not_inherit_varying_side_uvs_for_the_same_material() -> TestResult {
    let mut model = skin(&surface())?;
    let mesh = mesh_of(&mut model)?;
    let coords = mesh.second_uvs.as_mut().ok_or("second UVs")?;
    coords
        .get_mut(..CAP_VERTICES)
        .ok_or("caps")?
        .fill([0.25, 0.75]);
    let glb = p4kx_testkit::check_glb(&bytes(&model, &GlbOptions::default().with_stencil_uvs())?)?;
    let mesh = glb.document.meshes().next().ok_or("mesh")?;
    let uses: Vec<_> = mesh
        .primitives()
        .map(|p| p.get(&Semantic::TexCoords(1)).is_some())
        .collect();
    assert_eq!(
        uses,
        [false, true],
        "only the sides have varying coordinates"
    );
    Ok(())
}

#[test]
fn omitted_or_unusable_sets_leave_the_generic_layout_unchanged() -> TestResult {
    let options = GlbOptions::default();
    let mut model = skin(&surface())?;
    let plain = bytes(&model, &options)?;
    let valid = mesh_of(&mut model)?.second_uvs.take().ok_or("second UVs")?;
    assert_eq!(
        plain,
        bytes(&model, &options)?,
        "plain GLB ignores secondary UVs"
    );
    let mut invalid = valid.clone();
    invalid.first_mut().ok_or("sample")?[0] = f32::NAN;
    for coords in [
        None,
        Some(Vec::new()),
        Some(vec![[0.25, 0.5]; valid.len()]),
        Some(invalid),
    ] {
        mesh_of(&mut model)?.second_uvs = coords;
        assert_eq!(plain, bytes(&model, &options.with_stencil_uvs())?);
    }
    let mesh = mesh_of(&mut model)?;
    mesh.second_uvs = Some(valid);
    mesh.non_finite_uvs = 1;
    assert_eq!(
        plain,
        bytes(&model, &options.with_stencil_uvs())?,
        "repaired data"
    );
    let mesh = mesh_of(&mut model)?;
    mesh.non_finite_uvs = 0;
    mesh.uvs.clear();
    assert_eq!(
        bytes(&model, &options)?,
        bytes(&model, &options.with_stencil_uvs())?,
        "no UV0"
    );
    Ok(())
}

#[test]
fn only_active_file_backed_hard_surface_stencils_request_the_extra_set() -> TestResult {
    let options = GlbOptions::default();
    for material in [
        stencil().texture("TexSlot7", MASK),
        stencil()
            .texture("TexSlot7", MASK)
            .public_param("UseUV2ForStencil", "0"),
        stencil()
            .texture("TexSlot7", MASK)
            .public_param("UseUV2ForStencil", "NaN"),
        stencil()
            .texture("TexSlot7", MASK)
            .public_param("UseUV2ForStencil", "1,0,0"),
        stencil()
            .public_param("UseUV2ForStencil", "1")
            .texture("TexSlot7", "Data/../outside.dds"),
        stencil()
            .public_param("UseUV2ForStencil", "1")
            .texture("TexSlot7", "$TintPaletteDecal"),
        stencil()
            .public_param("UseUV2ForStencil", "1")
            .texture("TexSlot8", MASK),
        surface().string_gen_mask("%OTHER_STENCIL_MAP"),
        surface().shader("Illum"),
    ] {
        let model = skin(&material)?;
        assert!(
            bytes(&model, &options)? == bytes(&model, &options.with_stencil_uvs())?,
            "unexpected stencil UVs for {material:?}"
        );
    }
    Ok(())
}

#[test]
fn the_extra_accessor_counts_towards_the_json_budget() -> TestResult {
    let model = skin(&surface())?;
    let options = GlbOptions::default();
    let plain = bytes(&model, &options)?;
    let limit = u64::try_from(Glb::from_slice(&plain)?.json.len())?;
    let bounded = options
        .with_stencil_uvs()
        .with_json_byte_budget(NonZeroU64::new(limit).ok_or("JSON")?);
    let mut sink = Vec::new();
    assert!(
        matches!(
            p4kx_gltf::write_glb(&model, &bounded, &mut sink),
            Err(GltfError::JsonBudgetExceeded { actual, budget }) if actual > budget && budget == limit
        ),
        "the stencil layout exceeds the plain budget"
    );
    assert!(sink.is_empty(), "budget failure precedes output");
    Ok(())
}
