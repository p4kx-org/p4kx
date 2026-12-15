# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Static woven surfaces with an independent fibre reflection."""

import pytest

from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, parse_materials
from synthetic_materials import description, layer, slot

DIFFUSE = slot("TexSlot1", "diffuse", "t0001")
NORMAL = slot("TexSlot2", "normal", "t0002")


def cloth(*, reflectance="0.05,0.05,0.05", smoothness="0.5", alpha="smoothness", loadable=None, **changes):
    fields = {
        "gen_mask": ["NORMAL_MAP", "VERTCOLORS"],
        "diffuse": [0.010329825, 0.011612247, 0.011612247],
        "specular": [0.0036765076] * 3,
        "reads_vertex_colours": False,
        "textures": [DIFFUSE, NORMAL],
        "parameters": [
            {"name": "FiberReflectance", "value": reflectance},
            {"name": "FiberSmoothness", "value": smoothness},
        ],
    }
    fields.update(changes)
    materials = parse_materials([description("x0001", "Cloth", **fields)], [])
    context = BuildContext(materials, None, {"t0001": "none", "t0002": alpha}, loadable)
    return build_graph(materials["x0001"], context)


def test_seat_keeps_diffuse_tint_and_ddna_roughness_separate_from_fibres():
    graph = cloth()
    assert graph.family == "surface" and not graph.warnings
    assert graph.properties["p4kx_shader"] == "Cloth"
    assert graph.properties["p4kx_param_FiberSmoothness"] == "0.5"
    assert "ShaderNodeVertexColor" not in graph.kinds()
    bsdf = graph.node("bsdf").inputs
    assert bsdf["Sheen Weight"] == pytest.approx(0.05)
    assert bsdf["Sheen Tint"] == WHITE
    assert bsdf["Sheen Roughness"] == 0.5
    assert bsdf["Metallic"] == 0.0
    base = graph.linked("bsdf", "Base Color")
    assert graph.node(base.key).props["blend_type"] == "MULTIPLY"
    assert graph.node(base.key).inputs["B"] == pytest.approx((0.010329825, 0.011612247, 0.011612247))
    assert graph.node(graph.linked(base.key, "A").key).texture == "t0001"
    normal = graph.linked("bsdf", "Normal")
    image = graph.linked(normal.key, "Color")
    assert graph.node(image.key).texture == "t0002"
    roughness = graph.linked("bsdf", "Roughness")
    assert graph.node(roughness.key).props["operation"] == "SUBTRACT"
    smooth = graph.linked(roughness.key, 1)
    assert smooth.key == image.key and smooth.socket == "Alpha"


def test_plain_normal_keeps_black_padding_and_the_authored_shininess():
    graph = cloth(
        alpha="none", gen_mask=["NORMAL_MAP"], diffuse=[0.0] * 3, shininess=131.0,
        reflectance="0.00091058103,0.00091058103,0.00091058103", smoothness="0.12562799",
    )
    assert graph.family == "surface" and not graph.warnings
    base = graph.linked("bsdf", "Base Color")
    assert graph.node(base.key).inputs["B"] == (0.0, 0.0, 0.0)
    bsdf = graph.node("bsdf").inputs
    assert bsdf["Roughness"] == pytest.approx(1.0 - 131.0 / 255.0)
    assert bsdf["Sheen Roughness"] == pytest.approx(1.0 - 0.12562799)
    assert bsdf["Sheen Weight"] == pytest.approx(0.00091058103)


@pytest.mark.parametrize("rgb", [(0.0, 0.0, 0.0), (0.02, 0.08, 0.04)])
def test_fibre_reflectance_is_applied_once(rgb):
    graph = cloth(reflectance=",".join(map(str, rgb)))
    bsdf = graph.node("bsdf").inputs
    assert bsdf["Sheen Weight"] == max(rgb)
    assert [bsdf["Sheen Weight"] * c for c in bsdf["Sheen Tint"]] == pytest.approx(rgb)


@pytest.mark.parametrize("changes", [
    {"reflectance": "0.1,0.2"}, {"reflectance": "nan,0,0"}, {"reflectance": "1.1,0,0"},
    {"reflectance": "-0.1,0,0"}, {"smoothness": "invalid"}, {"smoothness": "1.2"},
    {"smoothness": "-0.1"}, {"parameters": []}, {"palette": "primary"},
    {"parameters": [
        {"name": "FiberReflectance", "value": "0.05,0.05,0.05"},
        {"name": "FiberSmoothness", "value": "0.5"},
        {"name": "DetailDiffuseScale", "value": "1.0"},
    ]},
    {"layers": [layer("Primary", "x0002")]}, {"reads_vertex_colours": True},
    {"reads_vertex_colours": None}, {"gen_mask": ["NORMAL_MAP", "DETAIL_MAPPING"]},
    {"specular": list(WHITE)}, {"emissive": list(WHITE)}, {"glow": 0.25},
    {"alpha": "opacity"}, {"alpha_mode": "blend"}, {"opacity": 0.5}, {"alpha_test": 0.2},
    {"textures": [NORMAL]}, {"textures": [DIFFUSE, NORMAL, slot("TexSlot3", "other", None)]},
    {"textures": [DIFFUSE, slot("TexSlot6", "normal", "t0002")]},
    {"textures": [slot("TexSlot1", "diffuse", "t0001", file="$RTT"), NORMAL]},
    {"loadable": lambda texture: texture != "t0002"},
    {"textures": [DIFFUSE, NORMAL, slot("TexSlot6", "detail", "t0003")],
     "loadable": lambda texture: texture != "t0003"},
])
def test_unresolved_or_unsupported_cloth_preserves_basic_graph_warning(changes):
    graph = cloth(**changes)
    assert graph.family == "unknown" and graph.warnings
    assert "Sheen Weight" not in graph.node("bsdf").inputs
