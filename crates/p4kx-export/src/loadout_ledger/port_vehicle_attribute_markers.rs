// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{VehicleAttributeEvidence, VehicleXmlSite};
use p4kx_extraction::{FieldOrigin, SourceUseRole, SourceUses};

use super::{VehicleFiles, VehiclePortSources, attribute_role};
use crate::CatalogError;

impl VehiclePortSources<'_> {
    pub(super) fn attribute_marker(
        &self,
        evidence: Option<&VehicleAttributeEvidence>,
        role: SourceUseRole,
    ) -> Result<FieldOrigin, CatalogError> {
        let Some(evidence) = evidence else {
            return Ok(self.sources.origin(&[], false));
        };
        let mut marker = self.files.site_marker(
            evidence.original(),
            attribute_role(evidence, role),
            self.sources,
        )?;
        for selector in evidence.selectors() {
            let selected =
                self.files
                    .site_marker(selector, SourceUseRole::Selector, self.sources)?;
            marker = self
                .sources
                .origin_with_origins([&marker, &selected], true)?;
        }
        Ok(marker)
    }
}

impl VehicleFiles<'_> {
    pub(super) fn site_marker(
        &self,
        site: &VehicleXmlSite,
        role: SourceUseRole,
        sources: &SourceUses,
    ) -> Result<FieldOrigin, CatalogError> {
        let Some(entries) = self.site_entries(site)? else {
            return Ok(sources.origin(&[], false));
        };
        entries.vehicle_xml_marker(site, role)
    }
}
