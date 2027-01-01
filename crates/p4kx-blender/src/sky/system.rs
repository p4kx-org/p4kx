// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Resolve the sky frame and the star's authored light overrides.

use p4kx_extraction::{
    Archive, DataForge, DataForgeEntry, Guid, TreeBuilder, Value, find_entry, read_bytes,
};
use p4kx_model::{SocContainerDescriptor, SocEntityFile, Transform};

use crate::PackageWriteContext;

const MAX_MEMBER: usize = 16 << 20;
const STAR: &str = "SunLightComponentParams";
const RGB: [&str; 3] = ["r", "g", "b"];

fn member(archive: &Archive, path: &str, name: &str) -> Result<Vec<u8>, String> {
    let entry = find_entry(archive, path).ok_or_else(|| format!("missing {path}"))?;
    let child = archive.open_container(entry).map_err(|e| e.to_string())?;
    let file = find_entry(&child, name).ok_or_else(|| format!("missing {name} in {path}"))?;
    if file.uncompressed_size() > MAX_MEMBER as u64 {
        return Err(format!("oversized system member {name}"));
    }
    let data = read_bytes(&child, file, 0, MAX_MEMBER).map_err(|e| e.to_string())?;
    Ok(data.bytes)
}

pub(crate) fn tuple<const N: usize>(text: &str) -> Result<[f64; N], String> {
    let mut fields = text.split(',');
    let mut out = [0.0; N];
    for item in &mut out {
        *item = fields
            .next()
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|value| value.is_finite())
            .ok_or("invalid sky transform")?;
    }
    if fields.next().is_some() {
        return Err("extra sky transform component".into());
    }
    Ok(out)
}

fn frame(bytes: &[u8], path: &str) -> Result<Transform, String> {
    let descriptor = SocContainerDescriptor::parse(bytes).map_err(|e| e.to_string())?;
    let mut children = descriptor
        .children()
        .map(p4kx_model::SocContainerDeclaration::element)
        .filter(|element| {
            element
                .attribute("name")
                .is_some_and(|s| s.replace('\\', "/").eq_ignore_ascii_case(path))
        });
    let child = children.next().ok_or("sky not placed in system")?;
    if children.next().is_some() {
        return Err("multiple sky placements".into());
    }
    let pos = tuple(child.attribute("pos").unwrap_or("0,0,0"))?;
    let rot = tuple(child.attribute("rot").unwrap_or("1,0,0,0"))?;
    Transform::from_quaternion(rot, pos).ok_or_else(|| "invalid sky transform".into())
}

pub(super) fn brushes(archive: &Archive, system: &str) -> Result<(Vec<u8>, Transform), String> {
    if system.is_empty()
        || !system
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err("invalid system name".into());
    }
    let root = format!("Data/ObjectContainers/PU/system/{system}/");
    let parent = member(
        archive,
        &format!("{root}{system}system.socpak"),
        &format!("{system}system.xml"),
    )?;
    for suffix in ["_skybox", "skybox"] {
        let stem = format!("{system}{suffix}");
        let path = format!("{root}{stem}.socpak");
        if find_entry(archive, &path).is_some() {
            return Ok((
                member(archive, &path, &format!("{stem}.ale"))?,
                frame(&parent, &path)?,
            ));
        }
    }
    Err(format!("system sky {system} not found"))
}

fn colour(forge: &DataForge<'_>, guid: Guid) -> Result<[u8; 3], String> {
    let record = forge.record_by_guid(guid).ok_or("missing star class")?;
    let tree = TreeBuilder::new()
        .build(&record)
        .map_err(|e| e.to_string())?;
    let Some(Value::Array(components)) = tree.field("Components") else {
        return Err("missing star components".into());
    };
    for value in components {
        if let Value::Struct(component) = value
            && component.type_name() == STAR
            && let Some(Value::Struct(rgb)) = component.field("lightColor")
        {
            let mut result = [0; 3];
            for (name, channel) in RGB.into_iter().zip(&mut result) {
                let Some(Value::UInt8(value)) = rgb.field(name) else {
                    return Err(format!("missing star lightColor.{name}"));
                };
                *channel = *value;
            }
            return Ok(result);
        }
    }
    Err("missing star light defaults".into())
}

fn defaults(
    archive: &Archive,
    guid: Guid,
    context: &PackageWriteContext<'_>,
) -> Result<[u8; 3], String> {
    if let Some(source) = context.glow_source {
        return colour(source.forge, guid);
    }
    let entry = DataForgeEntry::read_until(archive, &|| context.check().is_err())
        .map_err(|e| e.to_string())?;
    colour(&entry.open().map_err(|e| e.to_string())?, guid)
}

pub(crate) fn star(
    archive: &Archive,
    system: &str,
    context: &PackageWriteContext<'_>,
) -> Result<[u8; 3], String> {
    let path = format!("Data/ObjectContainers/PU/system/{system}/{system}star.socpak");
    let bytes = member(archive, &path, &format!("{system}star.ale"))?;
    let file = SocEntityFile::parse(&bytes).map_err(|e| e.to_string())?;
    for chunk in file.entity_chunks() {
        let chunk = chunk.map_err(|e| e.to_string())?;
        for entity in chunk.entities() {
            for properties in entity
                .element()
                .elements()
                .filter(|e| e.name() == "PropertiesDataCore")
            {
                if let Some(light) = properties
                    .elements()
                    .find(|e| e.attribute("__type") == Some(STAR))
                {
                    let guid = entity
                        .element()
                        .attribute("EntityClassGUID")
                        .and_then(|s| s.parse().ok())
                        .ok_or("missing star class GUID")?;
                    let mut rgb = defaults(archive, guid, context)?;
                    if let Some(delta) = light.elements().find(|e| e.name() == "lightColor") {
                        for (name, channel) in RGB.into_iter().zip(&mut rgb) {
                            if let Some(value) = delta.attribute(name) {
                                *channel = value
                                    .parse()
                                    .map_err(|_| format!("invalid star lightColor.{name}"))?;
                            }
                        }
                    }
                    return Ok(rgb);
                }
            }
        }
    }
    Err("missing system star".into())
}

#[cfg(test)]
mod tests {
    use super::{frame, tuple};

    #[test]
    fn child_rotation_applies_in_system_space() -> Result<(), String> {
        let xml = br#"<ObjectContainer><ChildObjectContainers><Child name="Data/test.socpak" pos="1,2,3" rot="0,0,0,1"/></ChildObjectContainers></ObjectContainer>"#;
        let placement = frame(xml, "data/test.socpak")?;
        assert_eq!(
            placement,
            p4kx_model::Transform::from_quaternion([0., 0., 0., 1.], [1., 2., 3.])
                .ok_or("bad frame")?
        );
        Ok(())
    }

    #[test]
    fn malformed_coordinates_are_rejected() {
        for input in ["1,2", "NaN,0,0", "1,2,3,4"] {
            assert!(tuple::<3>(input).is_err());
        }
    }
}
