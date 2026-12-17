// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the distinct surface roles behind the canopy.

use std::error::Error;

use p4kx_model::MaterialLibrary;

use super::super::{lining, windscreen};
use super::support_model;

#[test]
fn lining_requires_opaque_panels_and_visible_masked_trim() -> Result<(), Box<dyn Error>> {
    let mut model = support_model()?;
    let level = model.lods.first_mut().ok_or("level")?;
    let mesh = level.meshes.first_mut().ok_or("surface")?;
    let [panel, trim] = mesh.submeshes.as_mut_slice() else {
        return Err("two material ranges".into());
    };
    panel.material_id = 0;
    trim.material_id = 1;
    let mut library = MaterialLibrary::parse(
        "cockpit.mtl",
        br#"<Material><SubMaterials>
        <Material Name="internals_POM" Shader="Illum"/>
        <Material Name="interior_gubs" Shader="Illum" AlphaTest="0.5"/>
        </SubMaterials></Material>"#,
    )?;
    assert!(lining::complete(mesh, &library));
    assert!(!windscreen::has_pane(mesh, &library, "internals_POM"));
    library.materials.last_mut().ok_or("trim")?.alpha_test = 0.0;
    assert!(!lining::complete(mesh, &library));
    library.materials.last_mut().ok_or("trim")?.alpha_test = 0.5;
    library.materials.first_mut().ok_or("panel")?.opacity = 0.5;
    assert!(!lining::complete(mesh, &library));
    library.materials.first_mut().ok_or("panel")?.opacity = 1.0;
    mesh.submeshes.last_mut().ok_or("trim")?.index_count = 0;
    assert!(!lining::complete(mesh, &library));
    Ok(())
}
