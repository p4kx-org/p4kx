// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_assembly::{
    ArchiveFiles, ArchiveModels, Assembly, AssemblyOptions, ForgePalettes, LoadoutResolver,
};
use p4kx_extraction::model::{Material, PaletteSlot, TintEntry, TintPalette};
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_settings::ModelMaterials;

use crate::assembly::{AssemblyScene, BuildOptions, Hooks, SurfacePass};

const TINT: [f32; 3] = [0.02, 0.086, 0.021];

fn wing() -> Material {
    let mut glass = Material::engine_default();
    glass.shader = "GlassPBR".to_owned();
    glass.string_gen_mask = "%THIN_FILM%PER_VERTEX_TINT%USE_TINT_PALETTE".to_owned();
    glass.palette = Some(PaletteSlot::Glass);
    glass.public_params = vec![
        ("ThinFilmStrength".to_owned(), "1".to_owned()),
        ("GlassTintStrength".to_owned(), "1".to_owned()),
    ];
    let palette = TintPalette::new("wing".to_owned(), [TintEntry::default(); 3], TINT);
    palette.apply(&glass).expect("glass palette")
}

#[test]
fn the_palette_film_blends_vertex_rgba_over_the_base_tint() {
    let [red, green, blue] = TINT;
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        let surface = super::surface_of(&wing(), mode).expect("visible film");
        assert_eq!(surface.colour, [red, green, blue, 0.3]);
        assert_eq!(surface.pass, SurfacePass::GlassFilm);
        assert!(surface.pass.uses_vertex_tints());
        assert!(surface.pass.is_translucent());
    }
}

#[test]
fn only_clear_one_sided_panes_reject_back_faces() {
    const TWO_SIDED: u32 = 0x0002;
    let mut glass = Material::engine_default();
    glass.shader = "GlassPBR".to_owned();
    glass.surface_type = "glass_thin".to_owned();
    glass.public_params = vec![("RefractionGloss".to_owned(), "1".to_owned())];
    for flags in [
        "%NORMAL_MAP%REFRACTION%THIN_FILM",
        "%SCREENSPACE_LIGHTING%REFRACTION%PER_VERTEX_CURVATURE%SECOND_UVS%SURFACE_WATER_RTT",
    ] {
        glass.string_gen_mask = flags.to_owned();
        for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
            let surface = super::surface_of(&glass, mode).expect("one-sided pane");
            assert_eq!(surface.pass, SurfacePass::RefractivePane);
            assert!(surface.pass.is_translucent());
        }
    }
    glass.flags.0 |= TWO_SIDED;
    let both = super::surface_of(&glass, ModelMaterials::Colours).expect("two-sided pane");
    assert_eq!(both.pass, SurfacePass::Translucent);
}

#[test]
fn palette_pane_uses_reflectance_only_at_full_coverage() {
    let mut glass = wing();
    glass.surface_type = "glass_thin".to_owned();
    glass.string_gen_mask = "%REFRACTION%THIN_FILM%USE_TINT_PALETTE".to_owned();
    glass
        .public_params
        .push(("RefractionGloss".to_owned(), "1".to_owned()));
    glass.specular = [0.07; 3];
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        let surface = super::surface_of(&glass, mode).expect("pane");
        assert_eq!(surface.colour, [TINT[0], TINT[1], TINT[2], 0.07]);
        assert!(surface.pass.is_translucent());
    }
    glass.opacity = 0.25;
    let faded = super::surface_of(&glass, ModelMaterials::Colours).expect("partial pane");
    assert_eq!(faded.pass, SurfacePass::RefractivePane);
    assert_eq!(faded.colour, [TINT[0], TINT[1], TINT[2], 0.25]);
}

#[test]
fn ordinary_glass_ignores_vertex_masks() {
    let mut glass = wing();
    let ordinary = |glass: &Material| {
        let surface = super::surface_of(glass, ModelMaterials::Colours).expect("glass");
        assert_eq!(surface.pass, SurfacePass::Translucent);
    };
    glass.string_gen_mask.push_str("%REFRACTION");
    ordinary(&glass);
    glass = wing();
    glass.string_gen_mask = "%THIN_FILM%USE_TINT_PALETTE".to_owned();
    ordinary(&glass);
    glass = wing();
    glass.tinted = false;
    ordinary(&glass);
    glass = wing();
    glass.diffuse = [1.0; 3];
    ordinary(&glass);
    glass = wing();
    glass.alpha_test = 0.5;
    ordinary(&glass);
    glass = wing();
    glass.public_params.clear();
    ordinary(&glass);
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn talon_wing_film_uses_the_bound_palette_and_vertex_coverage() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(
        p4kx_testkit::real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge)
        .with_forge_entry(&entry)
        .with_files(&files)
        .with_vehicle_appearance();
    let models = ArchiveModels::new(&archive);
    let palettes = ForgePalettes::new(&forge).with_entry(&entry);
    for ship in ["ESPR_Talon", "ESPR_Talon_Shrike"] {
        let entity = resolver.entities().find(ship)?;
        let tree = resolver.resolve(&entity)?;
        let assembly = Assembly::build_with_palettes(
            &tree,
            &models,
            &palettes,
            &AssemblyOptions::default().with_lod(1),
        )?;
        let hooks = Hooks {
            cancelled: &|| false,
            progress: &|_| {},
        };
        for materials in [ModelMaterials::Colours, ModelMaterials::Textures] {
            let options = BuildOptions {
                materials,
                textures: Some(&models.textures()),
            };
            let scene = AssemblyScene::build(&assembly, &options, &hooks)?;
            check_wing(&scene, &assembly)?;
        }
    }
    Ok(())
}

fn check_wing(scene: &AssemblyScene, assembly: &Assembly) -> Result<(), Box<dyn Error>> {
    let tints = scene.vertex_tints().ok_or("missing vertex tints")?;
    let mut count = 0;
    for draw in scene.draws() {
        let range = usize::try_from(draw.items.start)?..usize::try_from(draw.items.end)?;
        for item in scene.items().get(range).ok_or("items")? {
            let group = scene
                .groups()
                .get(usize::try_from(item.group)?)
                .ok_or("group")?;
            if group.pass != SurfacePass::GlassFilm {
                continue;
            }
            let part = assembly.parts().get(draw.part).ok_or("wing")?;
            let library = part.materials().library().ok_or("library")?;
            let slot = item.library_slot.ok_or("wing slot")?;
            assert_eq!(
                library.materials.get(slot).ok_or("slot")?.name,
                "glass_wings"
            );
            let [r, g, b] = part.palette().ok_or("wing palette")?.glass;
            assert_eq!(item.colour, [r, g, b, 0.3]);
            let first = usize::try_from(group.first_index)?;
            let end = first + usize::try_from(group.index_count)?;
            let indices = scene.indices().get(first..end).ok_or("wing indices")?;
            let (mut min, mut max) = (u8::MAX, 0);
            for &index in indices {
                let rgba = tints.get(usize::try_from(index)?).ok_or("wing vertex")?;
                min = min.min(rgba[3]);
                max = max.max(rgba[3]);
            }
            assert!(min < max && max < u8::MAX, "wing needs varying coverage");
            count += 1;
        }
    }
    assert!(count > 0, "glass film did not reach a visible wing");
    Ok(())
}
