# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Static Ping material colours, animation inputs and competing surface sources."""

import pytest

from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, parse_materials
from synthetic_materials import description, layer, slot

NOISE = "Textures/defaults/white_noise.tif"
GRADIENT = "Textures/Gradients/black-white.tif"
MAPS = [
    slot("TexSlot1", "diffuse", "t0001", file=NOISE),
    slot("TexSlot3", "other", "t0002", file=GRADIENT),
    slot("TexSlot4", "other", "t0003", file=NOISE),
    slot("TexSlot11", "other", "t0002", file=GRADIENT),
]
BLUE = (0.013702084, 0.10946172, 0.22322798)


def ping(*, controls=None, loadable=None, **changes):
    parameters = {
        "NoiseSpeed0": "0.05",
        "NoiseSpeed1": "0.05",
        "NoiseOctave0": "0.5",
        "NoiseOctave1": "0.6",
        "RimWeight": "0.591398",
        "IntersectionWeight": "0.5",
    }
    parameters.update(controls or {})
    fields = {
        "reads_vertex_colours": False,
        "diffuse": list(BLUE),
        "specular": [0.042311415, 0.3185468, 0.63075727],
        "shininess": 10.0,
        "emissive": list(WHITE),
        "textures": MAPS,
        "parameters": [{"name": k, "value": v} for k, v in parameters.items() if v is not None],
    }
    fields.update(changes)
    materials = parse_materials([description("x0001", "Ping", **fields)], [])
    return build_graph(materials["x0001"], BuildContext(materials, None, {}, loadable))


@pytest.mark.parametrize("colour,glow", [((0.0,) * 3, 0.0), (WHITE, 0.07), (BLUE, 0.0), (BLUE, 0.28)])
def test_ping_keeps_authored_colour_glow_and_shader_controls(colour, glow):
    graph = ping(diffuse=list(colour), glow=glow)
    assert graph.family == "surface" and graph.alpha_mode == "opaque"
    assert graph.properties["p4kx_shader"] == "Ping"
    assert graph.properties["p4kx_param_RimWeight"] == "0.591398"
    assert len(graph.warnings) == 1 and "static" in graph.warnings[0] and "Ping" in graph.warnings[0]
    assert "ShaderNodeTexImage" not in graph.kinds()
    inputs = graph.node("bsdf").inputs
    assert inputs["Base Color"] == colour
    assert inputs["Roughness"] == pytest.approx(1.0 - 10.0 / 255.0)
    assert inputs["Metallic"] == 0.0
    if glow:
        assert inputs["Emission Color"] == WHITE and inputs["Emission Strength"] == glow
    else:
        assert "Emission Strength" not in inputs


def test_ping_uses_declared_slots_even_when_an_animation_input_fails_to_load():
    attempts = []

    def loadable(texture):
        attempts.append(texture)
        return texture != "t0002"

    maps = [*MAPS[1:], dict(MAPS[0], file=r"textures\DEFAULTS\white_noise.tif")]
    graph = ping(textures=maps, loadable=loadable)
    assert "t0002" in attempts
    assert graph.family == "surface" and "ShaderNodeTexImage" not in graph.kinds()
    assert graph.node("bsdf").inputs["Base Color"] == BLUE


@pytest.mark.parametrize(
    "change",
    [
        {"gen_mask": ["VERTCOLORS"]},
        {"reads_vertex_colours": True},
        {"reads_vertex_colours": None},
        {"opacity": 0.99},
        {"alpha_test": 0.1},
        {"alpha_mode": "blend"},
        {"palette": "primary"},
        {"layers": [layer("Primary", "x0002")]},
        {"stencil": {"drawn": True}},
        {"textures": MAPS[:-1]},
        {"textures": [*MAPS[:-1], MAPS[1]]},
        {"textures": [*MAPS, MAPS[0]]},
        {"textures": [*MAPS, slot("TexSlot2", "normal", None)]},
        {"textures": [dict(MAPS[0], file="Textures/ship.tif"), *MAPS[1:]]},
        {"textures": [*MAPS[:-1], dict(MAPS[-1], file=NOISE)]},
        {"textures": [*MAPS[:-1], dict(MAPS[-1], usage="detail")]},
        {"controls": {"NoiseSpeed0": "0.025"}},
        {"controls": {"NoiseSpeed0": "0", "NoiseSpeed1": "0"}},
        {"controls": {"NoiseOctave0": None}},
        {"controls": {"NoiseOctave1": "-0.1"}},
        {"controls": {"IntersectionWeight": "0"}},
        {"controls": {"RimWeight": "NaN"}},
    ],
)
def test_unconfirmed_ping_keeps_the_basic_material_and_warning(change):
    graph = ping(**change)
    assert graph.family == "unknown" and "not known" in graph.warnings[0]
    assert "ShaderNodeTexImage" in graph.kinds()
