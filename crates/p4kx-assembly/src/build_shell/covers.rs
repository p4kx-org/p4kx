// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Keeps both Prowler landing covers and their inner grilles at one detail level.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::pair::{self, Pair};

const EXTERIOR: &str = "Objects/Spaceships/Ships/ESPR/Prowler/espr_prowler.mtl";

pub(super) struct Covers([Pair; 2]);

impl Covers {
    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if !model.name.eq_ignore_ascii_case("ESPR_Prowler.cga")
            || !library.path.eq_ignore_ascii_case(EXTERIOR)
        {
            return None;
        }
        let cover = |name| {
            let pair = Pair::named(model, name, &format!("{name}_damage"))?;
            let [outer, inner] = pair.nodes();
            let shell = pair::mesh(coarse, outer)?;
            let lining = pair::mesh(coarse, inner)?;
            (shell.origin()?.lod == coarse.level
                && lining.origin()?.lod == coarse.level
                && shell
                    .submeshes
                    .iter()
                    .any(|range| paint(library, range.material_id))
                && lining
                    .submeshes
                    .iter()
                    .any(|range| grate(library, range.material_id)))
            .then_some(pair)
        };
        Some(Self([
            cover("lg_front_cover_left")?,
            cover("lg_front_cover_right")?,
        ]))
    }

    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        mut spare: usize,
    ) -> Option<BTreeSet<usize>> {
        if fine.level != 1 {
            return None;
        }
        let mut nodes = BTreeSet::new();
        for pair in self.0 {
            let cost = pair.covered_cost(model, coarse, fine, library, paint, grate)?;
            spare = spare.checked_sub(cost)?;
            nodes.extend(pair.nodes());
        }
        Some(nodes)
    }
}

fn paint(library: &MaterialLibrary, id: u16) -> bool {
    pair::opaque(library, id).is_some_and(|name| {
        [
            "painted_metal_02",
            "painted_metal_03",
            "painted_metal_pattern",
        ]
        .iter()
        .any(|paint| name.eq_ignore_ascii_case(paint))
    })
}

fn grate(library: &MaterialLibrary, id: u16) -> bool {
    library.material(id).is_some_and(|material| {
        material.name.eq_ignore_ascii_case("damage_grate") && pair::masked(material)
    })
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use p4kx_model::MaterialLibrary;

    #[test]
    fn only_a_masked_grille_behind_opaque_paint_counts() -> Result<(), Box<dyn Error>> {
        let mut library = MaterialLibrary::parse(
            "covers.mtl",
            br#"<Material><SubMaterials>
            <Material Name="painted_metal_02" Shader="HardSurface"/>
            <Material Name="damage_grate" Shader="Illum" AlphaTest="0.5"/>
            <Material Name="internal_structure" Shader="Illum" AlphaTest="0.5"/>
            </SubMaterials></Material>"#,
        )?;
        assert!(super::paint(&library, 0));
        assert!(super::grate(&library, 1));
        assert!(!super::grate(&library, 2));
        library.materials.get_mut(1).ok_or("grille")?.alpha_test = 0.0;
        assert!(!super::grate(&library, 1));
        library.materials.first_mut().ok_or("paint")?.opacity = 0.0;
        assert!(!super::paint(&library, 0));
        Ok(())
    }
}
