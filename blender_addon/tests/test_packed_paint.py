# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks colour detail on packed paint textures."""

import pytest

from p4kx_importer import image_pixels
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, Palette, PaletteColours, parse_materials
from p4kx_importer.viewport_colour import base_coat
from synthetic_materials import description, layer, slot
from test_viewport_colour import image

TINT = (0.32, 0.1, 0.23)


def packed_image():
    source = image((1.0, 0.49, 0.68), (254 / 255, 0.51, 0.68))
    source.pixels[3::4] = [0.51, 0.49]
    return source


def test_packed_red_accepts_one_code_of_compression_error():
    assert image_pixels.has_unused_detail_red(packed_image())


@pytest.mark.parametrize(("offset", "value"), [
    (4, 253 / 255), (0, 254 / 255), (4, float("nan")), (1, 0.51), (7, 0.51),
])
def test_colour_or_missing_packed_channels_keep_the_overlay(offset, value):
    source = packed_image()
    source.pixels[offset] = value
    assert not image_pixels.has_unused_detail_red(source)


def test_packed_red_requires_a_complete_data_image():
    assert not image_pixels.has_unused_detail_red(image(WHITE))
    source = packed_image()
    source.colorspace_settings.name = "sRGB"
    assert not image_pixels.has_unused_detail_red(source)
    source = packed_image()
    source.is_float = True
    assert not image_pixels.has_unused_detail_red(source)
    source = packed_image()
    source.pixels.pop()
    assert not image_pixels.has_unused_detail_red(source)


def panel(*, bound=True, packed=True, wear=0, extra=False, metal=False, missing=None, second=False):
    binding = "primary" if bound else None
    flags = ["VERTCOLORS", "USE_DAMAGE_MAP", "WEAR_LAYER", "USE_DETAIL_MAPS"]
    if extra:
        flags.append("IRIDESCENCE")
    parent = description(
        "x0001", "HardSurface", palette=binding, gen_mask=flags, reads_vertex_colours=True,
        layers=[
            layer("Primary", "x0002", palette=binding, tint_colour=list(WHITE if bound else TINT)),
            layer("Wear", "x0003", palette=binding),
        ],
        layer_shares=[1 - wear, wear], parameters=[{"name": "WearBlendBase", "value": str(wear)}],
    )
    primary = description(
        "x0002", "Layer",
        textures=[
            slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot2", "normal", "t0002"),
            slot("TexSlot7", "detail", "t0003"), slot("TexSlot8", "other" if bound else "blend", "t0004"),
        ],
        parameters=[{"name": name, "value": "0.5"} for name in ("DetailDiffuse", "DetailGloss", "DetailBump")],
    )
    maps = [slot("TexSlot2", "normal", "t0005")]
    if second:
        maps.append(slot("TexSlot7", "detail", "t0003"))
    worn = description("x0003", "Layer", textures=maps)
    materials = parse_materials([parent, primary, worn], [])
    paint = PaletteColours(TINT, WHITE if metal else (0.04,) * 3, 150.0)
    palette = Palette("p0001", "test", paint, paint, paint, WHITE)
    alpha = {"t0001": "none", "t0002": "smoothness", "t0003": "opacity", "t0004": "none", "t0005": "smoothness"}
    context = BuildContext(
        materials, palette, alpha, lambda key: key != missing,
        unused_detail_red=lambda key: packed and key == "t0003",
    )
    desc = materials["x0001"]
    return build_graph(desc, context), base_coat(desc, context)


@pytest.mark.parametrize("bound", [True, False])
def test_unused_detail_red_leaves_tinted_paint_and_normals_intact(bound):
    graph, paint = panel(bound=bound)
    assert not any(n.props.get("blend_type") == "OVERLAY" for n in graph.nodes)
    assert {"t0001", "t0002", "t0005"} <= {n.texture for n in graph.nodes}
    assert paint.detail is None
    assert paint.average([(0, 0)], {"t0001": image((0.5,) * 3)}.get) == pytest.approx(tuple(c / 2 for c in TINT))


@pytest.mark.parametrize("options", [
    {"packed": False}, {"wear": 0.2}, {"extra": True}, {"metal": True}, {"missing": "t0002"}, {"second": True},
])
def test_other_paints_keep_their_overlays(options):
    graph, _ = panel(**options)
    assert sum(n.props.get("blend_type") == "OVERLAY" for n in graph.nodes) == (2 if options.get("second") else 1)
