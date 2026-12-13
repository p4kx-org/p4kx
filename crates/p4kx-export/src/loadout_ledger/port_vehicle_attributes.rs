// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::VehiclePortSelection;
use p4kx_extraction::{SourceUseRole, SourceValue};

use super::{Capture, PortAttributes, flag_words, tag_words};
use crate::CatalogError;
use crate::catalog_read::original::AuthoredEntryPath;
use crate::loadout::ledger::port_vehicle_sources::{VehiclePortRead, VehiclePortSources};

impl Capture<'_> {
    pub(crate) fn vehicle_attributes(
        &self,
        selection: &VehiclePortSelection<'_>,
        name: Option<&AuthoredEntryPath>,
        read: &mut VehiclePortRead<'_>,
        raw_flags: bool,
    ) -> Result<PortAttributes, CatalogError> {
        let port = selection.port();
        let (min, min_site) = port.min_size_source();
        let (max, max_site) = port.max_size_source();
        let (flags, flag_site) = port.flags_source();
        let (tags, tag_site) = port.port_tags_source();
        let (required, required_site) = port.required_tags_source();
        let (display_name, display_name_site) = port.display_name_source();
        let state = self.lock()?;
        let source = VehiclePortSources::read(self, &state, selection, name, read)?;
        let attributes = PortAttributes {
            min_size: source.value(min.clone(), min_site, SourceUseRole::Conversion)?,
            max_size: source.value(max.clone(), max_site, SourceUseRole::Conversion)?,
            flags: source.value(
                flags.map_or(SourceValue::Absent, |value| {
                    SourceValue::Present(flag_words(value))
                }),
                flag_site,
                SourceUseRole::Conversion,
            )?,
            raw_flags: raw_flags
                .then(|| {
                    source.value(
                        flags.map_or(SourceValue::Absent, |value| {
                            SourceValue::Present(value.to_owned())
                        }),
                        flag_site,
                        SourceUseRole::Payload,
                    )
                })
                .transpose()?,
            port_tags: source.value(
                tags.map_or(SourceValue::Absent, |value| {
                    SourceValue::Present(tag_words(value))
                }),
                tag_site,
                SourceUseRole::Conversion,
            )?,
            required_tags: source.value(
                required.map_or(SourceValue::Absent, |value| {
                    SourceValue::Present(tag_words(value))
                }),
                required_site,
                SourceUseRole::Conversion,
            )?,
            display_name_key: source.value(
                display_name.map_or(SourceValue::Absent, |name| {
                    SourceValue::Present(name.to_owned())
                }),
                display_name_site,
                SourceUseRole::Payload,
            )?,
            types: source.item_types(port.item_types(), selection.position())?,
            visibility: Some(source.value(
                SourceValue::Present(port.visibility().code()),
                flag_site,
                SourceUseRole::Conversion,
            )?),
        };
        drop(state);
        Ok(attributes)
    }
}
