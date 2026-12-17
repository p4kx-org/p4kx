// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_model::MaterialLibrary;

use super::{GEAR_LIBRARY, PANEL_FINISHES, shared_colour, shared_maps};
use crate::materials;
use crate::texture_plan::{BaseColour, BaseImage, SlotImages};

#[test]
fn the_ring_requires_agreement_from_all_opaque_finishes() -> Result<(), Box<dyn Error>> {
    let finish = r#"<Material Name="metal" Shader="HardSurface" Diffuse="0.08,0.07,0.06">
<MatLayers><Layer Name="Primary"/></MatLayers></Material>"#;
    let count = usize::from(PANEL_FINISHES[3]) + 1;
    let xml = format!(
        "<Material><SubMaterials>{}</SubMaterials></Material>",
        finish.repeat(count)
    );
    let mut library = MaterialLibrary::parse(GEAR_LIBRARY, xml.as_bytes())?;
    let panel = &library.materials[usize::from(PANEL_FINISHES[0])];
    let expected = materials::base_colour_factor(panel);
    assert_eq!(shared_colour(&library), Some(expected));

    for &id in &PANEL_FINISHES {
        let i = usize::from(id);
        let original = library.materials[i].clone();
        library.materials[i].opacity = 0.9;
        assert_eq!(shared_colour(&library), None);
        library.materials[i].opacity = original.opacity;
        library.materials[i].diffuse = [1.0; 3];
        assert_eq!(shared_colour(&library), None);
        library.materials[i] = original;
    }
    library.materials.pop();
    assert_eq!(shared_colour(&library), None);
    Ok(())
}

fn maps(base: usize, normal: usize) -> SlotImages {
    SlotImages {
        base: Some(BaseImage {
            image: base,
            colour: BaseColour::Layered,
            minimum_alpha: None,
        }),
        normal: Some(normal),
        emissive: Some(31),
        ..SlotImages::default()
    }
}

#[test]
fn shared_maps_require_a_complete_opaque_layered_base() -> Result<(), Box<dyn Error>> {
    let source = maps(2, 4);
    let common = shared_maps(&[source; 4]).ok_or("shared maps")?;
    assert_eq!(common.base.map(|image| image.image), Some(2));
    assert_eq!(common.normal, Some(4));
    assert!(common.emissive.is_none());

    for i in 0..4 {
        let mut group = [source; 4];
        group[i] = maps(2, 6);
        let base_only = shared_maps(&group).ok_or("same paint")?;
        assert!(base_only.normal.is_none());
        group[i] = maps(3, 4);
        assert!(shared_maps(&group).is_none());
        group[i] = SlotImages::default();
        assert!(shared_maps(&group).is_none());
    }
    let mut unbaked = source;
    unbaked.base.as_mut().ok_or("base")?.colour = BaseColour::Material;
    assert!(shared_maps(&[unbaked; 4]).is_none());
    let mut cutout = source;
    cutout.base.as_mut().ok_or("base")?.minimum_alpha = Some(0);
    assert!(shared_maps(&[cutout; 4]).is_none());
    Ok(())
}
