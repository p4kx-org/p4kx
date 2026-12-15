# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks the coloured reflectance tile of an unpainted metal layer."""

import pytest

from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, Palette, PaletteColours, parse_materials
from synthetic_materials import description, layer, slot

TINT = (0.701102,) * 3
REFLECTION = "t0002"


def materials(
    *, parent="HardSurface", child="Layer", enabled=True, usage="other", name="TexSlot6",
    file="textures/trim_SPEC_COLORED.tif", extra=(),
):
    metal = description(
        "x0002", child, diffuse=[0.03189604] * 3, specular=list(WHITE),
        textures=[
            slot("TexSlot1", "diffuse", "t0001"),
            slot(name, usage, REFLECTION, file=file),
            *extra,
        ],
    )
    flags = ["USE_SPECULAR_MAPS"] if enabled else []
    plain = layer("Primary", "x0002", tint_colour=list(TINT), uv_tiling=2.0)
    painted = dict(plain, palette="primary")
    return parse_materials([
        description("x0001", parent, gen_mask=flags, layers=[plain]),
        description("x0003", parent, gen_mask=flags, layers=[painted]),
        metal,
    ], [])


@pytest.mark.parametrize("suffix", ["SPEC_COLORED", "specular"])
def test_reflectance_supplies_the_metal_colour_and_drives_the_blend(suffix):
    source = materials(file=f"textures/trim_{suffix}.tif")
    graph = build_graph(source["x0001"], BuildContext(source, None, {}))
    mix = graph.node(graph.linked("bsdf", "Base Color").key)
    diffuse = graph.node(graph.linked(mix.key, "A").key)
    assert diffuse.inputs["B"] == pytest.approx(TINT)
    assert graph.node(graph.linked(diffuse.key, "A").key).texture == "t0001"
    colour = graph.linked(mix.key, "B")
    assert graph.node(colour.key).texture == REFLECTION
    mapping = graph.node(graph.linked(colour.key, "Vector").key)
    assert mapping.inputs["Scale"] == (2.0, 2.0, 1.0)
    metallic = graph.linked("bsdf", "Metallic")
    assert metallic == graph.linked(mix.key, "Factor")
    grey = graph.linked(metallic.key, "Value")
    assert graph.linked(grey.key, "Color") == colour
    level = graph.linked("bsdf", "Specular IOR Level")
    assert graph.linked(level.key, 0) == grey


def test_paint_and_shared_layer_keep_their_own_input_roles():
    source = materials()
    paint = PaletteColours((0.2, 0.1, 0.05), (0.04,) * 3, 120.0)
    palette = Palette("p0001", "paint", paint, paint, paint, WHITE)
    context = BuildContext(source, palette, {})
    unpainted = build_graph(source["x0001"], context)
    assert any(node.texture == REFLECTION for node in unpainted.nodes)
    painted = build_graph(source["x0003"], context)
    assert all(node.texture != REFLECTION for node in painted.nodes)
    tint = painted.node(painted.linked("bsdf", "Base Color").key)
    assert tint.inputs["B"] == pytest.approx(tuple(value * 0.03189604 for value in paint.tint))
    assert source["x0002"].slot("specular") is None


@pytest.mark.parametrize("fields", [
    {"name": "TexSlot7"}, {"file": "trim_colored.tif"}, {"file": "$trim_spec_colored.tif"},
    {"enabled": False}, {"child": "Simple"}, {"parent": "LayerBlend"}, {"usage": "wear"},
    {"extra": [slot("TexSlot6", "other", "t0003", file="other_spec_colored.tif")]},
])
def test_unrelated_or_ambiguous_tiles_are_not_reflectance(fields):
    source = materials(**fields)
    graph = build_graph(source["x0001"], BuildContext(source, None, {}))
    assert graph.node("bsdf").inputs["Base Color"] == WHITE


@pytest.mark.parametrize("suffix", ["spec", "specular"])
def test_explicit_reflectance_wins(suffix):
    source = materials(extra=[slot("TexSlot4", "specular", "t0003", file=f"metal_{suffix}.dds")])
    graph = build_graph(source["x0001"], BuildContext(source, None, {}))
    colour = graph.node(graph.linked("bsdf", "Base Color").key)
    assert graph.node(graph.linked(colour.key, "B").key).texture == "t0003"


def test_unavailable_reflectance_keeps_the_existing_fallback():
    source = materials()
    context = BuildContext(source, None, {}, loadable=lambda key: key != REFLECTION)
    assert build_graph(source["x0001"], context).node("bsdf").inputs["Base Color"] == WHITE
