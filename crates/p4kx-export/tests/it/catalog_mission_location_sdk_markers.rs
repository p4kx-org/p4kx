// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_export::{CatalogPublicationMode, build_catalog};
use serde_json::{Value, json};

use super::TestResult;
use crate::commodity_v3_fixture::{self, DcbOrigin, guid};
use crate::health_origin_assertions as proof;
use crate::sdk_fixture_catalogs::assert_marker_inventory;
use crate::spawns_fixture::{self, LOCATION_A};

#[test]
fn mission_location_tag_markers_distinguish_all_dataforge_origins() -> TestResult {
    for (source, expected) in [
        (DcbOrigin::Plain, Some(false)),
        (DcbOrigin::Encrypted, Some(true)),
        (DcbOrigin::Unknown, None),
    ] {
        let (_folder, archive) = commodity_v3_fixture::open(&spawns_fixture::database(), source)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let selection = CatalogRecordSelection::Guid(guid(LOCATION_A).parse()?);
        session.with_mission_location_templates(selection, None, |snapshot| {
            let [row] = snapshot.rows.as_slice() else {
                return Err("one original template".into());
            };
            let tag = row
                .tags()
                .value()
                .and_then(|tags| tags.first())
                .ok_or("one known original tag")?;
            let projected = tag.path()?;
            assert_eq!(
                projected.origin().contains_encrypted_source(),
                expected,
                "the value independently preserves the original DCB origin"
            );
            assert_eq!(
                projected.origin().source_uses_refs(),
                [],
                "no tag uses in the SDK"
            );
            assert_marker_inventory(&snapshot.source_inventory);
            Ok::<_, Box<dyn std::error::Error>>(())
        })??;
        let mut options = commodity_v3_fixture::options();
        options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
        let catalog: Value = serde_json::from_slice(
            build_catalog(&archive, options.with_full_provenance())?.json(),
        )?;
        let tag = proof::at(&catalog, "/missionLocationTemplates/0/tags/value/0/path")?;
        assert_eq!(
            tag.get("containsEncryptedSource"),
            Some(&json!(expected)),
            "the independent Full Catalog records the original DCB origin",
        );
        assert_ne!(
            proof::uses(&catalog, tag)?,
            [] as [&Value; 0],
            "the Full Catalog references the original tag operand",
        );
        proof::closure(&catalog)?;
    }
    Ok(())
}

#[path = "mission_location_tag_owner_selection.rs"]
mod owner_selection;
