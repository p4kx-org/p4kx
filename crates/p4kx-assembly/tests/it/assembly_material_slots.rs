// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_assembly::Assembly;
use p4kx_extraction::Archive;
use p4kx_testkit::{ASSEMBLY_GUN_PAINT, TestEntry};

use crate::assembly_support::{self, TestResult};

const SHORT: &str = "<Material><SubMaterials><Material/><Material/></SubMaterials></Material>";
const EMPTY_SLOT: &str =
    "<Material><SubMaterials><Material/><Material/><MaterialRef/></SubMaterials></Material>";
const MODEL: &str = "objects/test/cube";

fn ship(override_xml: &str, model_xml: Option<&str>) -> Result<Assembly, Box<dyn Error>> {
    let mut entries = assembly_support::entries();
    for entry in &mut entries {
        let replacement = match entry.path() {
            r"Data\Objects\Test\gun_paint.mtl" => Some(override_xml),
            r"Data\Objects\Test\cube.mtl" => model_xml,
            _ => None,
        };
        if let Some(xml) = replacement {
            *entry = TestEntry::stored(entry.path(), xml);
        }
    }
    let fixture = assembly_support::fixture(entries)?;
    let archive = Archive::open(&fixture.path)?;
    assembly_support::assemble(&archive, "TEST_Ship", 1)
}

#[test]
fn an_out_of_range_slot_selects_the_complete_embedded_table_for_the_whole_model() -> TestResult {
    let assembly = ship(SHORT, None)?;
    let mut libraries = Vec::new();
    for path in ["hardpoint_relay", "hardpoint_weapon_nose/hardpoint_class_2"] {
        let part = assembly.part_at(path).ok_or("attachment")?;
        let library = part.materials().library().ok_or("model library")?;
        assert_eq!(library.path, MODEL);
        assert!(part.geometry_selector().is_some());
        assert!(part.material_selector().is_none());
        let level = part
            .model()
            .and_then(|model| model.nearest_lod(1))
            .ok_or("model")?;
        assert_eq!(level.level, 0);
        assert!(!level.requires_material_fallback(part.materials()));
        libraries.push(library);
    }
    assert!(std::ptr::eq(libraries[0], libraries[1]));
    Ok(())
}

#[test]
fn empty_authored_slots_and_single_materials_keep_the_entity_library() -> TestResult {
    for xml in [EMPTY_SLOT, "<Material/>"] {
        let assembly = ship(xml, None)?;
        let part = assembly.part_at("hardpoint_relay").ok_or("relay")?;
        let library = part.materials().library().ok_or("entity library")?;
        assert_eq!(library.path, ASSEMBLY_GUN_PAINT);
        assert!(part.material_selector().is_some());
        assert_eq!(library.is_empty_slot(2), xml == EMPTY_SLOT);
    }
    Ok(())
}

#[test]
fn an_incomplete_embedded_table_cannot_replace_the_entity_library() -> TestResult {
    for model in [SHORT, EMPTY_SLOT] {
        let assembly = ship(SHORT, Some(model))?;
        let part = assembly.part_at("hardpoint_relay").ok_or("relay")?;
        let library = part.materials().library().ok_or("entity library")?;
        assert_eq!(library.path, ASSEMBLY_GUN_PAINT);
        assert!(part.material_selector().is_some());
    }
    Ok(())
}
