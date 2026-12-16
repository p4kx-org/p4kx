# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks an opaque macro image that supplies all colour on unlayered metal."""

import pytest

from p4kx_importer.glb_material_slots import ViewportFactor
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, parse_materials
from p4kx_importer.viewport_paint import viewport_paint
from synthetic_materials import description, layer, slot
from test_viewport_colour import BLUE, viewport_material


def panel(*, alpha="none", loadable=None, detail=False, **options):
    fields = {
        "gen_mask": ["MACRO_AO_MAP", "WEAR_LAYER"] + (["USE_DETAIL_MAPS"] if detail else []),
        "diffuse": list(WHITE),
        "specular": list(WHITE),
        "reads_vertex_colours": False,
        "textures": [slot("TexSlot1", "diffuse", "t0001")],
    }
    materials = parse_materials([description("x0001", "HardSurface", **(fields | options))], [])
    return materials["x0001"], BuildContext(materials, None, {"t0001": alpha}, loadable)


@pytest.mark.parametrize("detail", [False, True])
def test_macro_supplies_the_shader_and_enables_the_packaged_solid_colour(detail):
    desc, context = panel(detail=detail)
    graph = build_graph(desc, context)
    source = graph.linked("bsdf", "Base Color")
    assert source and source.socket == "Color" and graph.node(source.key).texture == "t0001"
    assert graph.node("bsdf").inputs["Metallic"] == 1.0
    assert graph.node("bsdf").inputs["Roughness"] == 0.5
    mat = viewport_material(WHITE)
    factor = ViewportFactor(WHITE, "opaque", 1.0, solid_colour=BLUE)
    assert viewport_paint(mat, desc, context, graph, factor) is None
    assert mat.diffuse_color == (*BLUE, 1.0)


@pytest.mark.parametrize("options", [
    {"gen_mask": []}, {"gen_mask": ["MACRO_AO_MAP", "STENCIL_MAP"]},
    {"alpha": "opacity"}, {"alpha_mode": "mask", "alpha_test": 0.5},
    {"layers": [layer("Missing", "x0002")]}, {"reads_vertex_colours": True},
    {"palette": "primary"}, {"diffuse": list(BLUE)},
    {"textures": [slot("TexSlot1", "diffuse", "t0001", file="panel_atlas.dds")]},
    {"parameters": [{"name": "MacroTiling", "value": "4"}]},
    {"specular": [0.8, 0.9, 1.0]}, {"loadable": lambda _: False},
    {"textures": [slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot6", "specular", "t0002")],
     "loadable": lambda texture: texture == "t0001"},
])
def test_other_surfaces_preserve_the_constant_reflection(options):
    graph = build_graph(*panel(**options))
    assert not graph.linked("bsdf", "Base Color")
    assert graph.node("bsdf").inputs["Base Color"] == tuple(options.get("specular", WHITE))
