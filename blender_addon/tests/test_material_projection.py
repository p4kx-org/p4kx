# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Projection coverage and reflectance of pulsing buttons and moving warning strips."""

from dataclasses import replace

import pytest

from p4kx_importer.material_emission import StaticEmission
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, parse_materials
from synthetic_materials import description, layer, slot

IMAGE = slot("TexSlot1", "diffuse", "t0001")
SECONDARY = slot("TexSlot9", "other", "t0002")
TINT = (0.23, 0.0, 1.0)


def strip_image(**controls):
    attributes = {
        "TexMod_UOscillatorType": "2",
        "TexMod_UOscillatorRate": "0.5",
        "TexMod_UOscillatorAmplitude": "0.1",
    }
    attributes.update(controls)
    values = [{"name": k, "value": v} for k, v in attributes.items() if v is not None]
    return dict(IMAGE, elements=[{"name": "TexMod", "attributes": values}])


def projection(
    shader, *, controls=None, alpha="opacity", secondary="none", loadable=None, emission=None, **changes
):
    fields = {
        "reads_vertex_colours": False,
        "diffuse": list(TINT),
        "alpha_mode": "blend",
        "opacity": 0.1,
        "glow": 0.2,
    }
    if shader == "UIMesh":
        parameters = {"SpecularIntensity": "0", "PulseSpeed": "0.4", "PulseAlpha": "1", "PulseMultiplier": "5"}
        fields.update(gen_mask=["PULSEGRADIENT"], textures=[SECONDARY, IMAGE], specular=[0.021] * 3)
    else:
        parameters = {
            "FrameBlendAmplitude": "0", "FrameBlendSpeed": "0", "DeformStrength": "0",
            "StaticAlphaTileScale": "1", "Contrast": "1",
        }
        fields.update(
            textures=[strip_image()], specular=[0.0] * 3, emissive=list(WHITE), opacity=0.16, glow=0.3,
        )
    parameters.update(controls or {})
    fields["parameters"] = [{"name": k, "value": v} for k, v in parameters.items() if v is not None]
    fields.update(changes)
    materials = parse_materials([description("x0001", shader, **fields)], [])
    context = BuildContext(materials, None, {"t0001": alpha, "t0002": secondary}, loadable)
    return build_graph(replace(materials["x0001"], emission=emission), context)


@pytest.mark.parametrize(
    ("shader", "two_sided", "glow", "opacity"),
    [("UIMesh", False, 0.2, 0.1), ("VFX_Transparent", True, 0.3, 0.16), ("VFX_Transparent", False, 0.65, 0.16)],
)
def test_projection_disables_reflection_but_keeps_artwork_coverage_and_emission(shader, two_sided, glow, opacity):
    graph = projection(shader, two_sided=two_sided, glow=glow)
    inputs = graph.node("bsdf").inputs
    assert inputs["Specular IOR Level"] == inputs["Metallic"] == 0.0
    assert graph.family == "surface" and graph.alpha_mode == "blend" and graph.two_sided == two_sided
    if shader == "UIMesh":
        assert len(graph.warnings) == 1 and "pulse animation" in graph.warnings[0]
    else:
        assert not graph.warnings
    assert graph.properties["p4kx_shader"] == shader
    mix = graph.node(graph.linked("bsdf", "Base Color").key)
    assert mix.props["blend_type"] == "MULTIPLY" and mix.inputs["B"] == TINT
    colour = graph.linked(mix.key, "A")
    assert colour.socket == "Color" and graph.node(colour.key).texture == "t0001"
    coverage = graph.node(graph.linked("bsdf", "Alpha").key)
    assert coverage.props["operation"] == "MULTIPLY" and coverage.inputs[1] == opacity
    channel = graph.linked(coverage.key, 0)
    assert channel.key == colour.key and channel.socket == "Alpha"
    assert [n.texture for n in graph.nodes if n.texture] == ["t0001"]
    if shader == "UIMesh":
        assert graph.properties["p4kx_param_SpecularIntensity"] == "0"
        assert "Emission Strength" not in inputs
    else:
        assert inputs["Emission Color"] == WHITE and inputs["Emission Strength"] == glow


@pytest.mark.parametrize("repeat", [1.0, 3.0])
def test_strip_moves_the_shared_colour_and_opacity_sample(repeat):
    image_slot = strip_image(TileU=str(repeat), OffsetU="0.25", OffsetV="0.5")
    graph = projection("VFX_Transparent", textures=[image_slot])
    image = next(n for n in graph.nodes if n.texture)
    mapping = graph.node(graph.linked(image.key, "Vector").key)
    assert mapping.inputs["Scale"] == (repeat, 1.0, 1.0)
    assert mapping.inputs["Location"] == (0.25, 0.5, 0.0)
    assert mapping.u_per_second == pytest.approx(repeat * 0.05)
    assert not graph.warnings


@pytest.mark.parametrize(
    "extra",
    [
        {"TexMod_VOscillatorType": "2"}, {"TexMod_RotateType": "1"}, {"TexMod_UOscillatorPhase": "1"},
        {"TexMod_UOscillatorRate": "1e308", "TexMod_UOscillatorAmplitude": "1e308"},
    ],
)
def test_unrepresentable_strip_motion_keeps_static_artwork_and_warning(extra):
    graph = projection("VFX_Transparent", textures=[strip_image(**extra)])
    assert all(n.u_per_second is None for n in graph.nodes)
    assert graph.node("bsdf").inputs["Specular IOR Level"] == 0.0
    assert len(graph.warnings) == 1 and "UV animation" in graph.warnings[0]


@pytest.mark.parametrize("shader", ["UIMesh", "VFX_Transparent"])
@pytest.mark.parametrize(
    "change",
    [
        {"alpha": "none"}, {"alpha_mode": "opaque"}, {"opacity": 1.0}, {"opacity": 0.0},
        {"alpha_test": 0.01}, {"reads_vertex_colours": True}, {"reads_vertex_colours": None},
        {"layers": [layer("Primary", "x0002")]}, {"palette": "primary"}, {"stencil": {}},
        {"emission": StaticEmission("TexSlot1", "diffuse.dds", WHITE, 0.5)},
        {"loadable": lambda texture: texture != "t0001"},
    ],
)
def test_incomplete_or_competing_sources_do_not_override_reflection(shader, change):
    graph = projection(shader, **change)
    assert "Specular IOR Level" not in graph.node("bsdf").inputs


@pytest.mark.parametrize(
    "change",
    [
        {"controls": {"SpecularIntensity": "1"}}, {"controls": {"SpecularIntensity": None}},
        {"controls": {"PulseAlpha": "0"}}, {"controls": {"PulseSpeed": "NaN"}},
        {"controls": {"PulseMultiplier": "-1"}}, {"gen_mask": ["PULSEGRADIENT", "EMISSIVE_MAP"]},
        {"emissive": list(WHITE)}, {"two_sided": True}, {"secondary": "opacity"},
        {"textures": [IMAGE, dict(SECONDARY, file="$RenderToTexture")]},
        {"textures": [IMAGE, dict(SECONDARY, usage="mask")]}, {"textures": [IMAGE, SECONDARY, SECONDARY]},
        {"textures": [dict(IMAGE, file=""), SECONDARY]}, {"loadable": lambda texture: texture != "t0002"},
    ],
)
def test_only_the_nonreflecting_pulse_profile_uses_the_static_projection(change):
    graph = projection("UIMesh", **change)
    assert graph.family == "unknown" and "Specular IOR Level" not in graph.node("bsdf").inputs


def test_single_image_buttons_with_reflection_keep_their_picture_and_finish():
    graph = projection("UIMesh", textures=[IMAGE], controls={"SpecularIntensity": "1"})
    assert graph.family == "surface" and not graph.warnings
    assert "Specular IOR Level" not in graph.node("bsdf").inputs


@pytest.mark.parametrize(
    "change",
    [
        {"gen_mask": ["FLOW_MAP"]}, {"specular": [0.01] * 3}, {"emissive": [0.0] * 3}, {"glow": 0.0},
        {"textures": [IMAGE]}, {"textures": [strip_image(), SECONDARY]},
        {"textures": [strip_image(TexMod_UOscillatorType="1")]},
        {"textures": [strip_image(TexMod_UOscillatorRate="0")]},
        {"textures": [strip_image(TexMod_UOscillatorAmplitude=None)]},
        {"controls": {"FrameBlendSpeed": "1"}}, {"controls": {"FrameBlendAmplitude": "0.2"}},
        {"controls": {"DeformStrength": "1"}}, {"controls": {"StaticAlphaTileScale": "2"}},
        {"controls": {"Contrast": None}},
    ],
)
def test_other_transparent_effects_keep_their_own_finish(change):
    graph = projection("VFX_Transparent", **change)
    assert graph.family == "unknown" and "Specular IOR Level" not in graph.node("bsdf").inputs
