# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks the diffuse term of unpainted HardSurface layers."""

import pytest

from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import parse_materials
from synthetic_materials import description, layer, slot

TINT = (0.418,) * 3
PANEL = (0.05, 0.06, 0.07)


def panel_graph(
    *, diffuse=PANEL, tint=TINT, shader="Layer", reflectance=0.04, enabled=True, palette=None, albedo=False
):
    textures = [slot("TexSlot6", "specular", "t0001")] if reflectance is not None else []
    if albedo:
        textures.append(slot("TexSlot1", "diffuse", "t0003"))
    flags = ["MACRO_AO_MAP", "VERTCOLORS"]
    if enabled:
        flags.append("USE_SPECULAR_MAPS")
    paint = layer("Primary", "x0002", palette=palette)
    if tint is not None:
        paint["tint_colour"] = list(tint)
    parent = description(
        "x0001",
        "HardSurface",
        gen_mask=flags,
        layers=[paint],
        textures=[slot("TexSlot1", "diffuse", "t0002")],
    )
    child = description("x0002", shader, diffuse=list(diffuse), textures=textures)
    if reflectance is not None:
        child["specular"] = [reflectance] * 3
    materials = parse_materials([parent, child], [])
    return build_graph(materials["x0001"], BuildContext(materials, None, {}))


def test_a_dark_layer_tints_its_diffuse_before_macro_occlusion():
    graph = panel_graph()
    ao = graph.node(graph.linked("bsdf", "Base Color").key)
    assert ao.props["blend_type"] == "MULTIPLY"
    assert graph.node(graph.linked(ao.key, "B").key).texture == "t0002"
    mix = graph.node(graph.linked(ao.key, "A").key)
    assert mix.inputs["A"] == pytest.approx((0.0209, 0.02508, 0.02926))
    assert graph.linked("bsdf", "Metallic") == graph.linked(mix.key, "Factor")
    assert graph.linked("bsdf", "Specular IOR Level") is not None


@pytest.mark.parametrize("diffuse", [(0.0, 0.0, 0.0), (0.01033,) * 3])
def test_bare_metal_keeps_even_the_dark_texels_of_its_reflection_map(diffuse):
    graph = panel_graph(diffuse=diffuse, tint=(1.0,) * 3, reflectance=1.0)
    ao = graph.node(graph.linked("bsdf", "Base Color").key)
    assert graph.node(graph.linked(ao.key, "A").key).texture == "t0001"
    assert graph.node("bsdf").inputs["Metallic"] == 1.0


@pytest.mark.parametrize("tint", [(1.0,) * 3, TINT])
def test_black_metal_scales_its_only_colour_map_before_macro_occlusion(tint):
    graph = panel_graph(diffuse=(0.0,) * 3, tint=tint, reflectance=0.35, enabled=False)
    ao = graph.node(graph.linked("bsdf", "Base Color").key)
    reflection = graph.node(graph.linked(ao.key, "A").key)
    assert reflection.props["blend_type"] == "MULTIPLY"
    assert graph.node(graph.linked(reflection.key, "A").key).texture == "t0001"
    assert reflection.inputs["B"] == pytest.approx((0.35,) * 3)
    assert graph.node("bsdf").inputs["Metallic"] == 1.0


@pytest.mark.parametrize("fields", [{"albedo": True}, {"palette": "primary"}, {"shader": "Simple"}])
def test_other_bindings_keep_the_texel_dependent_reflection_share(fields):
    graph = panel_graph(diffuse=(0.0,) * 3, tint=(1.0,) * 3, reflectance=1.0, **fields)
    ao = graph.node(graph.linked("bsdf", "Base Color").key)
    mix = graph.node(graph.linked(ao.key, "A").key)
    assert graph.linked("bsdf", "Metallic") == graph.linked(mix.key, "Factor")
    assert graph.linked("bsdf", "Metallic")


def test_a_layer_with_its_own_albedo_keeps_the_texture_tint():
    graph = panel_graph(albedo=True)
    ao = graph.node(graph.linked("bsdf", "Base Color").key)
    mix = graph.node(graph.linked(ao.key, "A").key)
    albedo = graph.node(graph.linked(mix.key, "A").key)
    assert albedo.inputs["B"] == pytest.approx(TINT)
    assert graph.node(graph.linked(albedo.key, "A").key).texture == "t0003"


@pytest.mark.parametrize(
    ("fields", "expected"),
    [
        ({"tint": None}, PANEL),
        ({"diffuse": (0.5,) * 3}, TINT),
        ({"shader": "Simple"}, TINT),
        ({"palette": "primary"}, TINT),
        ({"enabled": False}, TINT),
        ({"reflectance": None}, TINT),
        ({"reflectance": 0.6}, TINT),
    ],
)
def test_other_layers_keep_their_own_tint_or_diffuse(fields, expected):
    graph = panel_graph(**fields)
    ao = graph.node(graph.linked("bsdf", "Base Color").key)
    source = graph.linked(ao.key, "A")
    assert (graph.node(source.key) if source else ao).inputs["A"] == pytest.approx(expected)


@pytest.mark.parametrize(
    ("tint", "expected"),
    [
        ((1.0, 1.0, 1.0), PANEL),
        ((1.0, 0.9, 0.8), (1.0, 0.9, 0.8)),
        (TINT, TINT),
    ],
)
def test_unmapped_dielectric_keeps_its_diffuse_only_for_a_unit_tint(tint, expected):
    parent = description(
        "x0001",
        "HardSurface",
        gen_mask=["VERTCOLORS", "USE_DETAIL_MAPS"],
        layers=[layer("Primary", "x0002", tint_colour=list(tint))],
    )
    child = description(
        "x0002",
        "Layer",
        diffuse=list(PANEL),
        textures=[
            slot("TexSlot2", "normal", "t0001"),
            slot("TexSlot7", "other", "t0002"),
            slot("TexSlot8", "blend", "t0003"),
        ],
    )
    materials = parse_materials([parent, child], [])
    graph = build_graph(materials["x0001"], BuildContext(materials, None, {}))
    assert graph.node("bsdf").inputs["Base Color"] == pytest.approx(expected)
