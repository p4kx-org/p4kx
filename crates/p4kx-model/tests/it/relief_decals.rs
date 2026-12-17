// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Parallax relief decals that only add relief are hidden; coloured ones are drawn.

use std::error::Error;

use p4kx_model::{
    CompanionError, CompanionPath, CompanionResolver, Material, MaterialLibrary, MaterialStatus,
};
use p4kx_testkit::{TestMtl, TestMtlMaterial};

type TestResult = Result<(), Box<dyn Error>>;

const POM_MASK: &str = "%DIFFUSE_MAP%VERTDATA%PARALLAX_OCCLUSION_MAPPING";
const DISPLACEMENT: &str = "atlas/pom_decal_displ.tif";

#[derive(Clone, Copy)]
struct Decal {
    shader: &'static str,
    diffuse: [f32; 3],
    tint_mode: Option<&'static str>,
    displacement: Option<&'static str>,
}

impl Decal {
    const RELIEF: Self = Self {
        shader: "MeshDecal",
        diffuse: [1.0; 3],
        tint_mode: Some("0"),
        displacement: Some(DISPLACEMENT),
    };

    fn material(self, name: &str) -> TestMtlMaterial {
        let material = TestMtlMaterial::new(name)
            .shader(self.shader)
            .string_gen_mask(POM_MASK)
            .diffuse(self.diffuse)
            .texture("TexSlot1", "atlas/pom_decal_diff.tif");
        let material = match self.tint_mode {
            Some(mode) => material.public_param("ETintModeType", mode),
            None => material,
        };
        match self.displacement {
            Some(file) => material.texture("TexSlot4", file),
            None => material,
        }
    }

    fn parse(self) -> Result<Material, Box<dyn Error>> {
        let file = TestMtl::multi(&[self.material("decal")]);
        let library = MaterialLibrary::parse("a", &file.cryxml())?;
        library
            .material(0)
            .cloned()
            .ok_or_else(|| "the library has no material".into())
    }

    fn is_relief(self) -> Result<bool, Box<dyn Error>> {
        Ok(self.parse()?.is_relief_decal())
    }
}

#[test]
fn a_white_parallax_decal_only_adds_relief_and_a_coloured_one_is_drawn() -> TestResult {
    let file = TestMtl::multi(&[
        Decal::RELIEF.material("relief"),
        Decal {
            diffuse: [0.06; 3],
            ..Decal::RELIEF
        }
        .material("grey"),
        Decal {
            tint_mode: Some("6"),
            ..Decal::RELIEF
        }
        .material("tinted"),
        Decal::RELIEF
            .material("flat_stencil")
            .string_gen_mask("%DIFFUSE_MAP"),
        Decal {
            displacement: None,
            ..Decal::RELIEF
        }
        .material("no_displacement"),
    ]);
    let library = MaterialLibrary::parse("a", &file.cryxml())?;

    let relief: Vec<bool> = (0..5)
        .map(|id| library.material(id).is_some_and(Material::is_relief_decal))
        .collect();
    assert_eq!(relief, [true, false, false, false, false]);
    let hidden: Vec<bool> = (0..5)
        .map(|id| library.material(id).is_some_and(Material::hidden))
        .collect();
    assert_eq!(hidden, relief, "only the relief decal is hidden");
    Ok(())
}

#[test]
fn the_white_threshold_lies_between_098_and_099() -> TestResult {
    for (diffuse, expected) in [
        ([0.99; 3], true),
        ([0.98; 3], false),
        ([1.0, 1.0, 0.98], false),
    ] {
        let decal = Decal {
            diffuse,
            ..Decal::RELIEF
        };
        assert_eq!(decal.is_relief()?, expected, "{diffuse:?}");
    }
    Ok(())
}

#[test]
fn a_missing_tint_mode_counts_as_none() -> TestResult {
    let decal = Decal {
        tint_mode: None,
        ..Decal::RELIEF
    };
    assert!(decal.is_relief()?);
    Ok(())
}

#[test]
fn the_displacement_map_may_be_spelled_disp_in_any_case() -> TestResult {
    for file in [
        "atlas/pom_decal_disp.tif",
        "atlas/POM_DECAL_DISPL.tif",
        "atlas/pom_decal_displ_01.tif",
    ] {
        let decal = Decal {
            displacement: Some(file),
            ..Decal::RELIEF
        };
        assert!(decal.is_relief()?, "{file}");
    }
    Ok(())
}

#[test]
fn the_shader_name_is_matched_in_any_case() -> TestResult {
    for (shader, expected) in [("meshdecal", true), ("MESHDECAL", true), ("Illum", false)] {
        let decal = Decal {
            shader,
            ..Decal::RELIEF
        };
        assert_eq!(decal.is_relief()?, expected, "{shader}");
    }
    Ok(())
}

#[test]
fn a_decal_without_a_displacement_slot_is_drawn() -> TestResult {
    let material = Decal {
        displacement: None,
        ..Decal::RELIEF
    }
    .parse()?;
    assert!(!material.is_relief_decal());
    assert!(!material.hidden());
    Ok(())
}

struct Resolver {
    library: Vec<u8>,
    grey: Option<bool>,
    asked: Vec<String>,
}

impl CompanionResolver for Resolver {
    fn resolve(&mut self, path: CompanionPath<'_>) -> Result<Option<Vec<u8>>, CompanionError> {
        Ok(matches!(path, CompanionPath::Material(_)).then(|| self.library.clone()))
    }

    fn texture_is_grey(&mut self, file: &str) -> Option<bool> {
        self.asked.push(file.to_owned());
        self.grey
    }
}

fn load_with(grey: Option<bool>) -> Result<(Vec<Material>, Vec<String>), Box<dyn Error>> {
    let file = TestMtl::multi(&[
        Decal::RELIEF.material("relief"),
        Decal {
            diffuse: [0.5; 3],
            ..Decal::RELIEF
        }
        .material("coloured"),
    ]);
    let mut resolver = Resolver {
        library: file.cryxml(),
        grey,
        asked: Vec::new(),
    };
    let status = MaterialStatus::load(Some("objects/test/hull"), &mut resolver);
    let library = status.library().ok_or("the library did not load")?;
    Ok((library.materials.clone(), resolver.asked))
}

#[test]
fn full_strength_normal_decals_require_a_confirmed_neutral_pom_pair() -> TestResult {
    let mask = TestMtlMaterial::new("relief")
        .shader("Illum")
        .string_gen_mask("%NORMAL_MAP%USE_DAMAGE_MAP%VERTCOLORS%DECAL%DECAL_OPACITY_MAP")
        .diffuse([1.0; 3])
        .alpha_test(0.01)
        .public_param("DecalDiffuseOpacity", "1");
    let pair = mask
        .clone()
        .texture("TexSlot2", "atlas/panel_POM_ddna.tif")
        .texture("TexSlot1", "atlas/panel_pom_diff.tif");
    let plain = mask.public_param("DecalAlphaMult", "1");
    let relief = pair.clone().public_param("DecalAlphaMult", "1");
    let library = TestMtl::multi(&[
        relief.clone(),
        plain
            .clone()
            .texture("TexSlot1", "atlas/pom_panel_diff.tif")
            .texture("TexSlot2", "atlas/pom_panel_ddna.tif"),
        pair.public_param("DecalAlphaMult", "10"),
        relief.clone().diffuse([0.3, 0.1, 0.9]),
        relief.clone().public_param("ETintModeType", "2"),
        relief.texture("TexSlot3", "panel_spec.tif"),
        plain
            .clone()
            .texture("TexSlot1", "atlas/label_diff.tif")
            .texture("TexSlot2", "atlas/label_ddna.tif"),
        plain
            .clone()
            .texture("TexSlot1", "atlas/panel_pom_diff.tif")
            .texture("TexSlot2", "other/panel_pom_ddna.tif"),
        plain
            .texture("TexSlot1", "atlas/panel_pom_diff.tif")
            .texture("TexSlot3", "atlas/panel_pom_ddna.tif"),
    ]);
    for grey in [None, Some(false), Some(true)] {
        let mut resolver = Resolver {
            library: library.cryxml(),
            grey,
            asked: Vec::new(),
        };
        let status = MaterialStatus::load(Some("objects/test/hull"), &mut resolver);
        let materials = &status.library().ok_or("missing library")?.materials;
        assert_eq!(
            resolver.asked,
            ["atlas/panel_pom_diff.tif", "atlas/pom_panel_diff.tif"]
        );
        for (index, material) in materials.iter().enumerate() {
            assert_eq!(
                material.is_static_overlay("hull"),
                index < 2 && grey == Some(true),
                "slot {index}, {grey:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn parallax_decals_without_displacement_require_a_neutral_atlas_and_depth() -> TestResult {
    const FLAGS: &str =
        "%DECAL%DECAL_OPACITY_MAP%NORMAL_MAP%SPECULAR_MAP%PARALLAX_OCCLUSION_MAPPING";
    let layer = |flags: &str, depth: &str, specular: &str| {
        TestMtlMaterial::new("relief")
            .shader("Illum")
            .string_gen_mask(flags)
            .diffuse([1.0; 3])
            .alpha_test(0.04)
            .public_param("DecalDiffuseOpacity", "1")
            .public_param("DecalAlphaMult", "1")
            .public_param("PomDisplacement", depth)
            .texture("TexSlot4", specular)
            .texture("TexSlot2", "atlas/panel_pom_ddna.tif")
    };
    let panel = |flags: &str, depth: &str, specular: &str| {
        layer(flags, depth, specular).texture("TexSlot1", "atlas/panel_pom_diff.tif")
    };
    let specular = "atlas/panel_pom_spec.tif";
    let file = TestMtl::multi(&[
        panel(FLAGS, "0.005", specular),
        layer(FLAGS, "0.005", "metal/base_spec.tif").texture("TexSlot1", "atlas/panel_pom.tif"),
        layer(FLAGS, "0.005", "metal/base_spec.tif").texture("TexSlot1", "other/panel_pom.tif"),
        layer(FLAGS, "0.005", "metal/plain.tif").texture("TexSlot1", "atlas/panel_pom.tif"),
        panel(FLAGS, "0.005", "other/panel_pom_spec.tif"),
        panel(FLAGS, "0", specular),
        panel(FLAGS, "0.005", specular).diffuse([0.3, 0.1, 0.7]),
        panel(
            "%DECAL%DECAL_OPACITY_MAP%NORMAL_MAP%SPECULAR_MAP",
            "0.005",
            specular,
        ),
        panel(
            "%DECAL%DECAL_OPACITY_MAP%NORMAL_MAP%PARALLAX_OCCLUSION_MAPPING",
            "0.005",
            specular,
        ),
    ]);
    for grey in [None, Some(false), Some(true)] {
        let mut resolver = Resolver {
            library: file.cryxml(),
            grey,
            asked: Vec::new(),
        };
        let status = MaterialStatus::load(Some("objects/test/hull"), &mut resolver);
        let materials = &status.library().ok_or("missing library")?.materials;
        assert_eq!(
            resolver.asked,
            ["atlas/panel_pom_diff.tif", "atlas/panel_pom.tif"]
        );
        for (index, material) in materials.iter().enumerate() {
            assert_eq!(
                material.is_static_overlay("hull"),
                index < 2 && grey == Some(true)
            );
        }
    }
    Ok(())
}

#[test]
fn the_resolver_judges_the_diffuse_map_of_a_candidate_only() -> TestResult {
    let (materials, asked) = load_with(Some(true))?;
    assert_eq!(
        asked,
        ["atlas/pom_decal_diff.tif"],
        "once, for the candidate"
    );
    assert_eq!(materials[0].diffuse_map_is_grey, Some(true));
    assert_eq!(materials[1].diffuse_map_is_grey, None);
    Ok(())
}

#[test]
fn a_candidate_without_a_diffuse_map_is_not_asked_and_stays_hidden() -> TestResult {
    let file = TestMtl::multi(&[TestMtlMaterial::new("no_diffuse")
        .shader("MeshDecal")
        .string_gen_mask(POM_MASK)
        .diffuse([1.0; 3])
        .public_param("ETintModeType", "0")
        .texture("TexSlot4", DISPLACEMENT)]);
    let mut resolver = Resolver {
        library: file.cryxml(),
        grey: Some(false),
        asked: Vec::new(),
    };
    let status = MaterialStatus::load(Some("objects/test/hull"), &mut resolver);
    let material = status
        .library()
        .and_then(|library| library.material(0))
        .ok_or("the material did not load")?;
    assert_eq!(resolver.asked.len(), 0, "{:?}", resolver.asked);
    assert_eq!(material.diffuse_map_is_grey, None);
    assert!(material.is_relief_decal());
    assert!(material.hidden());
    Ok(())
}

#[test]
fn a_coloured_diffuse_map_keeps_the_decal_drawn() -> TestResult {
    let (materials, _) = load_with(Some(false))?;
    assert!(!materials[0].is_relief_decal());
    assert!(!materials[0].hidden());
    Ok(())
}

#[test]
fn a_grey_or_unchecked_diffuse_map_hides_the_decal() -> TestResult {
    for grey in [Some(true), None] {
        let (materials, _) = load_with(grey)?;
        assert!(materials[0].is_relief_decal(), "{grey:?}");
        assert!(materials[0].hidden(), "{grey:?}");
    }
    Ok(())
}
