# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks the base paint of opaque palette layers in solid view."""

import pytest

from p4kx_importer.material_graph import build_graph
from p4kx_importer.material_model import WHITE, Palette, PaletteColours, parse_materials
from p4kx_importer.material_surface import BuildContext
from p4kx_importer.viewport_colour import base_coat
from synthetic_materials import description, layer, slot

PAINT = PaletteColours(WHITE, (0.043735,) * 3, 208.0)
ACCENT = PaletteColours((0.2, 0.4, 0.6), (0.035601,) * 3, 204.0)
PALETTE = Palette("p0001", "test", PAINT, ACCENT, PAINT, WHITE)
UNIT = PaletteColours(WHITE, WHITE, 255.0)
NEUTRAL = Palette("p0002", "test", UNIT, UNIT, UNIT, WHITE)
ALBEDO = slot("TexSlot1", "diffuse", "t0001")
REFLECTION = slot("TexSlot6", "specular", "t0002")


def paint(*maps, palette=PALETTE, key="primary", shader="HardSurface", base=WHITE, **fields):
    primary = layer(
        "Primary" if shader == "HardSurface" else "BaseLayer1",
        "x0002", palette=key, tint_colour=[0.5] * 3, uv_tiling=2.0,
    )
    options = dict(layers=[primary], reads_vertex_colours=True, palette="primary")
    options.update(fields)
    parent = description("x0001", shader, **options)
    source = description("x0002", "Layer", diffuse=list(base), specular=list(WHITE), textures=list(maps))
    materials = parse_materials([parent, source], [])
    return materials["x0001"], BuildContext(materials, palette, {})


def test_painted_albedo_uses_the_layer_palette_and_its_dielectric_finish():
    coat = base_coat(*paint(ALBEDO, REFLECTION))
    assert coat.tint == WHITE
    assert coat.diffuse.texture == "t0001"
    assert coat.specular == PAINT.specular
    assert coat.reflection is None
    assert coat.repeat == 2.0


def test_solid_white_paint_without_albedo_stays_white():
    coat = base_coat(*paint(slot("TexSlot7", "detail", "t0003")))
    assert coat.average([(0.25, 0.75)], {}.get) == WHITE


@pytest.mark.parametrize("shader", ["HardSurface", "LayerBlend_V2"])
def test_layer_binding_matches_the_principled_base_before_wear(shader):
    desc, context = paint(REFLECTION, key="secondary", shader=shader, base=(0.25,) * 3)
    coat = base_coat(desc, context)
    graph = build_graph(desc, context)
    assert coat.average([(0.0, 0.0)], {}.get) == graph.node("bsdf").inputs["Base Color"]


@pytest.mark.parametrize("key", ["glass", "decal"])
def test_non_paint_bindings_remain_unresolved(key):
    assert base_coat(*paint(ALBEDO, key=key)) is None


def test_unavailable_palettes_and_declared_but_unavailable_albedo_are_not_guessed():
    assert base_coat(*paint(ALBEDO, palette=None)) is None
    assert base_coat(*paint(slot("TexSlot1", "diffuse", None))) is None


def test_ambiguous_metallic_paint_and_cutouts_are_excluded():
    assert base_coat(*paint(ALBEDO, palette=NEUTRAL)) is None
    assert base_coat(*paint(ALBEDO, alpha_mode="mask")) is None
    assert base_coat(*paint(ALBEDO, textures=[slot("TexSlot7", "mask", "t0003")])) is None


def neutral_primary(*maps, palette=PALETTE, **fields):
    primary = layer("Primary", "x0002", palette="primary", tint_colour=list(WHITE), uv_tiling=0.6)
    options = dict(layers=[primary], reads_vertex_colours=False, gen_mask=["USE_SPECULAR_MAPS"])
    options.update(fields)
    return base_coat(*paint(*maps, palette=palette, **options))


def test_unit_palette_uses_both_images_for_a_single_unmasked_hard_surface():
    coat = neutral_primary(ALBEDO, REFLECTION, palette=NEUTRAL)
    assert coat.tint == coat.specular == WHITE
    assert coat.diffuse.texture == "t0001"
    assert coat.reflection.texture == "t0002"
    assert coat.repeat == 0.6


def test_non_vertex_surface_requires_both_maps_and_a_unit_palette():
    assert neutral_primary(ALBEDO, REFLECTION) is None
    assert neutral_primary(ALBEDO, palette=NEUTRAL) is None
    assert neutral_primary(REFLECTION, palette=NEUTRAL) is None


@pytest.mark.parametrize("options", [
    {"textures": [slot("TexSlot7", "mask", "t0003")]},
    {"textures": [slot("TexSlot1", "diffuse", "t0003")]},
    {"layers": [layer("Primary", "x0002", palette="primary"), layer("Wear", "x0002")]},
    {"layers": [layer("BaseLayer1", "x0002", palette="primary")]},
    {"alpha_mode": "blend"},
    {"gen_mask": []},
    {"reads_vertex_colours": True},
])
def test_other_bindings_do_not_enable_unit_palette_reflections(options):
    assert neutral_primary(ALBEDO, REFLECTION, palette=NEUTRAL, **options) is None
