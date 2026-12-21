# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Match a derived Solid colour to the resolved paint and verified package files."""

from collections.abc import Callable
from math import isclose

from .viewport_samples import BaseCoat, VertexWear


def _number(value, expected):
    return type(value) in (float, int) and abs(value) <= 1e38 and isclose(value, expected, rel_tol=1e-7)


def _vector(value, expected):
    return (
        isinstance(value, list) and len(value) == len(expected)
        and all(_number(v, e) for v, e in zip(value, expected))
    )


def _map(value, slot, verified):
    if slot is None:
        return value is None
    return (
        isinstance(value, dict) and value.get("texture") == slot.texture
        and _vector(value.get("tiling"), slot.tiling) and tuple(value["tiling"]) == slot.tiling
        and _vector(value.get("offset"), slot.offset) and tuple(value["offset"]) == slot.offset
        and verified(slot.texture)
    )


def _coat(value, coat, verified):
    if not isinstance(value, dict) or not isinstance(coat, BaseCoat):
        return False
    return (
        _vector(value.get("tint"), coat.tint) and _vector(value.get("specular"), coat.specular)
        and _map(value.get("macro_map"), coat.macro, verified)
        and all(_map(value.get(key), getattr(coat, key), verified) for key in ("diffuse", "reflection", "detail"))
        and all(_number(value.get(key), getattr(coat, key)) for key in (
            "repeat", "macro_repeat", "weight", "detail_strength",
        ))
        and value["repeat"] == coat.repeat and value["macro_repeat"] == coat.macro_repeat
        and type(value.get("cutoff")) in (float, int) and value["cutoff"] == coat.cutoff
    )


def sampled_colour(row: dict, paint: BaseCoat | VertexWear, verified: Callable[[str], bool]):
    """Use only the exact mapped finish selected by the shader and coverage logic."""
    recipe = row.get("paint")
    if not isinstance(recipe, dict) or row["rgba"][3] != 1:
        return None
    if isinstance(paint, VertexWear):
        if not _number(recipe.get("strength"), paint.strength) or not _coat(recipe.get("wear"), paint.layer, verified):
            return None
        paint = paint.base
    elif recipe.get("wear") is not None or not _number(recipe.get("strength"), 0):
        return None
    return tuple(row["rgba"]) if _coat(recipe.get("base"), paint, verified) else None
