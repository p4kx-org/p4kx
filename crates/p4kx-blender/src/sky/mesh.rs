// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{ArchiveModels, ModelProvider};
use p4kx_extraction::Archive;
use p4kx_model::{IncludedObjects, MaterialLibrary, Model, Transform};
use sky_sampling::{DVec2, DVec3, MeshSampler, Triangle};

use super::texture::Faces;

const MAX_BRUSHES: usize = 1024;
const MAX_TRIANGLES: usize = 1 << 20;

fn position(transform: Transform, p: [f32; 3]) -> DVec3 {
    let p = DVec3::from(p.map(f64::from));
    DVec3::from_array(
        transform
            .rows
            .map(|[x, y, z, t]| DVec3::from([x, y, z].map(f64::from)).dot(p) + f64::from(t)),
    )
}

fn mesh_transform(model: &Model, mut node: usize) -> Result<Transform, String> {
    let mut result = Transform::IDENTITY;
    for _ in 0..=model.nodes.len() {
        let Some(part) = model.nodes.get(node) else {
            return Ok(result);
        };
        result = part.transform.then(&result);
        let Some(parent) = part.parent else {
            return Ok(result);
        };
        node = parent;
    }
    Err("cyclic sky mesh hierarchy".into())
}

fn append(
    triangles: &mut Vec<Triangle>,
    model: &Model,
    placement: Transform,
    layer: usize,
) -> Result<f64, String> {
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    for mesh in &model.nearest_lod(0).ok_or("missing sky geometry")?.meshes {
        let frame = placement.then(&mesh_transform(model, mesh.node)?);
        for sub in &mesh.submeshes {
            let indices = mesh
                .submesh_indices(sub)
                .ok_or("invalid sky triangle span")?;
            let (faces, tail) = indices.as_chunks::<3>();
            if !tail.is_empty() {
                return Err("incomplete sky triangle".into());
            }
            for face in faces {
                if triangles.len() >= MAX_TRIANGLES {
                    return Err("sky triangle limit exceeded".into());
                }
                let mut positions = [DVec3::ZERO; 3];
                let mut uv = [DVec2::ZERO; 3];
                for ((point, tex), &index) in positions.iter_mut().zip(&mut uv).zip(face) {
                    let i = index as usize;
                    *point = position(frame, *mesh.positions.get(i).ok_or("invalid sky vertex")?);
                    *tex = DVec2::from(mesh.uvs.get(i).ok_or("invalid sky UV")?.map(f64::from));
                    if !point.is_finite() || !tex.is_finite() {
                        return Err("non-finite sky geometry".into());
                    }
                    min = min.min(*point);
                    max = max.max(*point);
                }
                triangles.push(Triangle {
                    positions,
                    uv,
                    material: usize::from(sub.material_id),
                    layer,
                });
            }
        }
    }
    Ok(min.max(-max).max(DVec3::ZERO).length_squared())
}

fn library<'a>(
    library: &'a p4kx_model::MaterialStatus,
    path: &str,
) -> Result<&'a MaterialLibrary, String> {
    library
        .library()
        .ok_or_else(|| format!("unavailable sky material {path}"))
}

pub(super) fn load(archive: &Archive, system: &str) -> Result<(MeshSampler, Faces), String> {
    let (ale, frame) = super::system::brushes(archive, system)?;
    let objects = IncludedObjects::read_sky_brushes(&ale)
        .map_err(|e| e.to_string())?
        .ok_or("missing sky brushes")?;
    if objects.objects.is_empty() || objects.objects.len() > MAX_BRUSHES || objects.invalid != 0 {
        return Err(format!(
            "invalid sky brush count {} ({} invalid)",
            objects.objects.len(),
            objects.invalid
        ));
    }
    let [path] = objects.materials.as_slice() else {
        return Err(format!(
            "expected one sky library, found {}",
            objects.materials.len()
        ));
    };
    let models = ArchiveModels::new(archive);
    let status = models.layer_library(path, &mut models.layer_budget());
    let library = library(&status, path)?;
    let mut triangles = Vec::new();
    let mut order = Vec::new();
    for (layer, object) in objects.objects.iter().enumerate() {
        let geometry = objects
            .models
            .get(object.model)
            .ok_or("sky geometry index out of bounds")?;
        let model = models
            .model(geometry, 0)
            .map_err(|e| format!("sky mesh {geometry}: {e:?}"))?;
        let distance = append(
            &mut triangles,
            &model.model,
            frame.then(&object.transform),
            layer,
        )?;
        order.push((layer, distance));
    }
    if triangles.is_empty() {
        return Err("empty sky".into());
    }
    order.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut faces = Faces::default();
    for triangle in &mut triangles {
        triangle.layer = order
            .iter()
            .position(|(id, _)| *id == triangle.layer)
            .ok_or("missing sky placement")?;
        faces.add(triangle.material, library, archive)?;
    }
    Ok((MeshSampler::new(triangles), faces))
}
