# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks the contribution of visible surface area to Blender Solid colours."""

from dataclasses import replace
from types import SimpleNamespace

import pytest

from p4kx_importer.material_model import BLACK, WHITE
from p4kx_importer.viewport_faces import surface_samples
from p4kx_importer.viewport_samples import BaseCoat, VertexWear, fill_viewport_colours
from test_viewport_colour import Faces, coat, image

DARK_U = 0.25
LIGHT_U = 0.75


class Material:
    diffuse_color = None


def mesh(material, faces, *, red=None, slot=0):
    """Builds triangles from local surface areas and the U coordinate of each UV island."""
    polygons = Faces()
    uv = []
    for area, centre in faces:
        indices = range(len(uv), len(uv) + 3)
        polygons.append(SimpleNamespace(area=area, material_index=slot, loop_indices=indices, vertices=indices))
        for du, dv in ((-0.01, -0.01), (0.01, -0.01), (0, 0.02)):
            uv.append(SimpleNamespace(uv=(centre + du, 0.5 + dv)))
    attribute = None
    if red is not None:
        colours = [SimpleNamespace(color=(r, 0, 0, 1)) for r in red for _ in range(3)]
        attribute = SimpleNamespace(domain="CORNER", data=colours)
    data = SimpleNamespace(
        polygons=polygons, materials=[None] * slot + [material],
        uv_layers=SimpleNamespace(active=SimpleNamespace(data=uv)),
        color_attributes=SimpleNamespace(active_color=attribute),
    )
    return SimpleNamespace(type="MESH", data=data)


def sample(faces, *, paint=None, texture=None, red=None):
    material = Material()
    images = {"t0001": texture or image(BLACK, WHITE)}
    obj = mesh(material, faces, red=red)
    fill_viewport_colours([obj], {material: paint or coat(reflection=False)}, images.get)
    return material.diffuse_color


@pytest.mark.parametrize("pieces", [1, 63, 127])
def test_subdividing_a_small_patch_preserves_its_surface_share(pieces):
    faces = [(99, DARK_U)] + [(1 / pieces, LIGHT_U)] * pieces
    assert sample(faces) == pytest.approx((0.01, 0.01, 0.01, 1.0))


@pytest.mark.parametrize("pair", [(DARK_U, LIGHT_U), (LIGHT_U, DARK_U)])
@pytest.mark.parametrize("pairs", [64, 128, 256])
def test_alternating_islands_do_not_alias_to_one_colour(pair, pairs):
    faces = [(1, u) for u in pair] * pairs
    assert sample(faces) == pytest.approx((0.5, 0.5, 0.5, 1.0), abs=0.02)


def test_one_large_triangle_is_not_lost_among_small_neighbours():
    faces = [(990, DARK_U)] + [(0.01, LIGHT_U)] * 255
    light = 2.55 / 992.55
    assert sample(faces) == pytest.approx((light, light, light, 1.0), abs=0.01)


def test_strata_conserve_area_and_sample_each_selected_face_only_once():
    obj = mesh(Material(), [(512, DARK_U)] + [(1, LIGHT_U)] * 512)
    chosen = list(surface_samples(obj.data, {0}))
    assert 1 < len(chosen) <= 128
    assert len({id(face) for _, face, _ in chosen}) == len(chosen)
    assert sum(area for _, _, area in chosen) == pytest.approx(1024)
    assert chosen[0][2] == pytest.approx(512)


def test_shared_material_combines_different_mesh_slots_by_total_area():
    material = Material()
    objects = [mesh(material, [(64, DARK_U)]), mesh(material, [(1, LIGHT_U)] * 64, slot=1)]
    fill_viewport_colours(objects, {material: coat(reflection=False)}, {"t0001": image(BLACK, WHITE)}.get)
    assert material.diffuse_color == pytest.approx((0.5, 0.5, 0.5, 1.0))


def test_uncovered_area_is_excluded_from_the_visible_mean():
    texture = image(BLACK, WHITE, WHITE)
    texture.pixels[-1] = 0.25
    paint = replace(coat(reflection=False), cutoff=0.5)
    faces = [(3, 1 / 6), (1, 0.5), (96, 5 / 6)]
    assert sample(faces, paint=paint, texture=texture) == pytest.approx((0.25, 0.25, 0.25, 1.0))


@pytest.mark.parametrize("area", [0.0, float("nan"), float("inf")])
def test_invalid_area_does_not_contribute_or_replace_an_empty_swatch(area):
    assert sample([(area, LIGHT_U), (1, DARK_U)]) == (*BLACK, 1.0)
    assert sample([(area, LIGHT_U)]) is None


def test_vertex_wear_weights_each_blended_sample_by_its_face_area():
    wear = VertexWear(BLACK, BaseCoat(WHITE, None, BLACK, None, 1.0), 1.0)
    faces = [(3, DARK_U), (1, LIGHT_U)]
    assert sample(faces, paint=wear, red=[1, 0]) == pytest.approx((0.25, 0.25, 0.25, 1.0))


def test_missing_vertex_colours_preserve_area_weights_in_the_fallback():
    wear = VertexWear(BLACK, None, 1.0, fallback=coat(reflection=False))
    faces = [(3, DARK_U), (1, LIGHT_U)]
    assert sample(faces, paint=wear) == pytest.approx((0.25, 0.25, 0.25, 1.0))
