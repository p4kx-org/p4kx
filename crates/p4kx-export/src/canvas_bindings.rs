// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use super::PhysicalComponents;
use super::canvas_styles::{SOURCE_TYPE, Slots, WIDGET_TYPE};
use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_table::CatalogTable;
use crate::catalog_v3::authored_fields::Observed;
use crate::catalog_v3::catalog_unit_source::UnitSource;
use crate::export_field_inspection::ConfigurationInspection;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;
use crate::source_value_catalog::SourceWeakReference;

const NODE_TYPE: &str = "BuildingBlocks_Node";
const PATH_TYPE: &str = "BuildingBlocks_BindingsPathBase";

/// The ordered widget and operation slots of a physical canvas Record.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct CanvasBindings<'source> {
    source: CanonicalRecordHeader<'source>,
    scene: Slots<CanvasWidget<'source>>,
    library: Slots<CanvasWidget<'source>>,
    operations: Slots<CanvasOperation<'source>>,
}

/// An authored scene or library widget that an operation can target by slot.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct CanvasWidget<'source> {
    source_type: SourcedValue<&'source str>,
    name: SourcedValue<&'source str>,
    export_node: SourcedValue<bool>,
}

impl<'source> CanvasWidget<'source> {
    /// Borrows the concrete widget type.
    #[must_use]
    pub const fn source_type(&self) -> &SourcedValue<&'source str> {
        &self.source_type
    }

    /// Borrows the original widget name.
    #[must_use]
    pub const fn name(&self) -> &SourcedValue<&'source str> {
        &self.name
    }

    /// Borrows the widget's export flag.
    #[must_use]
    pub const fn export_node(&self) -> &SourcedValue<bool> {
        &self.export_node
    }

    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            source_type: fields.source_type_value()?,
            name: fields.borrowed_string("name", notes)?,
            export_node: fields.boolean("exportNode", notes)?,
        })
    }
}

/// A binding node with its original links and operation-specific parameters.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct CanvasOperation<'source> {
    #[serde(flatten)]
    source: UnitSource<'source>,
    binding: SourcedValue<&'source str>,
    path: Slots<UnitSource<'source>>,
    inherits_namespace: SourcedValue<bool>,
    is_pulled: SourcedValue<bool>,
    is_watched: SourcedValue<bool>,
    field: SourcedValue<&'source str>,
    widget: SourcedValue<Box<SourceWeakReference<'source>>>,
    input: SourcedValue<Box<SourceWeakReference<'source>>>,
}

impl<'source> CanvasOperation<'source> {
    /// Borrows the concrete type and all members outside the typed binding fields.
    #[must_use]
    pub const fn source(&self) -> &UnitSource<'source> {
        &self.source
    }

    /// Borrows the authored variable binding.
    #[must_use]
    pub const fn binding(&self) -> &SourcedValue<&'source str> {
        &self.binding
    }

    /// Borrows the ordered path nodes, including empty slots.
    #[must_use]
    pub const fn path(&self) -> &Slots<UnitSource<'source>> {
        &self.path
    }

    /// Borrows the original namespace inheritance flag.
    #[must_use]
    pub const fn inherits_namespace(&self) -> &SourcedValue<bool> {
        &self.inherits_namespace
    }

    /// Borrows the original pull flag.
    #[must_use]
    pub const fn is_pulled(&self) -> &SourcedValue<bool> {
        &self.is_pulled
    }

    /// Borrows the original watch flag.
    #[must_use]
    pub const fn is_watched(&self) -> &SourcedValue<bool> {
        &self.is_watched
    }

    /// Borrows the destination field's declared enum label.
    #[must_use]
    pub const fn field(&self) -> &SourcedValue<&'source str> {
        &self.field
    }

    /// Borrows the weak reference to the destination widget.
    #[must_use]
    pub const fn widget(&self) -> &SourcedValue<Box<SourceWeakReference<'source>>> {
        &self.widget
    }

    /// Borrows the weak input link with its original instance location.
    #[must_use]
    pub const fn input(&self) -> &SourcedValue<Box<SourceWeakReference<'source>>> {
        &self.input
    }

    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let binding = fields.borrowed_string("binding", notes)?;
        let path = fields.strong_pointer_family_array_to("path", PATH_TYPE, notes, |node, _| {
            UnitSource::read(node, [])
        })?;
        let inherits_namespace = fields.boolean("inheritsNamespace", notes)?;
        let is_pulled = fields.boolean("isPulled", notes)?;
        let is_watched = fields.boolean("isWatched", notes)?;
        let field = fields.borrowed_declared_enum("field", notes)?;
        let widget = fields.weak_link_to("widget", WIDGET_TYPE, notes)?;
        let input = fields.weak_link("input", None, notes)?;
        let source = UnitSource::read(
            fields,
            [
                ("binding", binding.state()),
                ("path", path.state()),
                ("inheritsNamespace", inherits_namespace.state()),
                ("isPulled", is_pulled.state()),
                ("isWatched", is_watched.state()),
                ("field", field.state()),
                ("widget", widget.state()),
                ("input", input.state()),
            ],
        )?;
        Ok(Self {
            source,
            binding,
            path,
            inherits_namespace,
            is_pulled,
            is_watched,
            field,
            widget,
            input,
        })
    }
}

impl<'source> CanvasBindings<'source> {
    /// Borrows the physical canvas Record's identity.
    #[must_use]
    pub const fn source(&self) -> &CanonicalRecordHeader<'source> {
        &self.source
    }

    /// Borrows the ordered scene widgets, including empty slots.
    #[must_use]
    pub const fn scene(&self) -> &Slots<CanvasWidget<'source>> {
        &self.scene
    }

    /// Borrows the ordered library widgets, including empty slots.
    #[must_use]
    pub const fn library(&self) -> &Slots<CanvasWidget<'source>> {
        &self.library
    }

    /// Borrows the original operation slots without following weak pointers.
    #[must_use]
    pub const fn operations(&self) -> &Slots<CanvasOperation<'source>> {
        &self.operations
    }

    pub(in crate::catalog_v3) fn read(
        _: &'source str,
        source: CanonicalRecordHeader<'source>,
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            source,
            scene: fields.strong_pointer_family_array_to(
                "scene",
                WIDGET_TYPE,
                notes,
                CanvasWidget::read,
            )?,
            library: fields.strong_pointer_family_array_to(
                "library",
                WIDGET_TYPE,
                notes,
                CanvasWidget::read,
            )?,
            operations: fields.strong_pointer_family_array_to(
                "operations",
                NODE_TYPE,
                notes,
                CanvasOperation::read,
            )?,
        })
    }
}

impl<'source> PhysicalComponents<'_, '_, 'source> {
    pub(super) fn canvas_bindings(
        &mut self,
    ) -> Result<CatalogTable<CanvasBindings<'source>>, CatalogError> {
        self.definition_table(
            SOURCE_TYPE,
            ConfigurationInspection::CanvasBindings,
            CanvasBindings::read,
        )
    }
}
