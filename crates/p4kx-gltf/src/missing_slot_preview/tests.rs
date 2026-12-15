// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_model::MaterialLibrary;

use super::{GEAR_LIBRARY, PANEL_FINISHES, shared_colour};
use crate::materials;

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
