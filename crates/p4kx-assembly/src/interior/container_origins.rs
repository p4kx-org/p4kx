// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;
use std::sync::Arc;

use p4kx_extraction::{
    EntryOrigin, FieldOrigin, FieldPath, GlbMeshOrigins, InputScope, SourceCoordinateOmission,
    SourceInput, SourceLocation, SourceScope, SourceUse, SourceUseRole, SourceUses,
};
use p4kx_gltf::EmittedSceneWrapper;
use p4kx_model::ChildContainerSource;

pub(super) struct ChildSources {
    descriptor: Arc<EntryOrigin>,
    children: Vec<ChildContainerSource>,
}

pub(super) struct ChildDeclaration<'a> {
    descriptor: &'a Arc<EntryOrigin>,
    child: &'a ChildContainerSource,
}

impl ChildSources {
    pub(super) fn new(descriptor: EntryOrigin, children: Vec<ChildContainerSource>) -> Self {
        Self {
            descriptor: Arc::new(descriptor),
            children,
        }
    }

    pub(super) fn child(&self, ordinal: usize) -> Option<ChildDeclaration<'_>> {
        Some(ChildDeclaration {
            descriptor: &self.descriptor,
            child: self.children.get(ordinal)?,
        })
    }
}

/// One accepted child instance with its original declaration and actual opened Entry.
#[derive(Debug, Clone)]
pub(crate) struct ContainerPlacementSource {
    part: usize,
    parent: usize,
    opened: Option<EntryOrigin>,
    declaration: Option<(Arc<EntryOrigin>, ChildContainerSource)>,
}

impl ContainerPlacementSource {
    pub(super) fn accepted(
        part: usize,
        parent: usize,
        opened: Option<EntryOrigin>,
        original: Option<ChildDeclaration<'_>>,
    ) -> Self {
        Self {
            part,
            parent,
            opened,
            declaration: original.map(|value| (Arc::clone(value.descriptor), value.child.clone())),
        }
    }

    fn evidence(&self, uses: &SourceUses, field: PlacementField) -> io::Result<FieldOrigin> {
        let mut actual = Vec::new();
        if let Some(target) = &self.opened {
            retain_opened_container(&mut actual, uses, target)?;
        }
        if let Some((descriptor, child)) = &self.declaration {
            let source = uses
                .observe(SourceInput::Archive(descriptor), InputScope::Payload)
                .map_err(io::Error::other)?;
            retain_declaration(&mut actual, &source, child, field)?;
        }
        Ok(uses.origin(&actual, false))
    }
}

#[derive(Clone, Copy)]
enum PlacementField {
    Membership,
    Name,
    Translation,
    Rotation,
}

fn retain_opened_container(
    actual: &mut Vec<SourceUse>,
    uses: &SourceUses,
    opened: &EntryOrigin,
) -> io::Result<()> {
    let source = uses
        .observe(SourceInput::Archive(opened), InputScope::Payload)
        .map_err(io::Error::other)?;
    actual.push(
        source
            .for_scope(InputScope::ArchiveDirectoryMetadata)
            .at(
                SourceLocation::Metadata {
                    field: "path".into(),
                },
                SourceUseRole::Selector,
            )
            .map_err(io::Error::other)?,
    );
    actual.push(
        source
            .at_opaque(
                SourceUseRole::Conversion,
                SourceCoordinateOmission::Unavailable,
            )
            .map_err(io::Error::other)?,
    );
    Ok(())
}

fn retain_declaration(
    actual: &mut Vec<SourceUse>,
    source: &SourceScope,
    child: &ChildContainerSource,
    field: PlacementField,
) -> io::Result<()> {
    for (name, site) in [("section", &child.section), ("child", &child.element)] {
        retain(
            actual,
            source,
            SourceLocation::xml_element(site, name),
            SourceUseRole::Selector,
        )?;
    }
    for (name, site) in [
        ("name", &child.name),
        ("pos", &child.position),
        ("rot", &child.rotation),
    ] {
        retain(
            actual,
            source,
            site.as_ref()
                .and_then(|position| SourceLocation::xml_attribute(position, name)),
            SourceUseRole::Selector,
        )?;
    }
    let (name, site) = match field {
        PlacementField::Membership => return Ok(()),
        PlacementField::Name => ("name", &child.name),
        PlacementField::Translation => ("pos", &child.position),
        PlacementField::Rotation => ("rot", &child.rotation),
    };
    let operand = site
        .as_ref()
        .and_then(|position| SourceLocation::xml_attribute(position, name));
    retain(actual, source, operand, SourceUseRole::Conversion)
}

fn retain(
    actual: &mut Vec<SourceUse>,
    source: &SourceScope,
    location: Option<SourceLocation>,
    role: SourceUseRole,
) -> io::Result<()> {
    if let Some(location) = location {
        actual.push(source.at(location, role).map_err(io::Error::other)?);
    }
    Ok(())
}

pub(super) fn write_wrapper(
    sources: &[ContainerPlacementSource],
    wrapper: EmittedSceneWrapper<'_>,
    origins: &mut GlbMeshOrigins,
) -> io::Result<()> {
    if let Some(source) = placement(sources, wrapper.node) {
        for (emitted, name, field) in [
            (wrapper.has_name, "name", PlacementField::Name),
            (
                wrapper.has_translation,
                "translation",
                PlacementField::Translation,
            ),
            (wrapper.has_rotation, "rotation", PlacementField::Rotation),
        ] {
            if emitted {
                let path = format!("/nodes/{}/{name}", wrapper.node);
                write(
                    origin_field(source, &path, field, origins.source_uses())?,
                    origins,
                );
            }
        }
    }
    for (slot, child) in wrapper.children().enumerate() {
        if let Some(source) = placement(sources, child)
            && source.parent == wrapper.node
        {
            let path = format!("/nodes/{}/children/{slot}", wrapper.node);
            write(
                origin_field(
                    source,
                    &path,
                    PlacementField::Membership,
                    origins.source_uses(),
                )?,
                origins,
            );
        }
    }
    Ok(())
}

fn placement(
    sources: &[ContainerPlacementSource],
    node: usize,
) -> Option<&ContainerPlacementSource> {
    let index = sources
        .binary_search_by_key(&node, |source| source.part)
        .ok()?;
    sources.get(index)
}

fn origin_field(
    source: &ContainerPlacementSource,
    path: &str,
    field: PlacementField,
    uses: &SourceUses,
) -> io::Result<(FieldPath, FieldOrigin)> {
    let path = FieldPath::parse(path).map_err(io::Error::other)?;
    Ok((path, source.evidence(uses, field)?))
}

fn write(field: (FieldPath, FieldOrigin), origins: &mut GlbMeshOrigins) {
    origins.include_json_fields([field]);
}
