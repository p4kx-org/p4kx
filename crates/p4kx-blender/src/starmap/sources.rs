// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{DataForge, Guid, PathIndex, TreeBuilder, Value};
use p4kx_model::SocContainerDescriptor;
use serde::Serialize;
use sky_sampling::DVec3;

use super::export::SurfaceError;
use crate::sky::system;

#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(super) enum Kind {
    Planet,
    Moon,
    Star,
}

#[derive(Serialize)]
pub(super) struct Binding {
    pub kind: Kind,
    #[serde(skip)]
    pub material: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Body {
    pub guid: String,
    pub system: String,
    #[serde(flatten)]
    pub binding: Binding,
    pub container: String,
    pub rotation_wxyz: [f64; 4],
}

fn kind(forge: &DataForge<'_>, guid: Guid) -> Result<Option<Binding>, SurfaceError> {
    let record = forge
        .record_by_guid(guid)
        .ok_or(SurfaceError::Invalid("unresolved Starmap Record"))?;
    let mut trees = TreeBuilder::new();
    let tree = trees.build(&record).map_err(SurfaceError::source)?;
    let Some(Value::Reference(link)) = tree.field("type") else {
        return Ok(None);
    };
    let Some(target) = forge.record_by_guid(link.guid()) else {
        return Ok(None);
    };
    let target = trees.build(&target).map_err(SurfaceError::source)?;
    let Some(Value::Locale(class) | Value::String(class)) = target.field("classification") else {
        return Ok(None);
    };
    let kind = match *class {
        "@Markers_Subtext_Planet" => Kind::Planet,
        "@Markers_Subtext_Moon" => Kind::Moon,
        "@Markers_Subtext_Star" => Kind::Star,
        _ => return Ok(None),
    };
    let material = match tree.field("starMapMaterialPath") {
        Some(Value::String(path)) => path.replace('\\', "/"),
        _ if kind == Kind::Star => String::new(),
        _ => return Err(SurfaceError::Invalid("missing Starmap material path")),
    };
    Ok(Some(Binding { kind, material }))
}

fn compose([w, x, y, z]: [f64; 4], local: &str) -> Result<[f64; 4], SurfaceError> {
    let [local_w, local_x, local_y, local_z] =
        system::tuple::<4>(local).map_err(SurfaceError::Detail)?;
    let parent = DVec3::new(x, y, z);
    let child = DVec3::new(local_x, local_y, local_z);
    let scalar = w.mul_add(local_w, -parent.dot(child));
    let vector = w * child + local_w * parent + parent.cross(child);
    let norm = scalar.mul_add(scalar, vector.length_squared()).sqrt();
    if !norm.is_finite() || norm == 0.0 {
        return Err(SurfaceError::Invalid("invalid rotation"));
    }
    Ok([scalar, vector.x, vector.y, vector.z].map(|v| v / norm))
}

pub(super) fn bodies(
    index: &PathIndex<'_>,
    forge: &DataForge<'_>,
    system: &str,
) -> Result<Vec<Body>, SurfaceError> {
    let root = format!("Data/ObjectContainers/PU/system/{system}/");
    let path = format!("{root}{system}system.socpak");
    let entry = index
        .find(&path)
        .ok_or_else(|| SurfaceError::Missing(path.clone()))?;
    let container = index
        .archive()
        .open_container(entry)
        .map_err(SurfaceError::source)?;
    let xml = read(&PathIndex::new(&container), &format!("{system}system.xml"))?;
    placements(&xml, system, |guid| kind(forge, guid))
}

pub(super) fn placements(
    xml: &[u8],
    system: &str,
    classify: impl Fn(Guid) -> Result<Option<Binding>, SurfaceError>,
) -> Result<Vec<Body>, SurfaceError> {
    let descriptor = SocContainerDescriptor::parse(xml).map_err(SurfaceError::source)?;
    let mut bodies = Vec::new();
    let mut pending: Vec<_> = descriptor
        .children()
        .map(|child| (child.element(), [1.0, 0.0, 0.0, 0.0]))
        .collect();
    while let Some((node, parent)) = pending.pop() {
        let rotation = compose(parent, node.attribute("rot").unwrap_or("1,0,0,0"))?;
        for section in node
            .elements()
            .filter(|e| e.name() == "ChildObjectContainers")
        {
            pending.extend(
                section
                    .elements()
                    .filter(|e| e.name() == "Child")
                    .map(|child| (child, rotation)),
            );
        }
        let Some(record) = node.attribute("starMapRecord").filter(|s| !s.is_empty()) else {
            continue;
        };
        let guid = record.parse::<Guid>().map_err(SurfaceError::source)?;
        if guid == Guid::default() {
            continue;
        }
        let Some(binding) = classify(guid)? else {
            continue;
        };
        let path = node
            .attribute("name")
            .ok_or(SurfaceError::Invalid("missing body container"))?;
        bodies.push(Body {
            guid: guid.to_string(),
            system: system.to_owned(),
            binding,
            container: path.replace('\\', "/"),
            rotation_wxyz: rotation,
        });
    }
    if bodies.is_empty() {
        return Err(SurfaceError::Invalid("system contains no placed bodies"));
    }
    Ok(bodies)
}

pub(super) fn read(index: &PathIndex<'_>, path: &str) -> Result<Vec<u8>, SurfaceError> {
    const LIMIT: usize = 16 << 20;
    let entry = index
        .find(path)
        .ok_or_else(|| SurfaceError::Missing(path.to_owned()))?;
    if entry.uncompressed_size() > LIMIT as u64 {
        return Err(SurfaceError::Invalid("oversized descriptor"));
    }
    Ok(
        p4kx_extraction::read_bytes(index.archive(), entry, 0, LIMIT)
            .map_err(SurfaceError::source)?
            .bytes,
    )
}
