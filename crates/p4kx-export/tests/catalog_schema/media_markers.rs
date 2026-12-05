// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use serde_json::Value;

use super::TestResult;

const MEDIA_REFERENCE_FIELDS: &[(&str, &[&str])] = &[
    (
        "DisplaySettings",
        &[
            "locationMedicalImagePath",
            "starMapGeomPath",
            "starMapMaterialPath",
            "starMapShapePath",
        ],
    ),
    (
        "StarmapObjectDefinition",
        &[
            "locationMedicalImagePath",
            "starMapGeomPath",
            "starMapMaterialPath",
            "starMapShapePath",
            "locationImagePath",
        ],
    ),
    (
        "StarmapAssetManager",
        &["previewImagePath", "previewIconPath"],
    ),
    ("StarmapResourcePath", &["path"]),
    ("GeometryAsset", &["path"]),
    ("ProjectileMaterial", &["path"]),
    ("GeometryData", &["proxyCdfPath"]),
    (
        "ResourceType",
        &["defaultThumbnailPath", "defaultThumbnailPathSVG"],
    ),
    (
        "ResourceGroupDefinition",
        &["defaultThumbnailPath", "defaultThumbnailPathSVG"],
    ),
    ("JurisdictionDefinition", &["logoPath"]),
    (
        "ManufacturerDisplayFeatures",
        &["frontendBackground", "logoSimplifiedWhite"],
    ),
    ("ClimateSubAsset", &["geometryPath", "materialPath"]),
    ("ClimateAppearance", &["debrisPath", "farLutPath"]),
    ("GeologyGeometry", &["geometryPath", "materialPath"]),
    (
        "PlanetGeologyAsset",
        &["mineableConfigPath", "mineableMaterialPath"],
    ),
    (
        "GeologyReferences",
        &["geometry", "material", "mineableConfig", "mineableMaterial"],
    ),
    (
        "EcosystemTextures",
        &[
            "climate",
            "data",
            "elevation",
            "normal",
            "objectPresetSpawnMask",
        ],
    ),
    (
        "EcosystemTextureLinks",
        &[
            "climate",
            "data",
            "elevation",
            "normal",
            "objectPresetSpawnMask",
        ],
    ),
    ("GroundLayer", &["textureName"]),
    ("TextureLayer", &["textureName"]),
    ("LayerTextureLink", &["target"]),
    ("ShadingClass", &["groundTexture"]),
    ("FlareField", &["texture"]),
    (
        "EntityAnimationController",
        &["animationController", "animationDatabase"],
    ),
    ("MotionComponent", &["actionController", "animDatabase3P"]),
    ("AssetLink", &["path"]),
    (
        "WeaponPlayerAnimationCandidate",
        &["branchDatabase", "optionDatabase"],
    ),
    ("DatabaseScopes", &["database"]),
];

const NON_MEDIA_SCHEMA_PATHS: &[&str] = &[
    "/$defs/SourcedValueOfstring",
    "/$defs/LooseArchivePath",
    "/$defs/PhysicalEntryRef",
    "/$defs/CatalogRecordReference",
    "/$defs/GameTextRef",
    "/$defs/DisplaySettings/properties/navIcon",
    "/$defs/StarmapObjectDefinition/properties/navIcon",
    "/$defs/FlareField/properties/value",
    "/$defs/StarmapObjectDefinition/properties/fileName",
    "/$defs/ManufacturerAudioTrigger/properties/audioTrigger",
];

#[test]
fn both_catalog_profiles_have_the_exact_explicit_media_reference_inventory() {
    let full = p4kx_export::catalog_schema();
    let markers = p4kx_export::catalog_marker_schema();
    let expected = expected_media_paths();
    let full_annotations = media_annotations(&full);
    let marker_annotations = media_annotations(&markers);
    assert_eq!(
        full_annotations, expected,
        "Full marks exactly the approved media-reference fields"
    );
    assert_eq!(
        marker_annotations, expected,
        "MarkersOnly retains exactly the approved media-reference fields"
    );
}

#[test]
fn media_annotations_leave_shared_carriers_controls_and_game_text_separate() -> TestResult {
    for (profile, schema) in [
        ("Full", p4kx_export::catalog_schema()),
        ("MarkersOnly", p4kx_export::catalog_marker_schema()),
    ] {
        for &path in NON_MEDIA_SCHEMA_PATHS {
            let node = schema
                .pointer(path)
                .ok_or_else(|| format!("{profile} requires the non-media control {path}"))?;
            assert!(
                node.get("x-gameMedia").is_none(),
                "{profile} must not classify the generic carrier or control {path} as media"
            );
        }
        let definitions = schema["$defs"]
            .as_object()
            .ok_or("the generated schema requires typed definitions")?;
        for (name, node) in definitions {
            if name.starts_with("SourcedValueOf") {
                assert!(
                    node.get("x-gameMedia").is_none(),
                    "{profile} must classify owning fields rather than generic {name}"
                );
            }
        }
        assert_eq!(
            schema
                .pointer("/$defs/GameTextRef/x-gameText")
                .and_then(Value::as_bool),
            Some(true),
            "{profile} keeps game-text protection independent of media classification"
        );
    }
    Ok(())
}

fn expected_media_paths() -> BTreeSet<String> {
    let mut expected = BTreeSet::new();
    for (definition, fields) in MEDIA_REFERENCE_FIELDS {
        for field in *fields {
            let path = format!("/$defs/{definition}/properties/{field}");
            assert!(
                expected.insert(path),
                "each approved media-reference field occurs once"
            );
        }
    }
    expected
}

fn media_annotations(schema: &Value) -> BTreeSet<String> {
    let mut annotations = BTreeSet::new();
    collect_annotations(schema, "", &mut annotations);
    annotations
}

fn collect_annotations(node: &Value, path: &str, annotations: &mut BTreeSet<String>) {
    match node {
        Value::Object(members) => {
            if let Some(annotation) = members.get("x-gameMedia") {
                assert_eq!(
                    annotation.as_bool(),
                    Some(true),
                    "the media annotation at {path} must be the explicit boolean true"
                );
                annotations.insert(path.to_owned());
            }
            for (name, child) in members {
                let name = name.replace('~', "~0").replace('/', "~1");
                collect_annotations(child, &format!("{path}/{name}"), annotations);
            }
        }
        Value::Array(children) => {
            for (index, child) in children.iter().enumerate() {
                collect_annotations(child, &format!("{path}/{index}"), annotations);
            }
        }
        _ => {}
    }
}
