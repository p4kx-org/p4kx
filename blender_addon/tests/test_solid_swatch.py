# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks the optional per-slot Solid swatch of a mesh with external images."""

from array import array
from dataclasses import replace

import pytest

from p4kx_importer.glb_material_slots import TileTint, collect_viewport_colours
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, Stencil, parse_materials
from p4kx_importer.viewport_paint import viewport_paint
from synthetic_materials import description, layer, slot
from test_shared_metal import finish
from test_viewport_colour import BLUE, RED, viewport_material

FACTOR = (0.25, 0.6, 0.75)


def material(index=0, colour=RED, factor=FACTOR, metal=0.1):
    return {
        "name": "paint",
        "extras": {
            "p4kx_index": index,
            "p4kx_solid": {"colour": list(colour), "factor": list(factor), "metallic": metal},
        },
        "pbrMetallicRoughness": {"baseColorFactor": [*factor, 1], "metallicFactor": metal},
    }


def primitive(index=0, **attributes):
    return {"material": index, "attributes": {"POSITION": 0, **attributes}}


def factors(*materials, rows=None, tiles=None):
    if rows is None:
        rows = [primitive(TEXCOORD_0=1)]
    document = {"meshes": [{"primitives": rows}], "materials": materials}
    collected = {}
    collect_viewport_colours(collected, document, tile_tints=tiles)
    return collected


def test_material_indices_bind_only_the_occupied_slots_with_complete_primary_uvs():
    rows = [
        primitive(2, TEXCOORD_0=3, TEXCOORD_1=5), primitive(0, TEXCOORD_0=1),
        primitive(3, TEXCOORD_0=1), primitive(3, TEXCOORD_1=2), primitive(2, TEXCOORD_0=6),
    ]
    slots = factors(material(), material(1), material(2, BLUE), material(3), rows=rows)
    assert {i: value.solid_colour for i, value in slots.items()} == {0: RED, 2: BLUE}


@pytest.mark.parametrize(("key", "invalid"), [
    ("colour", [1, False, 0]), ("colour", [-0.1, 0, 0]), ("colour", [1.01, 0, 0]),
    ("colour", [float("inf"), 0, 0]), ("colour", [0, 0, float("nan")]),
    ("colour", [1, 1]), ("colour", [1, 1, 1, 1]), ("colour", "red"),
    ("factor", [0.25, 0.61, 0.75]), ("factor", [False, 0.6, 0.75]), ("factor", None),
    ("metallic", True), ("metallic", None), ("metallic", 0.2), ("metallic", float("nan")),
])
def test_bad_swatch_or_stale_factor_is_ignored(key, invalid):
    glb = material()
    glb["extras"]["p4kx_solid"][key] = invalid
    assert not factors(glb)


@pytest.mark.parametrize(("field", "extra"), [
    ("extras", {"p4kx_static_overlay": True}), ("extras", {"p4kx_inferred_colour": True}),
    ("extras", {"p4kx_index": False}), ("extras", {"p4kx_index": 1}),
    ("extras", {"p4kx_solid": []}), ("extras", {"p4kx_solid": {}}),
    ("pbrMetallicRoughness", {"baseColorTexture": {"index": 0}}),
    ("pbrMetallicRoughness", {"metallicRoughnessTexture": {"index": 0}}),
    ("pbrMetallicRoughness", {"metallicFactor": False}),
    ("pbrMetallicRoughness", {"baseColorFactor": [*FACTOR, 0.6]}),
    (None, {"normalTexture": {"index": 0}}), (None, {"emissiveFactor": [0.1, 0, 0]}),
    (None, {"emissiveFactor": [False, 0, 0]}),
    (None, {"extensions": {"KHR_materials_specular": {"specularColorTexture": {"index": 0}}}}),
    (None, {"alphaMode": "MASK", "alphaCutoff": 0.5}), (None, {"alphaMode": "BLEND"}),
])
def test_conflicting_material_inputs_exclude_the_swatch(field, extra):
    glb = material()
    (glb[field] if field else glb).update(extra)
    assert not factors(glb)


def test_vertex_tint_and_verified_tile_keep_their_own_paint():
    rows = [primitive(TEXCOORD_0=1), primitive(TEXCOORD_0=1, COLOR_0=2)]
    tint = factors(material(), rows=rows)[0]
    assert tint.colour == FACTOR and tint.solid_colour is None
    desc, context = finish()
    tag = material(factor=desc.specular, metal=1.0)
    tile = factors(tag, tiles={0: TileTint(desc.specular, 1.0)})[0]
    assert tile.verified_tile and tile.solid_colour is None
    coat = viewport_paint(viewport_material(desc.specular), desc, context, build_graph(desc, context), tile)
    assert coat.diffuse.texture == "t0001"


def paint(layered, loadable=lambda _: True):
    maps = [slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot2", "normal", "t0002")]
    if layered:
        rows = [
            description(
                "x0001", "HardSurface", layers=[layer("Primary", "x0002")],
                gen_mask=["VERTCOLORS"], reads_vertex_colours=True,
            ),
            description("x0002", "Layer", textures=maps),
        ]
    else:
        rows = [description("x0001", "Illum", reads_vertex_colours=False, textures=maps)]
    materials = parse_materials(rows, [])
    return materials["x0001"], BuildContext(materials, None, {"t0001": "none", "t0002": "none"}, loadable)


@pytest.mark.parametrize("layered", [True, False])
def test_swatch_matches_float32_factors_and_changes_only_the_viewport(layered):
    desc, context = paint(layered)
    graph = build_graph(desc, context)
    tag = material()
    tag["emissiveFactor"] = [0.0, 0.0, 0.0]
    data = tag["extras"]["p4kx_solid"]
    data["factor"] = list(array("f", FACTOR))
    data["metallic"] = array("f", [0.1])[0]
    factor = factors(tag)[0]
    mat = viewport_material(tuple(array("f", FACTOR)))
    assert viewport_paint(mat, desc, context, graph, factor) is None
    assert mat.diffuse_color == (*RED, 1.0)
    assert graph == build_graph(desc, context)
    edited = viewport_material(BLUE)
    assert viewport_paint(edited, desc, context, graph, factor) is None
    assert edited.diffuse_color == (*BLUE, 1.0)


def test_existing_face_sampling_has_priority_over_the_packaged_colour():
    desc, context = paint(False)
    factor = factors(material(factor=WHITE))[0]
    mat = viewport_material(WHITE)
    coat = viewport_paint(mat, desc, context, build_graph(desc, context), factor)
    assert coat.diffuse.texture == "t0001"
    assert mat.diffuse_color == (*WHITE, 1.0)


@pytest.mark.parametrize("missing", ["t0001", "t0002"])
def test_missing_layer_image_keeps_the_glb_swatch(missing):
    desc, context = paint(True, lambda image: image != missing)
    mat = viewport_material(FACTOR)
    viewport_paint(mat, desc, context, build_graph(desc, context), factors(material())[0])
    assert mat.diffuse_color == (*FACTOR, 1.0)


@pytest.mark.parametrize("change", ["stencil", "flag", "atlas", "emission", "alpha", "other", "no_image"])
def test_incompatible_surface_keeps_the_glb_swatch(change):
    desc, context = paint(False)
    if change == "stencil":
        desc = replace(desc, stencil=Stencil(True, None, 1.0))
    elif change == "flag":
        desc = replace(desc, gen_mask=frozenset({"STENCIL_MAP"}))
    elif change == "atlas":
        desc = replace(desc, textures=(replace(desc.textures[0], file="data/paint_atlas_diff.dds"),))
    elif change == "emission":
        desc = replace(desc, emissive=RED, glow=1.0)
    elif change == "alpha":
        desc = replace(desc, alpha_mode="blend", opacity=0.5)
    elif change == "other":
        desc = replace(desc, shader="Simple")
    else:
        desc = replace(desc, textures=())
    mat = viewport_material(FACTOR)
    viewport_paint(mat, desc, context, build_graph(desc, context), factors(material())[0])
    assert mat.diffuse_color == (*FACTOR, 1.0)
