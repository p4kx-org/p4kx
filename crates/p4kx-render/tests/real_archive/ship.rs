// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Ship scenes and camera selection for Archive tests.

use std::collections::HashSet;
use std::error::Error;

use p4kx_assembly::{
    ArchiveFiles, ArchiveModels, Assembly, AssemblyOptions, EntityInterior, EntityNode,
    ForgePalettes, InteriorForge, InteriorOptions, InteriorWatch, LoadoutResolver,
};
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_render::{AssemblyScene, Bounds, BuildOptions, Camera, DrawList, HologramView, Hooks};
use p4kx_settings::ModelMaterials;

const VIEW_HEIGHT_PIXELS: f32 = 720.0;

const HOOKS: Hooks<'static> = Hooks {
    cancelled: &|| false,
    progress: &|_| {},
};

#[derive(Clone, Copy)]
enum View {
    Interior,
    Exterior(ModelMaterials),
}

pub(super) struct Ship {
    pub(super) tree: EntityNode,
    pub(super) assembly: Assembly,
    pub(super) scene: AssemblyScene,
}

impl Ship {
    pub(super) fn with_interior(name: &str, lod: u32) -> Result<Self, Box<dyn Error>> {
        Self::load(name, lod, View::Interior)
    }

    pub(super) fn exterior(
        name: &str,
        lod: u32,
        mode: ModelMaterials,
    ) -> Result<Self, Box<dyn Error>> {
        Self::load(name, lod, View::Exterior(mode))
    }

    fn load(name: &str, lod: u32, view: View) -> Result<Self, Box<dyn Error>> {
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
            .with_vehicle_appearance()
            .stopping_at_docked_vehicles();
        let record = resolver.entities().find(name)?;
        let tree = resolver.resolve(&record)?;
        let models = ArchiveModels::new(&archive);
        let hull = Assembly::build_with_palettes(
            &tree,
            &models,
            &ForgePalettes::new(&forge),
            &AssemblyOptions::default().with_lod(lod),
        )?;
        if let View::Exterior(materials) = view {
            let scene = AssemblyScene::build_observed(
                &hull,
                &BuildOptions {
                    materials,
                    textures: Some(&models.textures()),
                },
                &HOOKS,
            )?;
            return Ok(Self {
                tree,
                assembly: hull,
                scene,
            });
        }
        let interior = EntityInterior::build_with_models(
            &archive,
            &hull,
            &tree,
            &InteriorOptions::default().with_lod(lod),
            &InteriorWatch::none(),
            (Some(&InteriorForge::new(&forge)), Some(&models)),
        )?;
        let assembly = hull.with_interior(interior);
        let scene = AssemblyScene::build(
            &assembly,
            &BuildOptions {
                materials: ModelMaterials::Colours,
                textures: None,
            },
            &HOOKS,
        )?;
        Ok(Self {
            tree,
            assembly,
            scene,
        })
    }

    pub(super) fn draws(&self, part: usize, camera: &Camera, interior: bool) -> bool {
        let mask = p4kx_render::hidden_mask(self.scene.parts(), &HashSet::new(), interior);
        let view = camera.uniforms(1.0).view_proj;
        let list = DrawList::of_observed(&self.scene, &mask, &view, VIEW_HEIGHT_PIXELS);
        list.parts().contains(&part)
    }
}

pub(super) fn close_up(
    centre: [f32; 3],
    half_width_metres: f32,
    azimuth: f32,
    elevation: f32,
) -> Camera {
    Camera::holographic(
        &Bounds {
            min: centre.map(|v| v - half_width_metres),
            max: centre.map(|v| v + half_width_metres),
        },
        &HologramView {
            fov_degrees: 45.0,
            view_angle_degrees: azimuth,
            elevation_degrees: elevation,
            distance_scaler: 1.0,
        },
    )
}
