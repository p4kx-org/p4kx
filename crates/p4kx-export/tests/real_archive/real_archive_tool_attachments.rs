// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::{AmmoBinding, WeaponSourceSnapshot};
use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_extraction::{DataForgeEntry, Filter};
use serde_json::Value;

use super::{equipment_input, variant_parity};
use crate::authored_component_witness;
use crate::real_archive_catalog_table_parity::{self, Origins, TestResult};
use crate::real_archive_equipment_catalog::BINDINGS;
use crate::real_archive_item_durability;

#[path = "tool_attachment_expectations.rs"]
mod defaults;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and P4KX_NEW_SDK_BUILD=13220821"]
fn installed_tool_bindings_keep_default_attachment_evidence() -> TestResult {
    equipment_input::with_archive(|archive| {
        assert_eq!(
            archive.build().ok_or("LIVE Build")?.change_number(),
            "13220821",
            "the named tools require their original LIVE Build"
        );
        let entry = DataForgeEntry::read(archive)?;
        let (summary, catalog) = variant_parity::scoped_normal_with_inventory(
            archive,
            &entry,
            &Filter::new("grin_multitool_"),
            BINDINGS,
            &Origins::default(),
        )?;
        let bindings = real_archive_item_durability::rows(&catalog, BINDINGS)?;
        let session = CatalogQuerySession::from_entry(
            archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?;
        let parsed = session.parsed(None)?;
        for index in [defaults::SALVAGE_REPAIR, defaults::GRAPPLE] {
            let mut rows = bindings
                .iter()
                .filter(|row| {
                    row.get("type").and_then(Value::as_str) == Some("weaponMagazineSlots")
                })
                .filter_map(|row| row.get("value"))
                .filter(|slots| {
                    slots
                        .pointer("/ownerRecordIndex/value")
                        .and_then(Value::as_u64)
                        == Some(u64::from(index))
                });
            let slots = rows.next().ok_or("the tool's magazine declaration")?;
            assert!(rows.next().is_none(), "multiple declarations for {index}");
            let mut origins = Origins::default();
            origins.extend(summary.source_inventory(), std::slice::from_ref(slots))?;
            assert!(origins.contributing_counts().0 > 0, "missing source uses");
            if index == defaults::SALVAGE_REPAIR {
                defaults::check_salvage_repair(slots)?;
            } else {
                defaults::check_grapple(slots)?;
            }
            parsed.with_weapon_sources(index, None, |snapshot| compare_sdk(&snapshot, slots))??;
        }
        Ok(())
    })
}

fn compare_sdk(snapshot: &WeaponSourceSnapshot<'_>, slots: &Value) -> TestResult {
    real_archive_catalog_table_parity::require_marker_inventory(snapshot.source_inventory())?;
    let [source] = snapshot.rows() else {
        return Err("expected one SDK tool owner".into());
    };
    let mut declarations = source
        .ammo_bindings
        .iter()
        .filter_map(|binding| match binding {
            AmmoBinding::WeaponMagazineSlots { value } => Some(value),
            _ => None,
        });
    let value = declarations.next().ok_or("missing SDK tool binding")?;
    assert!(declarations.next().is_none(), "multiple SDK tool bindings");
    authored_component_witness::compare_marker_row(slots, value)
}
