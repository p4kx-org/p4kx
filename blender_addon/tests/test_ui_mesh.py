# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Static button artwork and opacity from a UIMesh."""

import pytest

from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, parse_materials
from synthetic_materials import description, layer, slot

TINT = (0.023153368, 0.32777813, 0.7912981)
IMAGE = slot("TexSlot1", "diffuse", "t0001")


def buttons(*, alpha="opacity", loadable=None, **changes):
    fields = {
        "gen_mask": ["PULSEGRADIENT"],
        "diffuse": list(TINT),
        "opacity": 0.33,
        "glow": 0.2,
        "alpha_mode": "blend",
        "textures": [IMAGE],
        "parameters": [{"name": "PulseMultiplier", "value": "0.2"}],
    }
    fields.update(changes)
    materials = parse_materials([description("x0001", "UIMesh", **fields)], [])
    context = BuildContext(materials, None, {"t0001": alpha}, loadable)
    return build_graph(materials["x0001"], context)


@pytest.mark.parametrize(("flags", "tint"), [(["PULSEGRADIENT"], TINT), ([], WHITE)])
def test_static_buttons_keep_artwork_and_image_opacity(flags, tint):
    graph = buttons(gen_mask=flags, diffuse=list(tint))
    assert graph.family == "surface"
    assert graph.alpha_mode == "blend"
    assert not graph.warnings
    assert graph.properties["p4kx_param_PulseMultiplier"] == "0.2"
    source = graph.linked("bsdf", "Base Color")
    if tint != WHITE:
        mix = graph.node(source.key)
        assert mix.props["blend_type"] == "MULTIPLY"
        assert mix.inputs["B"] == tint
        source = graph.linked(mix.key, "A")
    assert source.socket == "Color"
    assert graph.node(source.key).texture == "t0001"
    alpha = graph.node(graph.linked("bsdf", "Alpha").key)
    assert alpha.props["operation"] == "MULTIPLY"
    assert alpha.inputs[1] == 0.33
    channel = graph.linked(alpha.key, 0)
    assert channel.key == source.key
    assert channel.socket == "Alpha"
    assert graph.node("bsdf").inputs["Metallic"] == 0.0
    assert graph.linked("bsdf", "Emission Color") is None
    assert "Emission Strength" not in graph.node("bsdf").inputs


@pytest.mark.parametrize(
    "changes",
    [
        {"textures": []},
        {"textures": [slot("TexSlot1", "diffuse", None)]},
        {"textures": [slot("TexSlot1", "diffuse", "t0001", file="$RenderToTexture")]},
        {"textures": [slot("TexSlot9", "diffuse", "t0001")]},
        {"textures": [IMAGE, IMAGE]},
        {
            "textures": [IMAGE, slot("TexSlot9", "other", "t0002")],
            "loadable": lambda texture: texture == "t0001",
        },
        {"loadable": lambda _: False},
        {"alpha": "smoothness"},
        {"alpha_mode": "opaque"},
        {"alpha_test": 0.5},
        {"opacity": 1.0},
        {"opacity": 0.0},
        {"emissive": [1.0] * 3},
        {"specular": [1.0] * 3},
        {"gen_mask": ["PULSEGRADIENT", "EMISSIVE_MAP"]},
        {"palette": "primary"},
        {"layers": [layer("Paint", "x0002")]},
        {"reads_vertex_colours": True},
    ],
)
def test_unknown_ui_inputs_keep_the_fallback_warning(changes):
    graph = buttons(**changes)
    assert graph.family == "unknown"
    assert graph.warnings
