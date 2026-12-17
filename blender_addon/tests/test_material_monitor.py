# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Static signal fallback for dense glass monitors without any picture source."""

from dataclasses import replace
from types import SimpleNamespace

import pytest

from p4kx_importer.glb_material_slots import ViewportFactor
from p4kx_importer.material_emission import StaticEmission
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import BLACK, WHITE, parse_materials
from p4kx_importer.viewport_paint import viewport_paint
from synthetic_materials import description, layer, slot


def monitor(controls=None, **changes):
    parameters = {
        "ResolutionX": "512",
        "ResolutionY": "512",
        "GrainAmount": "0.1",
        "PixelVisibility": "0.5",
        "ViewAngle": "155",
    }
    parameters.update(controls or {})
    fields = {
        "name": "RTT_Screen",
        "surface_type": "glass_dense",
        "specular": list(BLACK),
        "shininess": 17,
        "reads_vertex_colours": False,
        "parameters": [{"name": k, "value": v} for k, v in parameters.items() if v is not None],
    }
    fields.update(changes)
    materials = parse_materials([description("x0001", "Monitor", **fields)], [])
    return materials["x0001"], BuildContext(materials, None, {})


def test_runtime_monitor_keeps_the_glass_surface_and_warns_about_the_static_signal():
    desc, context = monitor()
    graph = build_graph(desc, context)
    assert graph.family == "surface" and graph.alpha_mode == "opaque"
    assert graph.properties["p4kx_shader"] == "Monitor"
    assert graph.properties["p4kx_param_ResolutionY"] == "512"
    assert len(graph.warnings) == 1 and "switched-off" in graph.warnings[0]
    assert "RTT_Screen" in graph.warnings[0]
    assert desc.diffuse == WHITE
    assert graph.node("bsdf").kind == "ShaderNodeBsdfPrincipled"
    inputs = graph.node("bsdf").inputs
    assert inputs["Base Color"] == BLACK and inputs["Metallic"] == 0.0
    assert inputs["Roughness"] == pytest.approx(1.0 - 17.0 / 255.0)
    assert "Emission Strength" not in inputs
    assert graph.linked("output", "Surface").key == "bsdf"


def test_monitor_dimensions_and_shininess_can_vary():
    desc, context = monitor({"ResolutionX": "1024.0", "ResolutionY": "256", "Contrast": "2"}, shininess=90)
    inputs = build_graph(desc, context).node("bsdf").inputs
    assert inputs["Base Color"] == BLACK
    assert inputs["Roughness"] == pytest.approx(1.0 - 90.0 / 255.0)


@pytest.mark.parametrize(
    "change",
    [
        {"name": "Screen"},
        {"surface_type": "glass_thin"},
        {"gen_mask": ["PIXELIZE"]},
        {"reads_vertex_colours": True},
        {"reads_vertex_colours": None},
        {"two_sided": True},
        {"no_draw": True},
        {"opacity": 0.95},
        {"alpha_test": 0.01},
        {"alpha_mode": "blend"},
        {"palette": "secondary"},
        {"layers": [layer("Primary", "x0002")]},
        {"stencil": {"drawn": True}},
        {"glow": 0.1},
        {"diffuse": [0.8] * 3},
        {"specular": [0.01] * 3},
        {"emissive": [0.1] * 3},
        {"textures": [slot("TexSlot9", "other", None, file="$RenderToTexture")]},
        {"controls": {"BackColour": "0.5,0.3,0.1"}},
        {"controls": {"BackColour": "invalid"}},
        {"controls": {"ResolutionX": None}},
        {"controls": {"ResolutionX": "0"}},
        {"controls": {"ResolutionY": "256.25"}},
        {"controls": {"ResolutionY": "inf"}},
        {"controls": {"GrainAmount": "NaN"}},
        {"controls": {"PixelVisibility": "0"}},
        {"controls": {"ViewAngle": "-1"}},
    ],
)
def test_other_monitor_inputs_keep_their_own_rendering(change):
    desc, context = monitor(**change)
    graph = build_graph(desc, context)
    assert graph.family == "unknown"
    assert not any("switched-off" in warning for warning in graph.warnings)


def test_signal_fallback_does_not_replace_a_picture_even_if_it_failed_to_load():
    desc, context = monitor(textures=[slot("TexSlot1", "diffuse", "t0001")])
    picture = build_graph(desc, context)
    assert picture.linked("bsdf", "Base Color") and not picture.warnings
    missing = build_graph(desc, replace(context, loadable=lambda _: False))
    assert missing.family == "unknown" and "not known" in missing.warnings[0]
    desc, context = monitor()
    emission = StaticEmission("TexSlot9", "lit.tif", WHITE, 1.0)
    assert build_graph(replace(desc, emission=emission), context).family == "unknown"
    assert build_graph(replace(desc, shader="DisplayScreen"), context).family == "unknown"


def test_only_unchanged_white_monitor_slots_follow_the_signal_in_solid_view():
    desc, context = monitor()
    graph = build_graph(desc, context)
    rna = SimpleNamespace(properties={"diffuse_color": SimpleNamespace(default_array=(0.8, 0.8, 0.8, 1.0))})
    material = SimpleNamespace(bl_rna=rna, diffuse_color=(*WHITE, 1.0))
    factor = ViewportFactor(WHITE, "opaque", 1.0)
    viewport_paint(material, desc, context, graph, factor)
    assert material.diffuse_color == (*BLACK, 1.0)
    material.diffuse_color = custom = (0.25, 0.5, 0.75, 1.0)
    viewport_paint(material, desc, context, graph, factor)
    assert material.diffuse_color == custom
