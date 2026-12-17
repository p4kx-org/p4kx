// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::MissingSlotPreview;

use super::ship::Ship;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn all_landing_rings_use_the_shared_panel_colour() -> Result<(), Box<dyn Error>> {
    const RING: u16 = 96;
    let ship = Ship::with_interior("XNAA_SanTokYai", 0)?;
    let mut count = 0;
    for part in ship.assembly.parts() {
        let Some(model) = part.model() else { continue };
        let Some(lod) = model.nearest_lod(0) else {
            continue;
        };
        if !lod.drawable_material_ids().any(|id| id == RING) {
            continue;
        }
        let library = part.materials().library().ok_or("gear library")?;
        if library.material(RING).is_some() {
            continue;
        }
        let preview = MissingSlotPreview::for_lod(library, lod, None);
        let adjacent = library.material(80).ok_or("adjoining ring")?;
        let base = p4kx_extraction::base_colour_factor(adjacent);
        assert_eq!(
            preview,
            Some(MissingSlotPreview::Colour(base)),
            "{}",
            part.path()
        );
        count += 1;
    }
    assert_eq!(count, 4, "all four gear assemblies");
    Ok(())
}
