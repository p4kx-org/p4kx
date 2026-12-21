# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Solid samples must match the finish Blender actually resolved."""

from dataclasses import replace
from types import SimpleNamespace

import pytest

from p4kx_importer.glb_material_slots import ViewportFactor
from p4kx_importer.material_model import WHITE, BLACK, TextureSlot
from p4kx_importer.viewport_paint import TintedGlass, apply_sample
from p4kx_importer.viewport_samples import BaseCoat, VertexWear


def coat():
    return {
        "tint": list(WHITE), "diffuse": {"texture": "t0001", "tiling": [2, 1], "offset": [-0.5, 0]},
        "specular": list(BLACK), "reflection": None, "repeat": 1, "macro_map": None,
        "macro_repeat": 1, "detail": None, "cutoff": 0, "weight": 1, "detail_strength": 0.5,
    }


def base():
    slot = TextureSlot("TexSlot1", "paint", "diffuse", "t0001", (2, 1), (-0.5, 0))
    return BaseCoat(WHITE, slot, BLACK, None, 1.0)


def test_only_the_selected_recipe_can_supply_a_swatch():
    row = {"rgba": [0.2, 0.4, 0.6, 1], "paint": {"base": coat(), "wear": None, "strength": 0}}
    factor = ViewportFactor(WHITE, "opaque", 1, sample=row, verify_mesh=lambda: True)
    material = SimpleNamespace(diffuse_color=None)
    paint = base()
    assert not apply_sample(material, factor, None, {"t0001"}.__contains__)
    assert not apply_sample(material, factor, paint, set().__contains__)
    for different in (
        replace(paint, repeat=1.00000001), replace(paint, cutoff=1e-8), replace(paint, detail=paint.diffuse),
        replace(paint, tint=BLACK), replace(paint, diffuse=replace(paint.diffuse, offset=(0, 0))),
    ):
        assert not apply_sample(material, factor, different, {"t0001"}.__contains__)
    assert not apply_sample(material, replace(factor, verify_mesh=lambda: False), paint, {"t0001"}.__contains__)
    assert material.diffuse_color is None
    assert apply_sample(material, factor, paint, {"t0001"}.__contains__)
    assert material.diffuse_color == tuple(row["rgba"])
    row["paint"].update(wear=coat(), strength=0.25)
    assert not apply_sample(material, factor, paint, {"t0001"}.__contains__)
    assert apply_sample(material, factor, VertexWear(paint, paint, 0.25), {"t0001"}.__contains__)
    assert not apply_sample(material, factor, VertexWear(paint, paint, 0.5), {"t0001"}.__contains__)


@pytest.mark.parametrize(("film", "alpha"), [(True, 0.25), (False, 0.5)])
def test_only_film_uses_area_weighted_alpha(film, alpha):
    factor = ViewportFactor(WHITE, "blend", 0.5, sample={"paint": None, "rgba": [0.3, 0.4, 0.5, 0.25]}, verify_mesh=lambda: True)
    material = SimpleNamespace()
    assert apply_sample(material, factor, TintedGlass(factor, film), set().__contains__)
    assert material.diffuse_color == (0.3, 0.4, 0.5, alpha)
