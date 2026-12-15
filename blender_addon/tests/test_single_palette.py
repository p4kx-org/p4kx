# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks plain GLB palette tints backed by a single opaque paint tile."""

from array import array
from dataclasses import replace
from types import SimpleNamespace

import pytest

from p4kx_importer.graph_groups import WEAR
from p4kx_importer.graph_spec import LinkSpec, Ref
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import BLACK, WHITE, Palette, PaletteColours, parse_materials
from p4kx_importer.mesh_preflight import preflight_all_meshes
from p4kx_importer.package import Mesh, MeshMaterial, Package, Texture
from p4kx_importer.viewport_paint import viewport_paint
from synthetic import glb
from synthetic_materials import description, layer, slot

TINT = (0.8, 0.6, 0.4)
PAINT = PaletteColours(TINT, (0.04,) * 3, 180.0)
FLAGS = ["VERTCOLORS", "USE_DAMAGE_MAP", "USE_DETAIL_MAPS"]
MAPS = [
    slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot2", "normal", "t0002"),
    slot("TexSlot7", "other", "t0003"), slot("TexSlot8", "other", "t0004"),
]
PRIMARY = layer("Primary", "x0002", palette="primary", uv_tiling=2.0, wear_tint=[0.2, 0.1, 0.0])


def panel(
    root, *, paint=PAINT, maps=MAPS, source=None, alpha="none", pbr=None, attributes=None,
    mode="OPAQUE", **fields,
):
    parent = description(
        "x0001", "HardSurface", palette="primary", gen_mask=FLAGS, reads_vertex_colours=False,
        layers=[PRIMARY], layer_shares=[1.0], parameters=[{"name": "WearBlendBase", "value": "0.05"}],
    )
    parent.update(fields)
    child = description("x0002", "Layer", textures=maps, **(source or {}))
    materials = parse_materials([parent, child], [])
    palette = Palette("p0001", "test", paint, PAINT, PAINT, WHITE)
    mesh = Mesh("m0001", "paint.glb", (MeshMaterial(0, "paint", {}, "x0001"),), palette.id)
    textures = {
        row["texture"]: Texture(row["texture"], row["file"], "linear", "none")
        for row in MAPS
    }
    textures["t0001"] = replace(textures["t0001"], alpha=alpha)
    package = Package(
        root, (1, 25), "test", [], {mesh.id: mesh}, textures,
        material_descriptions=materials, palettes={palette.id: palette},
    )
    inputs = {"POSITION": 0, "TEXCOORD_0": 0} if attributes is None else attributes
    values = {"baseColorFactor": [*paint.tint, 1.0], "metallicFactor": 0.0, **(pbr or {})}
    document = {
        "meshes": [{"primitives": [{"material": 0, "attributes": inputs}]}],
        "materials": [{"extras": {"p4kx_index": 0}, "alphaMode": mode, "pbrMetallicRoughness": values}],
    }
    (root / mesh.file).write_bytes(glb("panel", ["paint"], external=document))
    checked = preflight_all_meshes(package)
    assert not checked.problems
    context = BuildContext(materials, palette, {key: value.alpha for key, value in textures.items()})
    return materials["x0001"], context, checked.viewport_colours[mesh.id].get(0)


def swatch(colour=TINT):
    default = (0.8, 0.8, 0.8, 1.0)
    rna = SimpleNamespace(properties={"diffuse_color": SimpleNamespace(default_array=default)})
    return SimpleNamespace(bl_rna=rna, diffuse_color=tuple(array("f", (*colour, 1.0))))


@pytest.mark.parametrize(("parameters", "expected"), [
    ([], TINT),
    ([{"name": "WearBlendBase", "value": "0.05"}], (0.768, 0.573, 0.38)),
])
def test_plain_palette_matches_the_diffuse_multiply_and_constant_wear(tmp_path, monkeypatch, parameters, expected):
    desc, context, factor = panel(tmp_path, parameters=parameters)
    assert factor is not None
    material = swatch()
    original = material.diffuse_color
    graph = build_graph(desc, context)
    coat = viewport_paint(material, desc, context, graph, factor)
    assert coat is not None
    assert coat.tint == pytest.approx(expected)
    assert coat.diffuse.texture == "t0001"
    assert coat.repeat == 2.0
    assert coat.reflection is coat.detail is None
    assert coat.average([(0.0, 0.0)], {}.get) is None
    sample = SimpleNamespace(size=(1, 1), is_float=True)
    monkeypatch.setattr("p4kx_importer.viewport_samples.rgba_pixels", lambda _: [0.0, 0.5, 1.0, 1.0])
    actual = coat.average([(0.0, 0.0)], {"t0001": sample}.get)
    assert actual == pytest.approx((0.0, expected[1] / 2, expected[2]))
    assert material.diffuse_color == original
    assert graph == build_graph(desc, context)


@pytest.mark.parametrize("options", [
    {"pbr": {"baseColorFactor": [0.2, 0.3, 0.4, 1.0]}},
    {"pbr": {"metallicFactor": 1.0}},
    {"pbr": {"metallicRoughnessTexture": {"index": 0}}},
    {"pbr": {"baseColorTexture": {"index": 0}}},
    {"attributes": {"POSITION": 0}},
    {"mode": "BLEND"},
    {"palette": "secondary"},
    {"paint": replace(PAINT, tint=BLACK)},
    {"paint": replace(PAINT, specular=(0.03, 0.04, 0.05))},
    {"paint": replace(PAINT, specular=WHITE)},
    {"reads_vertex_colours": True},
    {"reads_vertex_colours": None},
    {"gen_mask": FLAGS[:-1]},
    {"gen_mask": [*FLAGS, "WEAR_LAYER"]},
    {"textures": [MAPS[1]]},
    {"alpha_test": 0.2},
    {"glow": 0.1},
    {"stencil": {"drawn": False}},
    {"layers": [PRIMARY, layer("Wear", "x0002")]},
    {"layer_shares": [0.5]},
    {"source": {"diffuse": list(TINT)}},
    {"source": {"emissive": list(TINT)}},
    {"source": {"gen_mask": ["STENCIL_MAP"]}},
    {"source": {"opacity": 0.9}},
    {"maps": MAPS[:-1]},
    {"maps": [*MAPS[:-1], dict(MAPS[-1], texture="t0005")]},
    {"maps": [*MAPS, MAPS[0]]},
    {"maps": [*MAPS[:2], dict(MAPS[2], usage="detail"), MAPS[3]]},
    {"maps": [dict(MAPS[0], file="atlas_diff.tif"), *MAPS[1:]]},
    {"alpha": "opacity"},
])
def test_only_the_unmodified_opaque_palette_factor_is_admitted(tmp_path, options):
    _, _, factor = panel(tmp_path, **options)
    assert factor is None


def test_a_custom_swatch_or_unavailable_input_keeps_the_imported_colour(tmp_path):
    desc, context, factor = panel(tmp_path)
    assert factor is not None
    graph = build_graph(desc, context)
    material = swatch((0.8, 0.6, 0.400001))
    original = material.diffuse_color
    assert viewport_paint(material, desc, context, graph, factor) is None
    assert material.diffuse_color == original
    missing = replace(context, loadable=lambda key: key != "t0003")
    assert viewport_paint(swatch(), desc, missing, graph, factor) is None


@pytest.mark.parametrize("change", ["factor", "tint", "blend", "image", "wear", "linked_wear"])
def test_solid_requires_the_actual_shader_colour_path(tmp_path, change):
    desc, context, factor = panel(tmp_path)
    assert factor is not None
    graph = build_graph(desc, context)
    wear = graph.node(graph.linked("bsdf", "Base Color").key)
    assert wear.group == WEAR
    mix = graph.node(graph.linked(wear.key, "Colour").key)
    image = graph.node(graph.linked(mix.key, "A").key)
    if change == "factor":
        mix.inputs["Factor"] = 0.5
    elif change == "tint":
        mix.inputs["B"] = WHITE
    elif change == "blend":
        mix.props["blend_type"] = "ADD"
    elif change == "image":
        image.texture = "t0003"
    elif change == "wear":
        wear.inputs["Wear"] = 0.5
    elif change == "linked_wear":
        graph.links.append(LinkSpec(Ref(image.key, "Alpha"), Ref(wear.key, "Wear")))
    assert viewport_paint(swatch(), desc, context, graph, factor) is None
