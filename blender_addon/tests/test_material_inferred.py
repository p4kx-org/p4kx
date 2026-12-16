# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Test image reuse on inferred surfaces independently of Blender."""

from dataclasses import replace

import pytest

from p4kx_importer.material_graph import BuildContext
from p4kx_importer.material_inferred import shared_paint
from p4kx_importer.material_model import parse_materials
from p4kx_importer.package import Mesh, MeshMaterial
from synthetic_materials import description, layer, slot


def panels(*, packed=False):
    records = [description("x0100", "Layer", textures=[
        slot("TexSlot1", "diffuse", "t0001", file="tile_diff.tif"),
        slot("TexSlot2", "normal", "t0002", file="tile_ddna.tif"),
        slot("TexSlot7", "detail", "t0003"), slot("TexSlot8", "blend", "t0004"),
    ], parameters=[
        {"name": key, "value": "0.5"} for key in ("DetailDiffuse", "DetailGloss", "DetailBump")
    ]), description("x0101", "Layer")]
    entries = []
    for i in range(4):
        name = f"x{i:04d}"
        primary = layer(
            "Primary", "x0100", tint_colour=[0.1, 0.1, 0.1], uv_tiling=2.0, gloss_mult=0.1 * i,
        )
        records.append(description(
            name, "HardSurface", reads_vertex_colours=True,
            gen_mask=["VERTCOLORS", "USE_DAMAGE_MAP", "WEAR_LAYER", "USE_DETAIL_MAPS"],
            parameters=[{"name": "WearBlendBase", "value": "0"}],
            layers=[primary, layer("Wear", "x0101")], layer_shares=[1.0, 0.0],
        ))
        entries.append(MeshMaterial(i, name, {}, name))
    alpha = {"t0001": "none", "t0002": "smoothness", "t0003": "opacity", "t0004": "none"}
    context = BuildContext(
        parse_materials(records, []), None, alpha, unused_detail_red=lambda key: packed and key == "t0003",
    )
    return Mesh("mesh", "m.glb", tuple(entries)), context


@pytest.mark.parametrize("packed", [True, False])
def test_only_the_shared_colour_and_normal_change(packed):
    mesh, context = panels(packed=packed)
    spec = shared_paint([0, 1, 2, 3], mesh, context, 0.87, 0.24)
    assert spec is not None
    assert spec.node("bsdf").inputs == {"Roughness": 0.87, "Metallic": 0.24}
    assert spec.linked("bsdf", "Normal") and spec.linked("bsdf", "Base Color")
    assert not spec.linked("bsdf", "Roughness") and not spec.linked("bsdf", "Metallic")
    expected = {"t0001", "t0002"} if packed else {"t0001", "t0002", "t0003"}
    assert {node.texture for node in spec.nodes if node.texture} == expected
    assert not spec.properties


@pytest.mark.parametrize("indices", [None, 42, [0, 1, 2], [0, 1, 2, 2], [1, 2, 3, 4], [False, 1, 2, 3]])
def test_invalid_or_incomplete_panels_keep_the_imported_colour(indices):
    mesh, context = panels()
    assert shared_paint(indices, mesh, context, 0.5, 0.0) is None


def test_different_mapping_or_missing_image_keeps_the_imported_colour():
    mesh, context = panels()
    missing = replace(context, loadable=lambda key: key != "t0001")
    assert shared_paint(range(4), mesh, missing, 0.5, 0.0) is None
    panel = context.materials["x0002"]
    changed = replace(panel, layers=(replace(panel.layers[0], uv_tiling=4.0), panel.layers[1]))
    changed_context = replace(context, materials={**context.materials, panel.id: changed})
    assert shared_paint(range(4), mesh, changed_context, 0.5, 0.0) is None


@pytest.mark.parametrize(("key", "changes"), [
    ("x0100", {"no_draw": True}), ("x0100", {"shader": "NoDraw"}), ("x0100", {"opacity": 0.0}),
    ("x0000", {"two_sided": True}), ("x0002", {"two_sided": True}),
    ("x0001", {"emissive": (0.1, 0.0, 0.0)}), ("x0002", {"layer_shares": (0.7, 0.3)}),
])
def test_unsuitable_panels_preserve_the_original_material(key, changes):
    mesh, context = panels()
    altered = replace(context.materials[key], **changes)
    context = replace(context, materials={**context.materials, key: altered})
    assert shared_paint(range(4), mesh, context, 0.5, 0.0) is None
