// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Landing gear level selection for invalid texture coordinates.
use std::error::Error;

use p4kx_assembly::{Assembly, AssemblyOptions, Part};
use p4kx_extraction::Archive;
use p4kx_testkit::{DataForgeBuilder, TestEntity, TestEntry, TestModel, TestNormals};

use crate::assembly_support::{self, TestResult};

const SHIP: &str = "Gear_Ship";
const GEAR: &str = "Objects/Test/gear.cdf";
const DEFINITION: &str = r#"<CharacterDefinition>
        <Model File="Objects/Test/gear.chr"/>
        <AttachmentList>
            <Attachment Type="CA_SKIN" AName="Gear" Binding="Objects/Test/gear.skin"/>
        </AttachmentList>
    </CharacterDefinition>"#;
const MATERIAL: &str = r#"<Material><SubMaterials>
        <Material/><Material Name="caps" Shader="Illum"/><Material Name="sides" Shader="Illum"/>
    </SubMaterials></Material>"#;

fn bad_second_set() -> TestModel {
    let skin = TestModel::two_bone_skin().with_normals(TestNormals::None);
    let mut second = vec![[0.25, 0.75]; skin.vertices().len()];
    if let Some(first) = second.first_mut() {
        *first = [0.25, f32::NEG_INFINITY];
    }
    skin.with_second_uvs(second)
}

fn bad_first_set() -> TestModel {
    TestModel::two_bone_skin().with_uv(0, [f32::INFINITY, 0.5])
}

fn gears(detail: TestModel, options: AssemblyOptions) -> Result<Assembly, Box<dyn Error>> {
    let ship = TestEntity::new(1, SHIP, "entities/gear_ship.xml")
        .geometry("Objects/Test/ship.cgf", None)
        .vehicle("", "")
        .landing_system(2);
    let system = p4kx_testkit::landing_system_record(
        2,
        "Gear_LandingSystem",
        &[("cube", GEAR, 1.0), ("cube_mesh", GEAR, 1.0)],
    );
    let data = p4kx_testkit::entity_schema(DataForgeBuilder::new())
        .record(ship.record())
        .record(system)
        .build();
    // The last corner of the cube shares vertex 13's position and bone.
    let skin = bad_second_set().with_lod(detail.with_index(35, 13));
    let fixture = assembly_support::fixture(vec![
        TestEntry::stored(r"Data\Game2.dcb", data),
        TestEntry::stored(
            r"Data\Objects\Test\ship.cgf",
            TestModel::cube().single_file().cgf(),
        ),
        TestEntry::stored(r"Data\Objects\Test\cube.mtl", MATERIAL),
        TestEntry::stored(r"Data\Objects\Test\gear.cdf", DEFINITION),
        TestEntry::stored(r"Data\Objects\Test\gear.skin", skin.cgf()),
        TestEntry::stored(r"Data\Objects\Test\gear.skinm", skin.cgfm()),
        TestEntry::stored(
            r"Data\Objects\Test\gear_lod1.skin",
            skin.lod_cgf(1).ok_or("LOD1")?,
        ),
        TestEntry::stored(
            r"Data\Objects\Test\gear_lod1.skinm",
            skin.lod_cgfm(1).ok_or("geometry")?,
        ),
    ])?;
    let archive = Archive::open(&fixture.path)?;
    assembly_support::assemble_with(&archive, SHIP, &options.with_lod(1))
}

fn check_gears(assembly: &Assembly, level: u32, primary: usize) -> TestResult {
    for path in ["landing_gear/cube", "landing_gear/cube_mesh"] {
        let model = assembly.part_at(path).and_then(Part::model).ok_or(path)?;
        let [lod] = model.lods.as_slice() else {
            return Err("one selected gear level".into());
        };
        let [mesh] = lod.meshes.as_slice() else {
            return Err("one skinned mesh".into());
        };
        assert_eq!(lod.level, level, "{path}");
        assert_eq!(mesh.non_finite_primary_uvs, primary, "{path}");
        assert_eq!(mesh.non_finite_uvs, 1, "{path}");
    }
    Ok(())
}

#[test]
fn invalid_primary_uvs_select_the_base_with_an_intact_first_set() -> TestResult {
    let detail = bad_first_set();
    check_gears(&gears(detail, AssemblyOptions::default())?, 0, 0)
}

#[test]
fn a_bad_second_set_keeps_the_requested_level() -> TestResult {
    check_gears(&gears(bad_second_set(), AssemblyOptions::default())?, 1, 0)
}

#[test]
fn the_base_must_fit_the_budget_for_both_gear_instances() -> TestResult {
    let detail = bad_first_set();
    let both = TestModel::cube().vertices().len() + 2 * detail.vertices().len();
    let options = AssemblyOptions::default().with_limits(3, both - 1);
    check_gears(&gears(detail, options)?, 1, 1)
}
