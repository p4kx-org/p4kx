# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Package preflight keeps GLB material tags bound to the actual array slots."""

from pathlib import Path

import pytest

from p4kx_importer import mesh_preflight, package
from p4kx_importer.material_pairing import pair_by_index
from p4kx_importer.validate_package import validate_package
from synthetic import glb, manifest, write_package

_MISSING = object()


@pytest.mark.parametrize(
    ("version", "tag_0", "tag_1", "valid"),
    [
        ("1.19", 0, 1, True),
        ("1.19", 1, 0, False),
        ("1.19", 0, 0, False),
        ("1.19", 4, 1, False),
        ("1.19", None, 1, False),
        ("1.19", False, 1, False),
        ("1.19", 0.0, 1, False),
        ("1.0", _MISSING, _MISSING, True),
        ("1.2", _MISSING, _MISSING, True),
    ],
)
def test_preflight_checks_material_tag_even_when_display_names_repeat(
    tmp_path: Path, version: str, tag_0: object, tag_1: object, valid: bool
) -> None:
    data = manifest(version=version)
    mesh = data["meshes"][0]
    mesh["triangles"] = 2
    mesh["materials"] = [
        {"index": index, "name": "duplicate", "textures": {}}
        for index in range(2)
    ]
    scene = write_package(tmp_path, data)
    path = tmp_path / mesh["file"]
    tags = [
        {"name": "duplicate", **({} if value is _MISSING else {"extras": {"p4kx_index": value}})}
        for value in (tag_0, tag_1)
    ]
    path.write_bytes(glb("synthetic", ["duplicate", "duplicate"], external={"materials": tags}))

    preflight = mesh_preflight.preflight_meshes(package.load_package(scene))
    report = validate_package(scene)
    if valid:
        assert "m0001" in preflight.paths
        assert not preflight.problems
        assert report["structure"]["status"] == "valid"
    else:
        assert "m0001" not in preflight.paths
        assert len(preflight.problems) == 1
        assert "extras.p4kx_index" in preflight.problems[0].detail
        assert report["structure"]["status"] == "failed"


def test_correct_tags_pair_repeated_material_names_in_output_slot_order() -> None:
    manifest_slots = [(0, "duplicate"), (1, "duplicate")]
    blender_materials = [("duplicate", 1), ("duplicate.001", 0)]
    assert pair_by_index(manifest_slots, blender_materials) == {0: ["duplicate.001"], 1: ["duplicate"]}


@pytest.mark.parametrize(
    ("vertex_colour", "extra", "pbr", "expected"),
    [
        (True, {}, {}, {0: (0.25, 0.5, 0.75)}),
        (False, {}, {}, {}),
        (False, {}, {"baseColorFactor": [1.0] * 4}, {0: (1.0, 1.0, 1.0)}),
        (False, {"alphaMode": "MASK"}, {"baseColorFactor": [1.0] * 4}, {}),
        (False, {"alphaMode": "MASK", "alphaCutoff": 0.36}, {"baseColorFactor": [1.0] * 4}, {0: (1.0,) * 3}),
        (False, {"alphaMode": "MASK", "alphaCutoff": 0.36}, {}, {}),
        (False, {}, {"baseColorFactor": [1.0] * 4, "baseColorTexture": {"index": 0}}, {}),
        (True, {"extras": {}}, {}, {}),
        (True, {"alphaMode": "BLEND"}, {}, {}),
        (True, {"alphaMode": "MASK"}, {}, {}),
        (True, {"alphaMode": "MASK", "alphaCutoff": 1.0}, {}, {0: (0.25, 0.5, 0.75)}),
        (True, {"alphaMode": "MASK", "alphaCutoff": 1.0}, {"baseColorFactor": [1.0] * 4}, {0: (1.0,) * 3}),
        (True, {"alphaMode": "BLEND"}, {"baseColorFactor": [0.2, 0.3, 0.4, 0.3]}, {0: (0.2, 0.3, 0.4)}),
        (False, {"alphaMode": "BLEND"}, {"baseColorFactor": [1, 1, 1, 0.3]}, {}),
        (True, {"alphaMode": "BLEND"}, {"baseColorFactor": [1, 1, 1, 0]}, {}),
        (True, {"alphaMode": "MASK", "alphaCutoff": 1.1}, {}, {}),
        (False, {"alphaMode": "MASK", "alphaCutoff": 1.0}, {}, {}),
        (True, {}, {"baseColorTexture": {"index": 0}}, {}),
        (True, {}, {"baseColorFactor": [0.25, 0.5, 0.75, 0.5]}, {}),
        (True, {}, {"baseColorFactor": [True, 0.5, 0.75, 1]}, {}),
        (True, {}, {"baseColorFactor": [2, 0.5, 0.75, 1]}, {}),
    ],
)
def test_preflight_preserves_indexed_factors_with_valid_coverage(
    tmp_path: Path, vertex_colour: bool, extra: dict, pbr: dict, expected: dict
) -> None:
    data = manifest()
    scene = write_package(tmp_path, data)
    mesh = data["meshes"][0]
    attributes = {"POSITION": 0, "TEXCOORD_0": 0, **({"COLOR_0": 0} if vertex_colour else {})}
    material = {
        "extras": {"p4kx_index": 0},
        "pbrMetallicRoughness": {"baseColorFactor": [0.25, 0.5, 0.75, 1], **pbr},
        **extra,
    }
    external = {
        "meshes": [{"primitives": [{"attributes": attributes, "material": 0}]}],
        "materials": [material],
    }
    (tmp_path / mesh["file"]).write_bytes(glb(mesh["id"], ["tint"], external=external))
    preflight = mesh_preflight.preflight_meshes(package.load_package(scene))
    factors = preflight.viewport_colours[mesh["id"]]
    assert {key: factor.colour for key, factor in factors.items()} == expected
    for factor in factors.values():
        assert factor.alpha_mode == material.get("alphaMode", "OPAQUE").lower()
        assert factor.alpha == material["pbrMetallicRoughness"]["baseColorFactor"][3]


@pytest.mark.parametrize("change", [
    {"index": True}, {"primitives": 1}, {"material": "x0002"}, {"factor": [1, 0, 0, 1]},
    {"rgba": [1, float("nan"), 1, 1]}, {"rgba": [1, 1, 1, 2]}, {"rgba": [1, 0, True, 1]},
])
def test_mesh_samples_cover_every_primitive_with_a_single_binding(change):
    from p4kx_importer.glb_material_slots import ViewportFactor, bind_samples

    doc = {"meshes": [{"primitives": [{"material": 0}, {"material": 0}]}]}
    row = {"index": 0, "material": "x0001", "primitives": 2, "factor": [1] * 4, "rgba": [0.5] * 4}
    factors = {0: ViewportFactor((1, 1, 1), "opaque", 1)}
    for rejected in ([{**row, **change}], [row, row]):
        bind_samples(factors, doc, rejected, {0: "x0001", 1: "x0002"}, lambda: True)
        assert factors[0].sample is None
    bind_samples(factors, doc, [row], {0: "x0001"}, lambda: True)
    assert factors[0].sample == row
