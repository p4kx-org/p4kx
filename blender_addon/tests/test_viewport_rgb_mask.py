# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks masked Illum paint with a tinted RGB image and no alpha input."""

from types import SimpleNamespace

import pytest

from p4kx_importer.glb_material_slots import collect_viewport_colours
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import parse_materials
from p4kx_importer.mesh_preflight import _tile_tints
from p4kx_importer.viewport_paint import viewport_paint
from synthetic_materials import description, slot
from test_viewport_colour import BLUE, RED, image, viewport_material


def paint(*, alpha="none", missing=None, current=RED, factor=RED, cutoff=0.5, mixed=False,
          vertex=False, broken=False, **fields):
    textures = [
        slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot2", "normal", "t0002"),
        slot("TexSlot4", "specular", "t0003"), slot("TexSlot6", "detail", "t0004"),
    ]
    desc = description(
        "x0001", "Illum", diffuse=list(RED), textures=textures, reads_vertex_colours=False,
        gen_mask=["SPECULAR_MAP", "NORMAL_MAP", "VERTCOLORS"], alpha_mode="mask", alpha_test=0.5,
    )
    desc.update(fields)
    materials = parse_materials([desc], [])
    alphas = {"t0001": alpha, "t0002": "smoothness", "t0003": "opacity", "t0004": "opacity"}
    if missing:
        del alphas[missing]
    mesh = SimpleNamespace(rig=None, palette_id=None, materials=[SimpleNamespace(material="x0001", index=0)])
    package = SimpleNamespace(material_descriptions=materials, textures=alphas)
    tints = _tile_tints(package, mesh, alphas)
    attrs = {"TEXCOORD_0": 0}
    if vertex:
        attrs["COLOR_0"] = 1
    rows = [{"material": 0, "attributes": attrs}]
    if mixed:
        rows.append({"material": 0, "attributes": {}})
    colours = {}
    collect_viewport_colours(colours, {
        "meshes": [{"primitives": rows}],
        "materials": [{
            "extras": {"p4kx_index": 0}, "alphaMode": "MASK", "alphaCutoff": cutoff,
            "pbrMetallicRoughness": {"baseColorFactor": [*factor, 1], "metallicFactor": 0},
        }],
    }, tile_tints=tints)
    if 0 not in colours:
        return None
    context = BuildContext(materials, None, alphas, alphas.__contains__)
    graph = build_graph(materials["x0001"], context)
    if broken:
        graph.links[:] = [link for link in graph.links if link.target.socket != "Metallic"]
    return viewport_paint(viewport_material(current), materials["x0001"], context, graph, colours[0])


def test_rgb_mask_uses_the_tinted_image_and_half_strength_overlay():
    images = {"t0001": image((0.5,) * 3), "t0004": image((1.0, 0.0, 0.0))}
    assert paint().average([(0, 0)], images.get) == pytest.approx(tuple(c * 0.75 for c in RED))


@pytest.mark.parametrize("options", [
    {"alpha": None}, {"alpha": "opacity"}, {"alpha": "smoothness"}, {"missing": "t0004"},
    {"current": BLUE}, {"factor": BLUE}, {"cutoff": 0.75}, {"mixed": True},
    {"vertex": True}, {"reads_vertex_colours": True}, {"specular": [0.2] * 3}, {"broken": True},
])
def test_unverified_mask_keeps_its_viewport_swatch(options):
    assert paint(**options) is None
