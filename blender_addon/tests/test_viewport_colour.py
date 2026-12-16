# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks solid-view colour sampling at the mesh's primary UVs."""

from dataclasses import replace
from types import SimpleNamespace

import pytest

from p4kx_importer.image_pixels import minimum_alpha
from p4kx_importer.glb_material_slots import ViewportFactor, collect_viewport_colours
from p4kx_importer.graph_spec import GraphBuilder
from p4kx_importer.material_graph import build_graph
from p4kx_importer.material_model import BLACK, WHITE, Palette, PaletteColours, parse_materials
from p4kx_importer.material_surface import BuildContext
from p4kx_importer.viewport_colour import base_coat, masked_primary
from p4kx_importer.viewport_paint import viewport_paint
from p4kx_importer.viewport_samples import BaseCoat, VertexWear, fill_viewport_colours
from synthetic_materials import description, layer, slot

BLUE = (0.01, 0.02, 0.4)
RED = (0.6, 0.04, 0.05)


def coat(*, diffuse=WHITE, tint=WHITE, albedo=True, reflection=True, flags=(), **fields):
    textures = []
    if albedo:
        textures.append(slot("TexSlot1", "diffuse", "t0001"))
    if reflection:
        textures.append(slot("TexSlot6", "specular", "t0002"))
    parent = description(
        "x0001", "HardSurface",
        layers=[layer("Primary", "x0002", tint_colour=list(tint)), layer("Wear", "x0003")],
        gen_mask=["USE_SPECULAR_MAPS", "WEAR_LAYER", *flags], **fields,
    )
    child = description(
        "x0002", "Layer", diffuse=list(diffuse), textures=textures,
        specular=list(WHITE) if reflection else [0.04] * 3,
    )
    materials = parse_materials([parent, child, description("x0003", "Layer")], [])
    return base_coat(materials["x0001"], BuildContext(materials, None, {}))


class Pixels(list):
    reads = 0

    def foreach_get(self, target):
        self.reads += 1
        for index, value in enumerate(self):
            target[index] = value


def image(*colours, encoding="Non-Color", floating=False):
    return SimpleNamespace(
        size=(len(colours), 1), pixels=Pixels(channel for rgb in colours for channel in (*rgb, 1.0)),
        is_float=floating, colorspace_settings=SimpleNamespace(name=encoding),
    )


def test_mask_coverage_reads_only_decoded_alpha():
    source = image((0.0, 0.1, 0.0), (0.25, 0.2, 0.3))
    assert minimum_alpha(source) == 1.0
    source.pixels[-1] = 0.5
    assert minimum_alpha(source) == 0.5
    source.pixels.pop()
    assert minimum_alpha(source) is None
    assert source.pixels.reads == 2


@pytest.mark.parametrize(
    ("encoding", "floating", "linear"),
    [("sRGB", False, 0.21404114), ("sRGB", True, 0.5), ("Linear Rec.709", False, 0.5)],
)
def test_byte_srgb_is_decoded_once_and_float_pixels_are_already_linear(encoding, floating, linear):
    source = image((0.5,) * 3, encoding=encoding, floating=floating)
    surface = coat(reflection=False)
    assert surface.average([(0.1, 0.5)] * 8, {"t0001": source}.get) == pytest.approx((linear,) * 3)
    assert source.pixels.reads == 1


def test_a_parent_palette_does_not_replace_an_unpainted_primary_layer():
    assert coat(palette="primary", albedo=False, diffuse=BLUE).tint == BLUE



def test_reflection_uses_the_same_uv_as_albedo_before_averaging():
    images = {"t0001": image(RED, BLUE), "t0002": image((0.01,) * 3, (0.6,) * 3)}
    surface = coat()
    assert surface.average([(0.2, 0.5)], images.get) == pytest.approx(RED)
    assert surface.average([(0.7, 0.5)], images.get) == pytest.approx((0.6,) * 3)
    assert surface.average([(-0.3, 0.5)], images.get) == pytest.approx((0.6,) * 3)
    assert surface.average([(0.2, 0.5)], {"t0001": image(RED)}.get) is None
    assert surface.average([(0.2, 0.5), (0.7, 0.5)], images.get) == pytest.approx((0.6, 0.32, 0.325))


def test_only_covered_texels_supply_the_cutout_base_coat():
    surface = replace(coat(reflection=False), cutoff=0.25)
    source = image(RED, BLUE)
    source.pixels[3], source.pixels[7] = 0.1, 0.25
    assert surface.average([(0.1, 0), (0.6, 0)], {"t0001": source}.get) == pytest.approx(BLUE)
    assert surface.average([(0.1, 0)], {"t0001": source}.get) is None


def viewport_material(current=None):
    default = (0.8, 0.8, 0.8, 1.0)
    rna = SimpleNamespace(properties={"diffuse_color": SimpleNamespace(default_array=default)})
    return SimpleNamespace(bl_rna=rna, diffuse_color=(*current, 1.0) if current else default)


def grille(*, current=WHITE, cutoff=0.25, alpha="opacity", loadable=None, **fields):
    desc = description(
        "x0001", "Illum", diffuse=list(BLACK), specular=list(WHITE),
        reads_vertex_colours=False, alpha_mode="mask", alpha_test=cutoff,
        gen_mask=["SPECULAR_MAP", "VERTCOLORS", "PARALLAX_OCCLUSION_MAPPING"],
        textures=[slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot4", "specular", "t0002")],
    )
    desc.update(fields)
    materials = parse_materials([desc], [])
    ctx = BuildContext(materials, None, {"t0001": alpha, "t0002": "none"}, loadable)
    graph = build_graph(materials["x0001"], ctx)
    factors = {}
    collect_viewport_colours(factors, {
        "materials": [{
            "extras": {"p4kx_index": 0}, "alphaMode": "MASK", "alphaCutoff": cutoff,
            "pbrMetallicRoughness": {"baseColorFactor": [1.0] * 4},
        }],
        "meshes": [{"primitives": [{"material": 0, "attributes": {"TEXCOORD_0": 0}}]}],
    })
    assert 0 in factors
    material = viewport_material(current)
    paint = viewport_paint(material, materials["x0001"], ctx, graph, factors[0])
    assert material.diffuse_color == (*current, 1.0)
    return paint


@pytest.mark.parametrize("cutoff", [0.25, 0.2])
def test_white_metal_grille_uses_reflection_only_where_the_illum_shader_is_visible(cutoff):
    paint = grille(cutoff=cutoff)
    assert paint is not None
    mask = image(WHITE, WHITE, WHITE)
    mask.pixels[3], mask.pixels[7] = 0.0, cutoff
    lookup = {"t0001": mask, "t0002": image(WHITE, WHITE, (0.6,) * 3)}.get
    assert paint.average([(0.1, 0), (0.5, 0), (0.9, 0)], lookup) == pytest.approx((0.6,) * 3)
    assert paint.average([(0.1, 0), (0.5, 0)], lookup) is None


@pytest.mark.parametrize("fields", [
    {"current": RED},
    {"alpha": "smoothness"},
    {"alpha_test": 0.5},
    {"shader": "HardSurface"},
    {"reads_vertex_colours": True},
    {"gen_mask": ["SPECULAR_MAP", "DECAL"]},
    {"gen_mask": []},
    {"palette": "primary"},
    {"diffuse": list(RED)},
    {"specular": list(BLUE)},
    {"emissive": list(RED), "glow": 1.0},
    {"layers": [layer("Primary", "x0002")]},
    {"opacity": 0.2},
    {"loadable": lambda key: key != "t0001"},
    {"loadable": lambda key: key != "t0002"},
    {"textures": [
        slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot4", "specular", "t0002"),
        slot("TexSlot7", "mask", "t0003"),
    ]},
])
def test_metal_cutout_requires_unmodified_paint_and_matching_map_coverage(fields):
    assert grille(**fields) is None


@pytest.mark.parametrize(("binding", "parameter", "flags", "overlay"), [
    ("secondary", None, [], True),
    ("secondary", "0.44", [], False),
    ("secondary", "0.44", ["USE_DETAIL_MAPS"], True),
    (None, "0.44", [], True),
])
def test_unbound_paint_samples_only_the_detail_enabled_in_the_graph(binding, parameter, flags, overlay):
    paint = description(
        "x0001", "HardSurface", reads_vertex_colours=True,
        layers=[layer("Primary", "x0002", palette=binding), layer("Wear", "x0003")],
        layer_shares=[1.0, 0.0], gen_mask=["VERTCOLORS", "WEAR_LAYER", *flags],
        parameters=[{"name": "WearBlendBase", "value": "0"}],
    )
    primary = description(
        "x0002", "Layer", textures=[DIFFUSE, DETAIL],
        parameters=[{"name": "DetailDiffuse", "value": parameter}] if parameter is not None else [],
    )
    materials = parse_materials([paint, primary, description("x0003", "Layer")], [])
    desc = materials["x0001"]
    context = BuildContext(materials, None, {"t0001": "none"})
    graph = build_graph(desc, context)
    blend = graph.linked("bsdf", "Base Color")
    base = graph.node(graph.linked(blend.key, "Colour A").key)
    assert (base.props.get("blend_type") == "OVERLAY") is overlay
    surface = viewport_paint(viewport_material(WHITE), desc, context, graph, ViewportFactor(WHITE, "opaque", 1.0))
    assert isinstance(surface, BaseCoat)
    samples = {"t0001": image(RED)}
    if overlay:
        assert surface.average([(0, 0)], samples.get) is None
        samples["t0002"] = image((0.25, 0.0, 0.0))
    assert surface.average([(0, 0)], samples.get) == pytest.approx((0.5, 0.03, 0.0375) if overlay else RED)
    if binding:
        assert base_coat(replace(desc, layer_shares=(0.9, 0.1)), context) is None


def test_wear_tint_is_verified_against_both_layer_shares():
    parent = description(
        "x0001", "HardSurface", alpha_mode="mask", alpha_test=1.0, reads_vertex_colours=True,
        layers=[layer("Primary", "x0002", tint_colour=list(RED)), layer("Wear", "x0003", tint_colour=list(BLUE))],
        layer_shares=[0.9, 0.1], gen_mask=["VERTCOLORS", "WEAR_LAYER"],
    )
    primary = description("x0002", "Layer", textures=[slot("TexSlot1", "diffuse", "t0001")])
    materials = parse_materials([parent, primary, description("x0003", "Layer")], [])
    desc = materials["x0001"]
    context = BuildContext(materials, None, {"t0001": "none"})
    spec = build_graph(desc, context)
    factor = tuple(r * 0.9 + b * 0.1 for r, b in zip(RED, BLUE))
    assert masked_primary(desc, context, spec, factor)
    assert not masked_primary(desc, context, spec, RED)


def test_a_specular_only_panel_keeps_the_dark_diffuse():
    surface = coat(diffuse=BLUE, albedo=False)
    assert surface.average([(0.5, 0.5)], {"t0002": image((0.01,) * 3)}.get) == pytest.approx(BLUE)


def test_tint_and_uv_transform_apply_to_the_mapped_base():
    surface = coat(reflection=False, tint=(1.0, 0.5, 0.25))
    surface = replace(surface, diffuse=replace(surface.diffuse, tiling=(2.0, 1.0), offset=(0.2, 0.0)))
    colour = surface.average([(0.2, 0.5)], {"t0001": image(BLUE, RED)}.get)
    assert colour == pytest.approx((0.6, 0.02, 0.0125))


@pytest.mark.parametrize(("alpha", "allowed"), [("none", True), ("opacity", False), ("smoothness", False)])
def test_masked_paint_requires_an_exact_primary_tint_and_full_coverage(alpha, allowed):
    paint = description(
        "x0001", "HardSurface", alpha_mode="mask", alpha_test=1.0, reads_vertex_colours=True,
        layers=[layer("Primary", "x0002", tint_colour=list(BLUE)), layer("Wear", "x0003")],
        layer_shares=[1.0, 0.0], gen_mask=["VERTCOLORS", "WEAR_LAYER"],
    )
    primary = description("x0002", "Layer", textures=[slot("TexSlot1", "diffuse", "t0001")])
    materials = parse_materials([paint, primary, description("x0003", "Layer")], [])
    desc = materials["x0001"]
    context = BuildContext(materials, None, {"t0001": alpha})
    spec = build_graph(desc, context)
    assert masked_primary(desc, context, spec, BLUE) is allowed
    assert not masked_primary(desc, context, spec, RED)
    assert not masked_primary(replace(desc, layer_shares=(0.9, 0.1)), context, spec, BLUE)
    assert not masked_primary(replace(desc, opacity=0.4), context, spec, BLUE)
    assert not masked_primary(replace(desc, stated_vertex_colours=False), context, spec, BLUE)


def test_macro_occlusion_multiplies_each_primary_sample_before_averaging():
    images = {"t0001": image(RED, BLUE), "t0003": image(WHITE, (0.5,) * 3)}
    diffuse = [slot("TexSlot1", "diffuse", "t0003")]
    options = dict(textures=diffuse, reflection=False, flags=["MACRO_AO_MAP"])
    surface = coat(layer_shares=[1.0, 0.0], **options)
    uvs = [(0.25, 0.5), (0.75, 0.5)]
    expected = tuple((a + b * 0.5) / 2 for a, b in zip(RED, BLUE))
    assert surface.average(uvs, images.get) == pytest.approx(expected)
    assert surface.average(uvs, {"t0001": images["t0001"]}.get) is None
    assert coat(layer_shares=[0.6, 0.4], **options) is None
    assert coat(layer_shares=[1.0, 0.0], textures=diffuse) is None


HULL = PaletteColours((0.47,) * 3, (0.57,) * 3, 255.0)
DIFFUSE = slot("TexSlot1", "diffuse", "t0001")
WEAR = layer("Wear", "x0003")
DETAIL = slot("TexSlot7", "detail", "t0002")


def hull_paint(
    *, factor=HULL.specular, primary=HULL, binding="primary", child=(), alpha="none",
    loadable=None, current=None, base=WHITE, wear_maps=None, child_params=(), secondary=HULL,
    check_graph=None, wear_diffuse=WHITE, wear_alpha="none", **fields,
):
    parent = description(
        "x0001", "HardSurface", reads_vertex_colours=True,
        layers=[layer("Primary", "x0002", palette=binding), WEAR], layer_shares=[1.0, 0.0],
        gen_mask=["MACRO_AO_MAP", "WEAR_LAYER", "USE_UV2_FOR_MACRO_MAPS", "MACRO_NORMAL_MAP"],
        parameters=[{"name": "WearBlendBase", "value": "0"}, {"name": "MacroTiling", "value": "2"}],
        textures=[DIFFUSE, slot("TexSlot3", "normal", "t0003")],
    )
    parent.update(fields)
    if wear_maps is None:
        wear_maps = [slot("TexSlot1", "diffuse", "t0004")]
    materials = parse_materials([
        parent, description("x0002", "Layer", diffuse=list(base), textures=list(child),
                            parameters=list(child_params)),
        description("x0003", "Layer", textures=wear_maps, diffuse=list(wear_diffuse)),
    ], [])
    desc = materials["x0001"]
    palette = Palette("p0001", "test", primary, secondary, HULL, WHITE)
    context = BuildContext(materials, palette, {"t0001": alpha, "t0004": wear_alpha}, loadable)
    spec = build_graph(desc, context)
    material = viewport_material(current)
    paint = viewport_paint(material, desc, context, spec, ViewportFactor(factor, "opaque", 1.0))
    assert spec == build_graph(desc, context)
    if check_graph:
        check_graph(spec)
    return material, paint


@pytest.mark.parametrize(("flags", "available", "expected"), [
    ([], True, RED),
    (["USE_DETAIL_MAPS"], True, (0.5, 0.03, 0.0375)),
    (["USE_DETAIL_MAPS"], False, RED),
])
def test_dielectric_palette_samples_only_active_detail(flags, available, expected):
    def check_graph(graph):
        blend = graph.linked("bsdf", "Base Color")
        base = graph.node(graph.linked(blend.key, "Colour A").key)
        assert (base.props.get("blend_type") == "OVERLAY") is (bool(flags) and available)

    _, surface = hull_paint(
        current=WHITE, factor=WHITE, primary=PaletteColours(RED, (0.04,) * 3, 190.0),
        child=[DIFFUSE, DETAIL], child_params=[{"name": "DetailDiffuse", "value": "0.44"}],
        textures=[], gen_mask=["VERTCOLORS", "WEAR_LAYER", *flags],
        wear_maps=[], check_graph=check_graph, loadable=lambda key: available or key != "t0002",
    )
    assert isinstance(surface, BaseCoat)
    samples = {"t0001": image(WHITE), "t0002": image((0.25, 0.0, 0.0))}
    assert surface.average([(0, 0)], samples.get) == pytest.approx(expected)


@pytest.mark.parametrize("binding", ["primary", "secondary", "tertiary"])
def test_flat_metallic_paint_samples_only_the_parent_macro_when_wear_is_disabled(binding):
    child = [DETAIL, slot("TexSlot8", "blend", "t0005"), slot("TexSlot2", "normal", "t0006")]
    primary = HULL if binding == "primary" else PaletteColours(RED, (0.04,) * 3, 190.0)
    material, paint = hull_paint(binding=binding, primary=primary, child=child)
    assert material.diffuse_color == (*HULL.specular, 1.0)
    assert paint is not None
    samples = {"t0001": image(RED, BLUE)}
    expected = tuple(a * b for a, b in zip(BLUE, HULL.specular))
    assert paint.average([(0.3, 0.5)], samples.get) == pytest.approx(expected)
    assert paint.average([(0.3, 0.5)], {}.get) is None


def test_single_dielectric_primary_uses_the_matching_tint_and_preserves_a_user_swatch():
    primary = PaletteColours(RED, (0.04,) * 3, 190.0)
    options = dict(
        primary=primary, factor=RED, layers=[layer("Primary", "x0002", palette="primary")],
        layer_shares=[1.0], gen_mask=["MACRO_AO_MAP"],
    )
    _, paint = hull_paint(**options)
    assert paint is not None
    shaded = paint.average([(0, 0)], {"t0001": image((0.5,) * 3)}.get)
    assert shaded == pytest.approx(tuple(c / 2 for c in RED))
    material, paint = hull_paint(**options, current=BLUE)
    assert paint is None
    assert material.diffuse_color == (*BLUE, 1.0)


@pytest.mark.parametrize("options", [
    {"factor": BLUE},
    {"binding": "glass"},
    {"reads_vertex_colours": False},
    {"layers": [layer("Primary", "x0002", palette="primary"), layer("Wear", "x0009")]},
    {"layer_shares": [0.8, 0.2]},
    {"parameters": []},
    {"parameters": [{"name": "WearBlendBase", "value": "0.5"}]},
    {"gen_mask": ["MACRO_AO_MAP", "WEAR_LAYER", "STENCIL_MAP"]},
    {"alpha": "opacity"},
    {"alpha": "smoothness"},
    {"alpha_test": 0.2},
    {"opacity": 0.6},
    {"loadable": lambda key: key != "t0001"},
    {"textures": [dict(DIFFUSE, file="paint_ATLAS_diff.tif")]},
    {"textures": [DIFFUSE, slot("TexSlot7", "mask", "t0005")]},
    {"textures": [DIFFUSE, slot("TexSlot6", "specular", "t0005")]},
    {"child": [slot("TexSlot1", "diffuse", "t0002")]},
    {"child": [slot("TexSlot6", "specular", "t0002")]},
    {"child": [DETAIL], "primary": PaletteColours(RED, (0.04,) * 3, 190.0), "factor": RED},
])
def test_macro_paint_needs_a_matching_constant_primary_and_one_unambiguous_colour_image(options):
    _, paint = hull_paint(**options)
    assert paint is None


def tiled_paint(**fields):
    options = dict(
        primary=PaletteColours(RED, (0.04,) * 3, 163.0), factor=RED, palette="primary",
        layers=[layer("Primary", "x0002", palette="primary"), dict(WEAR, palette="primary")],
        gen_mask=["VERTCOLORS", "WEAR_LAYER"], textures=[],
        child=[DIFFUSE, slot("TexSlot2", "normal", "t0002"), slot("TexSlot7", "other", "t0003"),
               slot("TexSlot8", "blend", "t0005")],
    )
    options.update(fields)
    return hull_paint(**options)


@pytest.mark.parametrize(("encoding", "linear"), [("sRGB", 0.21404114), ("Linear Rec.709", 0.5)])
def test_dielectric_palette_samples_the_primary_tile_once_with_wear_disabled(encoding, linear):
    material, paint = tiled_paint()
    assert material.diffuse_color == (*RED, 1.0)
    assert paint is not None
    samples = {"t0001": image((0.5,) * 3, encoding=encoding)}
    assert paint.average([(0, 0)], samples.get) == pytest.approx(tuple(c * linear for c in RED))
    assert paint.average([(0, 0)], {}.get) is None
    custom, paint = tiled_paint(current=BLUE)
    assert paint is None
    assert custom.diffuse_color == (*BLUE, 1.0)


def test_tiled_palette_keeps_neutral_reflections_within_float32_tolerance():
    neutral = PaletteColours(RED, (0.0625, 0.0625, 0.0625 + 2**-23), 163.0)
    _, paint = tiled_paint(primary=neutral)
    assert paint is not None


@pytest.mark.parametrize("options", [
    {"factor": BLUE},
    {"primary": HULL, "factor": HULL.tint},
    {"primary": PaletteColours(RED, (0.02, 0.03, 0.04), 163.0)},
    {"base": (0.5,) * 3, "factor": tuple(c / 2 for c in RED)},
    {"reads_vertex_colours": False},
    {"layers": [layer("Primary", "x0002", palette="primary"), dict(WEAR, palette="secondary")]},
    {"layer_shares": [0.8, 0.2]},
    {"gen_mask": ["VERTCOLORS"]},
    {"parameters": []},
    {"parameters": [{"name": "WearBlendBase", "value": "0.5"}]},
    {"textures": [slot("TexSlot3", "normal", "t0002")]},
    {"alpha": "opacity"},
    {"alpha_test": 0.5},
    {"loadable": lambda key: key != "t0001"},
    {"child": [dict(DIFFUSE, file="paint/Atlas/trim_diff.tif")]},
    {"child": [DIFFUSE, slot("TexSlot1", "diffuse", "t0002")]},
    {"child": [DIFFUSE, slot("TexSlot6", "specular", "t0002")]},
    {"child": [DIFFUSE, DETAIL]},
])
def test_tiled_palette_requires_one_opaque_image_and_a_matching_dielectric_primary(options):
    _, paint = tiled_paint(**options)
    assert paint is None


PANEL_AUX = slot("TexSlot8", "other", "t0003")


def panel_paint(**fields):
    options = dict(
        layers=[layer("Primary", "x0002", palette="primary", uv_tiling=2.0), WEAR],
        gen_mask=["VERTCOLORS", "WEAR_LAYER", "USE_DAMAGE_MAP"],
        child=[DIFFUSE, DETAIL, PANEL_AUX], wear_maps=[DIFFUSE, PANEL_AUX],
    )
    options.update(fields)
    return tiled_paint(**options)


RED_COAT = PaletteColours((0.36, 0.04, 0.04), (0.42, 0.03, 0.03), 170.0)
RED_METAL = PaletteColours((0.12, 0.01, 0.02), (0.29, 0.04, 0.02), 170.0)
PANEL_NORMAL = slot("TexSlot2", "normal", "t0005")
WEAR_SPECULAR = slot("TexSlot6", "specular", "t0006")
PARALLAX_FLAGS = ["PARALLAX_OCCLUSION_MAPPING", "USE_DAMAGE_MAP", "WEAR_LAYER", "USE_DETAIL_MAPS"]
HEIGHT = slot("TexSlot3", "displacement", "t0007")
PARALLAX_BASE = [DIFFUSE, PANEL_NORMAL, HEIGHT, WEAR_SPECULAR, slot("TexSlot8", "blend", "t0008")]
PARALLAX_WEAR = [dict(DIFFUSE, texture="t0004"), PANEL_NORMAL, HEIGHT, WEAR_SPECULAR]


def parallax_paint(**fields):
    options = dict(gen_mask=PARALLAX_FLAGS, child=PARALLAX_BASE, wear_maps=PARALLAX_WEAR)
    options.update(fields)
    return tiled_paint(**options)


@pytest.mark.parametrize("flags", [PARALLAX_FLAGS, [*PARALLAX_FLAGS, "VERTCOLORS"]])
def test_parallax_paint_samples_only_the_tinted_primary_diffuse(flags):
    material, paint = parallax_paint(gen_mask=flags)
    assert material.diffuse_color == (*RED, 1.0)
    assert paint is not None
    samples = {"t0001": image((0.5,) * 3)}
    assert paint.average([(0, 0)], samples.get) == pytest.approx(tuple(c / 2 for c in RED))
    assert paint.average([(0, 0)], {}.get) is None


@pytest.mark.parametrize("options", [
    {"current": BLUE},
    {"factor": BLUE},
    {"palette": "secondary"},
    {"layers": [layer("Primary", "x0002", palette="primary"), WEAR]},
    {"layers": [layer("Primary", "x0002", palette="primary"), dict(WEAR, palette="secondary")]},
    {"primary": RED_COAT, "factor": RED_COAT.tint},
    {"primary": HULL, "factor": HULL.specular},
    {"gen_mask": PARALLAX_FLAGS[1:]},
    {"gen_mask": [*PARALLAX_FLAGS, "USE_SPECULAR_MAPS"]},
    {"gen_mask": [*PARALLAX_FLAGS, "VERTCOLORS"], "reads_vertex_colours": False},
    {"reads_vertex_colours": False},
    {"reads_vertex_colours": None},
    {"parameters": []},
    {"parameters": [{"name": "WearBlendBase", "value": "0.5"}]},
    {"layer_shares": [0.8, 0.2]},
    {"textures": [PANEL_NORMAL]},
    {"wear_diffuse": BLACK},
    {"alpha": "opacity"},
    {"wear_alpha": "opacity"},
    {"child": PARALLAX_BASE[:-1]},
    {"child": [*PARALLAX_BASE, DETAIL]},
    {"child": [*PARALLAX_BASE, HEIGHT]},
    {"child": [dict(DIFFUSE, file="paint/Atlas/trim_diff.tif"), *PARALLAX_BASE[1:]]},
    {"child": [*PARALLAX_BASE[:2], dict(HEIGHT, texture=None), *PARALLAX_BASE[3:]]},
    {"wear_maps": PARALLAX_WEAR[:-1]},
    {"wear_maps": [*PARALLAX_WEAR[:2], dict(HEIGHT, texture="t0009"), WEAR_SPECULAR]},
    {"wear_maps": [DIFFUSE, *PARALLAX_WEAR[1:]]},
    {"loadable": lambda key: key != "t0006"},
])
def test_parallax_paint_requires_matching_bindings_and_shared_displacement(options):
    _, paint = parallax_paint(**options)
    assert paint is None


def test_parallax_paint_rejects_an_active_graph_wear_input(monkeypatch):
    math = GraphBuilder.math

    def active_wear(builder, operation, a, b=None, **options):
        if operation == "MULTIPLY" and b == 0.0:
            b = 0.5
        return math(builder, operation, a, b, **options)

    monkeypatch.setattr(GraphBuilder, "math", active_wear)
    _, paint = parallax_paint()
    assert paint is None


DORMANT_FLAGS = ["PARALLAX_OCCLUSION_MAPPING", "VERTCOLORS", "USE_DAMAGE_MAP", "WEAR_LAYER"]
BLEND_MAP = slot("TexSlot8", "blend", "t0008")
DORMANT_PRIMARY = [DIFFUSE, PANEL_NORMAL, DETAIL, BLEND_MAP]
DORMANT_WEAR = [dict(DIFFUSE, texture="t0004"), PANEL_NORMAL, BLEND_MAP]


def dormant_parallax_paint(binding="primary", weathering="primary", **fields):
    options = dict(
        gen_mask=DORMANT_FLAGS, palette=binding, secondary=PaletteColours(BLUE, (0.04,) * 3, 180.0),
        factor=BLUE if binding == "secondary" else RED,
        layers=[layer("Primary", "x0002", palette=binding), dict(WEAR, palette=weathering)],
        child=DORMANT_PRIMARY, child_params=[{"name": "DetailDiffuse", "value": "0.44"}],
        wear_maps=DORMANT_WEAR,
    )
    options.update(fields)
    return parallax_paint(**options)


@pytest.mark.parametrize(("base", "wear", "aux"), [
    ("primary", "primary", BLEND_MAP),
    ("primary", "tertiary", BLEND_MAP),
    ("secondary", "secondary", PANEL_AUX),
])
def test_parallax_without_active_detail_samples_only_the_primary(base, wear, aux):
    child = [DIFFUSE, PANEL_NORMAL, DETAIL, aux]
    material, paint = dormant_parallax_paint(base, wear, child=child)
    tint = BLUE if base == "secondary" else RED
    assert material.diffuse_color == (*tint, 1.0)
    assert paint is not None and paint.detail is None
    samples = {"t0001": image((0.5,) * 3)}
    assert paint.average([(0, 0)], samples.get) == pytest.approx(tuple(c / 2 for c in tint))
    assert paint.average([(0, 0)], {}.get) is None


@pytest.mark.parametrize("options", [
    {"current": BLUE},
    {"factor": BLUE},
    {"palette": "secondary"},
    {"weathering": None},
    {"weathering": "glass"},
    {"weathering": "tertiary", "child": [DIFFUSE, PANEL_NORMAL, DETAIL, PANEL_AUX]},
    {"weathering": "tertiary", "wear_diffuse": BLACK},
    {"weathering": "tertiary", "wear_maps": DORMANT_WEAR[:-1]},
    {"weathering": "tertiary", "wear_maps": [*DORMANT_WEAR[:-1], PANEL_AUX]},
    {"weathering": "tertiary", "wear_maps": [DIFFUSE, *DORMANT_WEAR[1:]]},
    {"wear_alpha": "opacity"},
    {"alpha": "smoothness"},
    {"child_params": []},
    {"child": [*DORMANT_PRIMARY, DETAIL]},
    {"child": [*DORMANT_PRIMARY, HEIGHT]},
    {"child": [DIFFUSE, PANEL_NORMAL, BLEND_MAP]},
    {"child": [dict(DIFFUSE, file="paint/atlas_diff.tif"), *DORMANT_PRIMARY[1:]]},
    {"loadable": lambda key: key != "t0002"},
    {"loadable": lambda key: key != "t0004"},
    {"primary": RED_COAT, "factor": RED_COAT.tint},
    {"gen_mask": [*DORMANT_FLAGS, "USE_DETAIL_MAPS"]},
    {"gen_mask": [flag for flag in DORMANT_FLAGS if flag != "VERTCOLORS"]},
    {"gen_mask": [*DORMANT_FLAGS, "USE_SPECULAR_MAPS"]},
    {"reads_vertex_colours": None},
    {"layer_shares": [0.8, 0.2]},
    {"parameters": [{"name": "WearBlendBase", "value": "0.1"}]},
])
def test_dormant_parallax_needs_verified_slots_and_inactive_wear(options):
    _, paint = dormant_parallax_paint(**options)
    assert paint is None


def black_wear_panel(**fields):
    options = dict(
        child=[DIFFUSE, PANEL_NORMAL, DETAIL, PANEL_AUX],
        child_params=[{"name": "DetailDiffuse", "value": "0.44"}],
        wear_diffuse=BLACK, wear_maps=[PANEL_NORMAL, WEAR_SPECULAR, PANEL_AUX],
    )
    options.update(fields)
    return panel_paint(**options)


@pytest.mark.parametrize(("detail", "binding", "wear_maps"), [
    (False, None, [PANEL_NORMAL, WEAR_SPECULAR, PANEL_AUX]),
    (True, None, [PANEL_NORMAL]),
    (False, "primary", [PANEL_NORMAL, WEAR_SPECULAR, PANEL_AUX]),
    (True, "primary", [PANEL_NORMAL, WEAR_SPECULAR, PANEL_AUX]),
])
def test_inactive_black_wear_keeps_only_the_primary_shader_inputs(detail, binding, wear_maps):
    flags = ["VERTCOLORS", "WEAR_LAYER", "USE_DAMAGE_MAP"]
    if detail:
        flags.append("USE_DETAIL_MAPS")
    layers = [layer("Primary", "x0002", palette="primary", uv_tiling=2.0), dict(WEAR, palette=binding)]
    options = dict(gen_mask=flags, wear_maps=wear_maps, layers=layers)
    material, paint = black_wear_panel(**options)
    assert material.diffuse_color == (*RED, 1.0)
    assert paint is not None
    samples = {"t0001": image(WHITE, (0.5,) * 3)}
    if detail:
        assert paint.average([(0.3, 0)], samples.get) is None
        samples["t0002"] = image((1.0, 0.0, 0.0))
    expected = tuple((0.75 if detail else 0.5) * c for c in RED)
    assert paint.average([(0.3, 0)], samples.get) == pytest.approx(expected)
    custom, paint = black_wear_panel(**options, current=BLUE)
    assert paint is None
    assert custom.diffuse_color == (*BLUE, 1.0)


@pytest.mark.parametrize("options", [
    {"palette": "secondary"},
    {"wear_maps": [PANEL_NORMAL]},
    {"wear_diffuse": WHITE},
    {"child_params": []},
    {"loadable": lambda key: key != "t0002"},
    {"loadable": lambda key: key != "t0006"},
])
def test_bound_black_wear_detail_requires_the_matching_palette_and_all_maps(options):
    _, paint = black_wear_panel(
        gen_mask=["VERTCOLORS", "WEAR_LAYER", "USE_DAMAGE_MAP", "USE_DETAIL_MAPS"],
        layers=[layer("Primary", "x0002", palette="primary"), dict(WEAR, palette="primary")],
        **options,
    )
    assert paint is None


@pytest.mark.parametrize("options", [
    {"factor": BLUE},
    {"primary": RED_COAT, "factor": RED_COAT.tint},
    {"primary": RED_METAL, "factor": RED_METAL.tint},
    {"primary": HULL, "factor": HULL.specular},
    {"layers": [layer("Primary", "x0002", palette="primary"), dict(WEAR, palette="secondary")]},
    {"layer_shares": [0.8, 0.2]},
    {"parameters": []},
    {"parameters": [{"name": "WearBlendBase", "value": "0.3"}]},
    {"gen_mask": ["VERTCOLORS", "WEAR_LAYER", "USE_SPECULAR_MAPS"]},
    {"wear_diffuse": (0.01, 0.0, 0.0)},
    {"wear_maps": [PANEL_NORMAL, dict(DIFFUSE, texture=None)]},
    {"wear_maps": [PANEL_NORMAL, dict(DIFFUSE, texture="t0007")]},
    {"wear_maps": [PANEL_NORMAL, WEAR_SPECULAR]},
    {"wear_maps": [PANEL_NORMAL, PANEL_AUX]},
    {"wear_maps": [PANEL_NORMAL, WEAR_SPECULAR, WEAR_SPECULAR, PANEL_AUX]},
    {"wear_maps": [PANEL_NORMAL, dict(WEAR_SPECULAR, texture=None), PANEL_AUX]},
    {"wear_maps": [PANEL_NORMAL, dict(WEAR_SPECULAR, slot="TexSlot5"), PANEL_AUX]},
    {"wear_maps": [PANEL_NORMAL, WEAR_SPECULAR, dict(PANEL_AUX, usage="blend")]},
    {"wear_maps": [PANEL_NORMAL, DETAIL]},
    {"wear_maps": [PANEL_NORMAL, PANEL_NORMAL]},
    {"wear_maps": []},
    {"child_params": []},
    {"child_params": [{"name": "DetailDiffuse", "value": "NaN"}]},
    {"child": [DIFFUSE, PANEL_NORMAL, DETAIL]},
    {"child": [DIFFUSE, PANEL_NORMAL, dict(DETAIL, texture=None), PANEL_AUX]},
    {"child": [DIFFUSE, PANEL_NORMAL, DETAIL, DETAIL, PANEL_AUX]},
    {"alpha": "opacity"},
    {"loadable": lambda key: key != "t0001"},
    {"loadable": lambda key: key != "t0006"},
])
def test_black_wear_requires_a_neutral_coat_and_an_unambiguous_layer_layout(options):
    _, paint = black_wear_panel(**options)
    assert paint is None


def red_panel(entry, wear=WEAR, **fields):
    options = dict(
        palette="secondary", secondary=entry, factor=entry.tint,
        layers=[layer("Primary", "x0002", palette="secondary"), wear],
        child_params=[{"name": "DetailDiffuse", "value": "0.44"}],
    )
    options.update(fields)
    return panel_paint(**options)


@pytest.mark.parametrize("wear", [WEAR, dict(WEAR, palette="secondary")])
def test_coloured_reflection_keeps_the_tinted_tile_unless_it_dominates_every_channel(wear):
    _, paint = red_panel(RED_COAT, wear)
    assert paint is not None
    colour = paint.average([(0, 0)], {"t0001": image((0.5,) * 3)}.get)
    assert colour == pytest.approx(tuple(c / 2 for c in RED_COAT.tint))
    for factor in (RED_METAL.tint, RED_METAL.specular):
        _, paint = red_panel(RED_METAL, wear, factor=factor)
        assert paint is not None
        assert paint.average([(0, 0)], {}.get) == pytest.approx(RED_METAL.specular)


def test_reflected_panel_keeps_the_normal_and_roughness_under_a_custom_swatch():
    def check_graph(spec):
        blend = spec.node(spec.linked("bsdf", "Base Color").key)
        assert spec.linked("bsdf", "Metallic").key == blend.key
        assert blend.inputs["Metallic A"] == 1.0
        assert blend.inputs["Colour A"] == RED_METAL.specular
        assert not spec.linked(blend.key, "Colour A")
        assert spec.linked(blend.key, "Normal A")
        assert blend.inputs["Roughness A"] == pytest.approx(1.0 - RED_METAL.glossiness / 255.0)

    normal = slot("TexSlot2", "normal", "t0005")
    material, paint = red_panel(
        RED_METAL, current=BLUE, child=[DIFFUSE, normal, DETAIL, PANEL_AUX], check_graph=check_graph,
    )
    assert paint is None
    assert material.diffuse_color == (*BLUE, 1.0)


def test_black_paint_uses_the_coloured_reflection_over_a_shared_tile():
    def check_graph(spec):
        blend = spec.node(spec.linked("bsdf", "Base Color").key)
        assert blend.inputs["Metallic A"] == 1.0
        assert blend.inputs["Colour A"] == RED_METAL.specular
        assert not spec.linked(blend.key, "Colour A")

    red_panel(replace(RED_METAL, tint=BLACK), check_graph=check_graph)


def test_white_paint_keeps_the_shared_tile():
    def check_graph(spec):
        blend = spec.node(spec.linked("bsdf", "Base Color").key)
        assert blend.inputs["Metallic A"] == 0.0
        assert spec.linked(blend.key, "Colour A")

    red_panel(replace(RED_METAL, tint=WHITE), check_graph=check_graph)


@pytest.mark.parametrize("entry", [RED_COAT, RED_METAL])
@pytest.mark.parametrize("options", [
    {"current": BLUE},
    {"factor": BLUE},
    {"wear": dict(WEAR, palette="primary")},
    {"wear_maps": [dict(DIFFUSE, texture="t0004")]},
    {"wear_maps": [DIFFUSE, DIFFUSE]},
    {"wear_maps": [DIFFUSE, slot("TexSlot6", "specular", "t0004")]},
    {"child_params": []},
    {"child": [DIFFUSE, slot("TexSlot8", "blend", "t0003")]},
    {"gen_mask": ["VERTCOLORS", "WEAR_LAYER", "USE_DETAIL_MAPS"]},
    {"parameters": [{"name": "WearBlendBase", "value": "0.3"}]},
    {"layer_shares": [0.7, 0.3]},
    {"base": (0.9,) * 3},
    {"alpha": "opacity"},
    {"loadable": lambda key: key != "t0001"},
])
def test_coloured_panel_needs_an_unmodified_swatch_and_an_unambiguous_shared_tile(entry, options):
    material, paint = red_panel(entry, **options)
    assert paint is None
    assert material.diffuse_color == (*options.get("current", options.get("factor", entry.tint)), 1.0)


@pytest.mark.parametrize("wear", [WEAR, dict(WEAR, palette="primary")])
def test_disabled_layer_detail_keeps_the_tinted_image_without_the_white_overlay(wear):
    _, paint = panel_paint(
        layers=[layer("Primary", "x0002", palette="primary"), wear],
        child_params=[{"name": "DetailDiffuse", "value": "0.44"}],
    )
    assert paint is not None
    samples = {"t0001": image((0.5,) * 3), "t0002": image(WHITE)}
    assert paint.average([(0, 0)], samples.get) == pytest.approx(tuple(c / 2 for c in RED))


def test_enabled_layer_detail_keeps_its_red_overlay():
    _, paint = panel_paint(
        gen_mask=["VERTCOLORS", "WEAR_LAYER", "USE_DETAIL_MAPS"],
        child_params=[{"name": "DetailDiffuse", "value": "0.44"}],
    )
    assert paint is not None
    samples = {"t0001": image((0.5,) * 3), "t0002": image(WHITE)}
    assert paint.average([(0, 0)], samples.get) == pytest.approx(tuple(0.75 * c for c in RED))


def test_unbound_inactive_wear_shares_the_tile_and_overlays_primary_detail_after_tinting():
    transform = {"name": "TexMod", "attributes": [{"name": "TileU", "value": "2"}]}
    material, paint = panel_paint(child=[DIFFUSE, dict(DETAIL, elements=[transform]), PANEL_AUX])
    assert material.diffuse_color == (*RED, 1.0)
    assert paint is not None
    diffuse = image(WHITE, BLACK)
    detail = image(WHITE, (0.25, 0.9, 0.8))
    samples = {"t0001": diffuse, "t0002": detail}
    assert paint.average([(0.2, 0)], samples.get) == pytest.approx((0.5, 0.03, 0.0375))
    assert paint.average([(0, 0)], {"t0001": diffuse}.get) is None
    assert paint.average([(0, 0)], {"t0002": detail}.get) is None
    material, paint = panel_paint(current=BLUE)
    assert paint is None
    assert material.diffuse_color == (*BLUE, 1.0)


def test_shared_tile_without_authored_detail_samples_only_the_tinted_diffuse():
    _, paint = panel_paint(child=[DIFFUSE], gen_mask=["VERTCOLORS", "WEAR_LAYER"])
    assert paint is not None
    colour = paint.average([(0, 0)], {"t0001": image((0.5,) * 3)}.get)
    assert colour == pytest.approx(tuple(c / 2 for c in RED))


@pytest.mark.parametrize(("channel", "strength"), [("Red", 1.0), ("Green", 0.5)])
def test_shared_tile_rejects_a_different_detail_operation(monkeypatch, channel, strength):
    mix = GraphBuilder.mix

    def altered_mix(builder, a, b, factor, **options):
        if options.get("blend") == "OVERLAY":
            b, factor = b._replace(socket=channel), strength
        return mix(builder, a, b, factor, **options)

    monkeypatch.setattr(GraphBuilder, "mix", altered_mix)
    material, paint = panel_paint()
    assert paint is None
    assert material.diffuse_color == (*RED, 1.0)


@pytest.mark.parametrize("options", [
    {"factor": BLUE},
    {"palette": "secondary"},
    {"layers": [layer("Primary", "x0002", palette="primary"), dict(WEAR, palette="secondary")]},
    {"layer_shares": [0.8, 0.2]},
    {"parameters": []},
    {"parameters": [{"name": "WearBlendBase", "value": "0.5"}]},
    {"gen_mask": ["WEAR_LAYER"]},
    {"gen_mask": ["VERTCOLORS", "WEAR_LAYER", "USE_SPECULAR_MAPS"]},
    {"wear_maps": []},
    {"wear_maps": [dict(DIFFUSE, texture="t0004")]},
    {"wear_maps": [dict(DIFFUSE, texture=None)]},
    {"wear_maps": [DIFFUSE, DIFFUSE]},
    {"wear_maps": [DIFFUSE, DETAIL]},
    {"child": [dict(DIFFUSE, texture=None), DETAIL]},
    {"child": [DIFFUSE, dict(DETAIL, texture=None)]},
    {"child": [DIFFUSE, DETAIL, DETAIL]},
    {"child": [DIFFUSE, dict(DETAIL, slot="TexSlot6")]},
    {"child": [DIFFUSE, DETAIL, slot("TexSlot8", "mask", "t0004")]},
    {"loadable": lambda key: key != "t0001"},
    {"loadable": lambda key: key != "t0002"},
])
def test_unbound_wear_requires_a_shared_opaque_tile_and_all_authored_colour_inputs(options):
    _, paint = panel_paint(**options)
    assert paint is None


def test_unmapped_and_masked_layers_do_not_supply_a_swatch():
    assert coat(albedo=False, reflection=False) is None
    assert coat(textures=[slot("TexSlot7", "mask", "t0004")]) is None
    assert coat(reads_vertex_colours=False) is None


def single_surface(*, shader="HardSurface", flagged=True, **fields):
    textures = [slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot6", "specular", "t0002")]
    if shader == "Illum":
        fields.update(textures=textures, specular=list(WHITE))
    else:
        fields.setdefault("layers", [layer("Primary", "x0002", tint_colour=list(WHITE))])
    parent = description(
        "x0001", shader, gen_mask=["USE_SPECULAR_MAPS"] if flagged else [],
        reads_vertex_colours=False, **fields,
    )
    child = description("x0002", "Layer", textures=textures, specular=list(WHITE))
    materials = parse_materials([parent, child], [])
    return base_coat(materials["x0001"], BuildContext(materials, None, {}))


@pytest.mark.parametrize("shader", ["HardSurface", "Illum"])
def test_one_unpainted_mapped_surface_does_not_need_a_vertex_mask(shader):
    surface = single_surface(shader=shader)
    assert surface.diffuse.texture == "t0001"
    assert surface.reflection.texture == "t0002"


def test_an_unpainted_surface_still_requires_an_unambiguous_base():
    assert single_surface(layers=[layer("Other", "x0002")]) is None
    assert single_surface(shader="Illum", palette="primary") is None
    assert single_surface(textures=[slot("TexSlot7", "mask", "t0001")]) is None
    assert single_surface(alpha_mode="mask") is None
    assert single_surface(flagged=False) is None


class Faces(list):
    def foreach_get(self, field, target):
        for index, value in enumerate(self):
            target[index] = getattr(value, field)


def test_vertex_wear_samples_the_correct_tile_before_mixing():
    wear = VertexWear(WHITE, BaseCoat(WHITE, coat().diffuse, (0.04,) * 3, None, 2.0), 0.5)
    uvs = [(0.1, 0.5), (0.4, 0.5)]
    lookup = {"t0001": image(RED, BLUE)}.get
    assert wear.colour(uvs, [1.0, 0.0], lookup) == pytest.approx(tuple(0.75 + c / 4 for c in BLUE))
    assert wear.colour(uvs, [1.0], lookup) is None
    assert wear.colour(uvs, [1.0, 0.0], {}.get) is None
    assert wear.colour(uvs, [1.0, 1.0], {}.get) == WHITE


@pytest.mark.parametrize("invalid", [float("nan"), float("inf"), float("-inf")])
def test_bad_uv_discards_only_its_face_and_corresponding_wear_weight(invalid):
    class Material:
        diffuse_color = None

    painted, other, flat = Material(), Material(), Material()
    coordinates = [(invalid, 0), (0, 0), (0, 0)] + [(0.75, 0)] * 3 + [(0, 0)] * 3 + [(invalid, 0)] * 3
    uv = [SimpleNamespace(uv=point) for point in coordinates]
    colours = [SimpleNamespace(color=(red, 0, 0, 1)) for red in [1.0] * 3 + [0.0] * 6]
    attribute = SimpleNamespace(domain="CORNER", data=colours)
    mesh = SimpleNamespace(
        uv_layers=SimpleNamespace(active=SimpleNamespace(data=uv)),
        color_attributes=SimpleNamespace(active_color=attribute),
        materials=[painted, other, flat],
        polygons=Faces([
            SimpleNamespace(area=1.0, material_index=0, loop_indices=range(3)),
            SimpleNamespace(area=1.0, material_index=0, loop_indices=range(3, 6)),
            SimpleNamespace(area=1.0, material_index=1, loop_indices=range(6, 9)),
            SimpleNamespace(area=1.0, material_index=2, loop_indices=range(9, 12)),
        ]),
    )
    tile = coat(reflection=False)
    images = {"t0001": image(RED, BLUE)}
    coats = {painted: VertexWear(WHITE, tile, 1.0), other: tile, flat: BaseCoat(BLACK, None, BLACK, None, 1.0)}
    fill_viewport_colours([SimpleNamespace(type="MESH", data=mesh)], coats, images.get)
    assert painted.diffuse_color == pytest.approx((*BLUE, 1.0))
    assert other.diffuse_color == pytest.approx((*RED, 1.0))
    assert flat.diffuse_color == (*BLACK, 1.0)


def test_centre_samples_stay_in_the_matching_material_slot():
    class Material:
        diffuse_color = None

    painted, untouched, other = Material(), Material(), Material()
    uv = [SimpleNamespace(uv=(u, 0.5)) for u in (0.01, 0.2, 0.3, 0.9, 0.6, 0.7)]
    data = SimpleNamespace(
        uv_layers=SimpleNamespace(active=SimpleNamespace(data=uv)),
        materials=[painted, untouched, other],
        polygons=Faces([
            SimpleNamespace(area=1.0, material_index=0, loop_indices=range(3)),
            SimpleNamespace(area=1.0, material_index=2, loop_indices=range(3, 6)),
        ]),
    )
    objects = [SimpleNamespace(type="MESH", data=data)]
    surface = coat(reflection=False)
    fill_viewport_colours(objects, {painted: surface, other: surface}, {"t0001": image(BLUE, RED)}.get)
    assert painted.diffuse_color == pytest.approx((*BLUE, 1.0))
    assert other.diffuse_color == pytest.approx((*RED, 1.0))
    assert untouched.diffuse_color is None
