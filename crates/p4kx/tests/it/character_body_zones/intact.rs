// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_assembly::BodyVariant;
use p4kx_testkit::{ZONE_JACKET, ZONE_SHIRT};
use serde_json::{Value, json};

use super::{Package, TestResult};

pub(super) fn check_outfit(
    archive: &Path,
    destination: &Path,
    variant: BodyVariant,
    base: &Package,
    outfit: &Package,
) -> TestResult {
    let target = destination.join("intact");
    let pieces = [ZONE_SHIRT, ZONE_JACKET];
    super::export(
        archive,
        &target,
        variant,
        &pieces,
        &["--body-zones=intact"],
        0,
    )?;
    let intact = Package::read(&target)?;
    let map = super::body_map(&intact.manifest)?;
    assert_eq!(
        map.pointer("/body/omitted"),
        Some(&json!([])),
        "intact geometry omits no zones"
    );
    assert_eq!(
        map.get("parts"),
        super::body_map(&outfit.manifest)?.get("parts"),
        "coverage remains available with the intact body"
    );
    assert_eq!(
        intact.bind_pose()?,
        outfit.bind_pose()?,
        "the bind pose is independent of masking"
    );
    for piece in pieces {
        assert_eq!(
            intact.part_primitives(piece)?,
            outfit.part_primitives(piece)?,
            "changing body coverage preserves the geometry of {piece}"
        );
    }
    verify_coverage_geometry(&intact, base, outfit, map)
}

fn verify_coverage_geometry(
    intact: &Package,
    base: &Package,
    outfit: &Package,
    map: &Value,
) -> TestResult {
    let mut triangles = intact.body_primitives()?;
    assert_eq!(
        triangles,
        base.body_primitives()?,
        "all base body triangles survive"
    );
    for part in map
        .get("parts")
        .and_then(Value::as_array)
        .ok_or("outfit parts")?
    {
        let covers = part
            .pointer("/coverage/covers")
            .and_then(Value::as_array)
            .ok_or("definite zones")?;
        for zone in covers {
            assert!(
                triangles.remove(zone.as_str().ok_or("zone")?).is_some(),
                "covered zone {zone} must be present in the intact body"
            );
        }
    }
    assert_eq!(
        triangles,
        outfit.body_primitives()?,
        "applying the coverage map reproduces the masked outfit"
    );
    Ok(())
}
