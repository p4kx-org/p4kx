# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks shared metal tiles in the shader and the Solid viewport."""

from dataclasses import replace
from types import SimpleNamespace

import pytest

from p4kx_importer.glb_material_slots import collect_viewport_colours
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import BLACK, WHITE, UOscillator, parse_materials
from p4kx_importer.mesh_preflight import _tile_tints
from p4kx_importer.viewport_paint import viewport_paint
from synthetic_materials import description, slot
from test_viewport_colour import BLUE, RED, image, viewport_material


def finish(reflection=0.55, *, reverse=False):
    colour = "objects/test/coat_diff.dds"
    normal = "objects/test/coat_ddna.dds"
    slots = [
        slot("TexSlot1", "diffuse", "t0001", file=colour),
        slot("TexSlot2", "normal", "t0002", file=normal),
        slot("TexSlot3", "normal", "t0002", file=normal),
        slot("TexSlot9", "other", "t0001", file=colour.upper()),
        slot("TexSlot12", "other", "t0003", file="objects/test/coat_blnd.dds"),
    ]
    raw = description(
        "x0001", "Illum", diffuse=list(BLACK), specular=[reflection] * 3, surface_type="metal_dense",
        gen_mask=["NORMAL_MAP", "BLENDLAYER", "USE_DAMAGE_MAP", "VERTCOLORS"],
        textures=slots[::-1] if reverse else slots, reads_vertex_colours=False,
    )
    materials = parse_materials([raw], [])
    return materials["x0001"], BuildContext(materials, None, {"t0001": "none", "t0002": "smoothness", "t0003": "none"})


@pytest.mark.parametrize("reverse", [False, True])
@pytest.mark.parametrize("reflection", [0.55, 1.0])
def test_shared_metal_modulates_the_image_once_and_preserves_the_finish(reverse, reflection):
    desc, context = finish(reflection, reverse=reverse)
    graph = build_graph(desc, context)
    assert graph.node("bsdf").inputs["Metallic"] == 1
    assert graph.linked("bsdf", "Normal")
    assert graph.linked("bsdf", "Roughness")
    source = graph.node(graph.linked("bsdf", "Base Color").key)
    if reflection != 1.0:
        assert source.props["blend_type"] == "MULTIPLY"
        assert source.inputs["B"] == desc.specular
        source = graph.node(graph.linked(source.key, "A").key)
    assert source.texture == "t0001"
    assert sorted(n.texture for n in graph.nodes if n.texture) == ["t0001", "t0002"]


@pytest.mark.parametrize("change", [
    "normal", "colour", "mask", "duplicate", "stencil", "specular_map", "transparent", "atlas", "missing", "tint",
])
def test_unconfirmed_tiles_keep_the_constant_reflection(change):
    desc, context = finish()
    slots = list(desc.textures)
    if change == "normal":
        slots[2] = replace(slots[2], texture="t0004", file="alternate_ddna.dds")
    elif change == "colour":
        slots[3] = replace(slots[3], texture="t0004", file="alternate_diff.dds")
    elif change == "mask":
        slots[4] = replace(slots[4], file="unknown.dds")
    elif change == "duplicate":
        slots.append(slots[3])
    elif change in ("stencil", "specular_map"):
        flag = "STENCIL_MAP" if change == "stencil" else "SPECULAR_MAP"
        desc = replace(desc, gen_mask=desc.gen_mask | {flag})
    elif change == "transparent":
        desc = replace(desc, alpha_mode="blend", opacity=0.5)
    elif change == "atlas":
        for i in (0, 3):
            slots[i] = replace(slots[i], file="coat_atlas_diff.dds")
    elif change == "missing":
        context = replace(context, loadable=lambda key: key != "t0001")
    elif change == "tint":
        desc = replace(desc, specular=(0.75, 0.62, 0.50))
    graph = build_graph(replace(desc, textures=tuple(slots)), context)
    assert graph.node("bsdf").inputs["Base Color"] == desc.specular


def test_partial_metal_uses_the_constant_reflection_contribution():
    desc, context = finish(0.18447502)
    graph = build_graph(desc, context)
    mix = graph.node(graph.linked("bsdf", "Base Color").key)
    assert mix.inputs["Factor"] == pytest.approx(0.098500057)
    assert mix.inputs["B"] == desc.specular
    assert graph.node(graph.linked(mix.key, "A").key).inputs["B"] == BLACK


def viewport_factor(desc, context, *, complete=True, metallic=1.0, tint=None, vertex=False):
    package = SimpleNamespace(material_descriptions=context.materials, textures=context.texture_alpha)
    mesh = SimpleNamespace(palette_id=None, rig=None, materials=[SimpleNamespace(material=desc.id, index=0)])
    tiles = _tile_tints(package, mesh, context.texture_alpha)
    rows = [{"material": 0, "attributes": {"TEXCOORD_0": 0}}]
    if vertex:
        rows[0]["attributes"]["COLOR_0"] = 1
    if not complete:
        rows.append({"material": 0, "attributes": {}})
    pbr = {"baseColorFactor": [*(tint or desc.specular), 1.0], "metallicFactor": metallic}
    glb = {"meshes": [{"primitives": rows}], "materials": [{"extras": {"p4kx_index": 0}, "pbrMetallicRoughness": pbr}]}
    factors = {}
    collect_viewport_colours(factors, glb, tile_tints=tiles)
    return factors.get(0)


@pytest.mark.parametrize("reflection", [0.55, 1.0])
def test_solid_samples_a_shared_metal_tile_with_its_glb_multiplier(reflection):
    desc, context = finish(reflection)
    factor = viewport_factor(desc, context)
    graph = build_graph(desc, context)
    mat = viewport_material(desc.specular)
    coat = viewport_paint(mat, desc, context, graph, factor)
    assert coat.average([(0.5, 0.5)], {"t0001": image(RED)}.get) == pytest.approx(tuple(reflection * c for c in RED))


def test_solid_requires_a_matching_glb_finish_and_all_uvs_and_preserves_edits():
    desc, context = finish()
    graph = build_graph(desc, context)
    assert viewport_factor(desc, context, metallic=0) is None
    assert viewport_factor(desc, context, tint=BLUE) is None
    assert viewport_factor(desc, context, vertex=True, tint=WHITE, metallic=0) is None
    for current, complete in [(desc.specular, False), (BLUE, True)]:
        mat = viewport_material(current)
        factor = viewport_factor(desc, context, complete=complete)
        assert viewport_paint(mat, desc, context, graph, factor) is None
        assert mat.diffuse_color == (*current, 1.0)


@pytest.mark.parametrize("index", [2, 3])
@pytest.mark.parametrize("different", [
    {"offset": (0.5, 0.0)}, {"tiling": (2.0, 2.0)}, {"u_oscillator": UOscillator(1.0, 0.2, 0.1)},
])
def test_same_image_with_different_uvs_is_not_a_shared_sample(index, different):
    desc, context = finish()
    slots = list(desc.textures)
    slots[index] = replace(slots[index], **different)
    desc = replace(desc, textures=tuple(slots))
    context = replace(context, materials={desc.id: desc})
    assert viewport_factor(desc, context) is None
    assert build_graph(desc, context).node("bsdf").inputs["Base Color"] == desc.specular


@pytest.mark.parametrize("scale", ["2", "0.5", "bad"])
def test_secondary_repeat_overrides_matching_slot_uvs(scale):
    desc, context = finish()
    desc = replace(desc, parameters={"BlendLayer2Tiling": scale})
    context = replace(context, materials={desc.id: desc})
    assert viewport_factor(desc, context) is None
    assert build_graph(desc, context).node("bsdf").inputs["Base Color"] == desc.specular
