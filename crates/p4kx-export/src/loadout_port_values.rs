// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Projects resolved ports while preserving the original declaration states.

use std::sync::Arc;

use p4kx_assembly::{
    Attachment, LoadoutRecordReader, PortDefinition, PortNode, Target, VehicleItemType,
    VehiclePortSelection,
};
use p4kx_extraction::{
    CancelToken, RecordTree, SourceUses, SourceValue, SourcedValue, StructValue, Value,
};

use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_query_session;
use crate::contract_loadout::{LoadoutPort, PortSubTypes, PortType};
use crate::guid_text::CatalogGuid;
use crate::loadout::alignment::{AlignmentLookup, AlignmentMode, LoadoutAlignment};
use crate::loadout::ledger::{self, MountFlagCapture};
use crate::{CatalogError, ExportAccountingError};

/// Siblings can share even an oversized or partially decoded tree rejected by the visit cache.
#[derive(Default)]
pub(super) struct Declarations<'read>(Option<Arc<RecordTree<'read>>>);

pub(super) struct LoadoutPortValues<'read> {
    input: &'read OriginalCatalogInput<'read, 'read>,
    records: &'read dyn LoadoutRecordReader,
    mount_flags: MountFlagCapture,
    cancel: Option<&'read CancelToken>,
}

impl<'read> LoadoutPortValues<'read> {
    pub(super) const fn new(
        input: &'read OriginalCatalogInput<'read, 'read>,
        records: &'read dyn LoadoutRecordReader,
        mount_flags: MountFlagCapture,
        cancel: Option<&'read CancelToken>,
    ) -> Self {
        Self {
            input,
            records,
            mount_flags,
            cancel,
        }
    }

    const fn sources(&self) -> &SourceUses {
        &self.input.origins().uses
    }

    fn value<T>(&self, state: SourceValue<T>) -> SourcedValue<T> {
        self.sources().value(state, &[], false)
    }

    fn present<T>(&self, value: T) -> SourcedValue<T> {
        self.value(SourceValue::Present(value))
    }

    pub(super) fn read(
        &self,
        port: &PortNode,
        declarations: &mut Declarations<'read>,
        xml: Option<&VehiclePortSelection<'_>>,
        visibility: &'static str,
        alignment: &mut dyn AlignmentLookup,
    ) -> Result<LoadoutPort, CatalogError> {
        catalog_query_session::checkpoint(self.cancel)?;
        let mut row = LoadoutPort::named(self.present(port.name().to_owned()));
        let visibility = match (port.definition(), xml) {
            (Some(definition), _) => {
                self.definition(&mut row, definition, declarations)?;
                visibility
            }
            (None, Some(xml)) => {
                self.vehicle(&mut row, xml);
                xml.port().visibility().code()
            }
            (None, None) => visibility,
        };
        row.visibility = self.present(visibility);
        row.source_constraints =
            LoadoutAlignment::read(port, alignment, AlignmentMode::Values(self.sources()))?
                .alignment;
        match port.attachment() {
            Attachment::Empty => {}
            Attachment::Entity(child) => {
                row.item_guid = self.present(CatalogGuid(child.guid()));
                row.item_class_name = self.present(child.class_name().to_owned());
                if self.mount_flags == MountFlagCapture::OriginalAndNormalized
                    && !child.is_docked_vehicle()
                {
                    let raw = match port.definition() {
                        Some(definition) => row.flags.map_ref(|_| definition.flags().to_owned()),
                        None => self.value(optional(
                            xml.and_then(|selected| selected.port().flags_source().0),
                            str::to_owned,
                        )),
                    };
                    row.raw_flags = Some(Box::new(raw));
                }
            }
            Attachment::Unresolved(target) => match target.target() {
                Target::Reference(guid) => row.item_guid = self.present(CatalogGuid(*guid)),
                Target::ClassName(name) => row.item_class_name = self.present(name.clone()),
                Target::Unreadable => {
                    row.item_guid = self.value(SourceValue::Unreadable);
                    row.item_class_name = self.value(SourceValue::Unreadable);
                }
            },
        }
        Ok(row)
    }

    fn definition(
        &self,
        row: &mut LoadoutPort,
        definition: &PortDefinition,
        declarations: &mut Declarations<'read>,
    ) -> Result<(), CatalogError> {
        let position = definition.position();
        let tree = self.declarations(declarations, position.record_index())?;
        // Resolver strings merge absent and empty attributes. Use their physical declarations.
        let component = element(tree.field("Components"), position.component_ordinal())?;
        let port = element(component.field("Ports"), position.port_ordinal())?;
        row.min_size = self.field(port, "MinSize", |_| definition.min_size());
        row.max_size = self.field(port, "MaxSize", |_| definition.max_size());
        row.flags = self.field(port, "Flags", |raw| {
            ledger::port_text(raw).map(ledger::flag_words)
        });
        row.port_tags = self.field(port, "PortTags", |raw| {
            ledger::port_text(raw).map(ledger::tag_words)
        });
        row.required_tags = self.field(port, "RequiredPortTags", |raw| {
            ledger::port_text(raw).map(ledger::tag_words)
        });
        row.display_name_key = self.field(port, "DisplayName", |raw| {
            ledger::port_text(raw).map(str::to_owned)
        });
        row.types = self.collection(port.field("Types"), |items| {
            items
                .iter()
                .filter_map(|item| self.record_type(item))
                .collect()
        });
        Ok(())
    }

    fn declarations<'node>(
        &self,
        cache: &'node mut Declarations<'read>,
        index: u32,
    ) -> Result<&'node RecordTree<'read>, CatalogError> {
        if cache
            .0
            .as_ref()
            .is_none_or(|tree| tree.record_index() != index)
        {
            let record = self
                .input
                .forge()
                .record(index)
                .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
            let tree = self
                .records
                .read(&record)
                .map_err(CatalogError::DataForge)?
                .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
            self.input.record_scope(&record, &tree)?;
            cache.0 = Some(tree);
        }
        cache
            .0
            .as_deref()
            .ok_or_else(|| ExportAccountingError::ConflictingSourceDatum.into())
    }

    fn field<T>(
        &self,
        port: &StructValue<'_>,
        name: &str,
        parse: impl FnOnce(&Value<'_>) -> Option<T>,
    ) -> SourcedValue<T> {
        self.value(port.field(name).map_or(SourceValue::Absent, |value| {
            ledger::port_field(value, parse)
        }))
    }

    fn collection<T>(
        &self,
        field: Option<&Value<'_>>,
        project: impl FnOnce(&[Value<'_>]) -> T,
    ) -> SourcedValue<T> {
        self.value(match field {
            Some(Value::Array(items)) => SourceValue::Present(project(items)),
            Some(Value::Null) => SourceValue::Null,
            Some(Value::Error(_)) => SourceValue::Unreadable,
            Some(_) => SourceValue::Unsupported,
            None => SourceValue::Absent,
        })
    }

    fn record_type(&self, value: &Value<'_>) -> Option<PortType> {
        let Value::Struct(kind) = value else {
            return None;
        };
        let name = self.field(kind, "Type", |raw| {
            ledger::port_text(raw).map(str::to_owned)
        });
        let sub_types = self.collection(kind.field("SubTypes"), |items| {
            let names = items
                .iter()
                .filter_map(ledger::port_text)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect();
            PortSubTypes::shared(names, self.present(()))
        });
        Some(PortType {
            r#type: name,
            sub_types,
        })
    }

    fn vehicle(&self, row: &mut LoadoutPort, xml: &VehiclePortSelection<'_>) {
        let port = xml.port();
        row.min_size = self.value(port.min_size_source().0.clone());
        row.max_size = self.value(port.max_size_source().0.clone());
        row.flags = self.value(optional(port.flags_source().0, ledger::flag_words));
        row.port_tags = self.value(optional(port.port_tags_source().0, ledger::tag_words));
        row.required_tags = self.value(optional(port.required_tags_source().0, ledger::tag_words));
        row.display_name_key = self.value(optional(port.display_name_source().0, str::to_owned));
        row.types = self.present(
            port.item_types()
                .iter()
                .map(|kind| self.vehicle_type(kind))
                .collect(),
        );
    }

    fn vehicle_type(&self, kind: &VehicleItemType) -> PortType {
        let sub_types = kind
            .declared_subtypes()
            .map_or(SourceValue::Absent, |names| {
                SourceValue::Present(PortSubTypes::shared(names.to_vec(), self.present(())))
            });
        PortType {
            r#type: self.present(kind.item_type().to_owned()),
            sub_types: self.value(sub_types),
        }
    }
}

fn element<'read, 'source>(
    array: Option<&'read Value<'source>>,
    ordinal: usize,
) -> Result<&'read StructValue<'source>, CatalogError> {
    if let Some(Value::Array(items)) = array
        && let Some(Value::Struct(item)) = items.get(ordinal)
    {
        return Ok(item);
    }
    Err(ExportAccountingError::ConflictingSourceDatum.into())
}

fn optional<T>(value: Option<&str>, parse: impl FnOnce(&str) -> T) -> SourceValue<T> {
    value.map_or(SourceValue::Absent, |text| {
        SourceValue::Present(parse(text))
    })
}
