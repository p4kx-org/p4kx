# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Resolves unmasked finishes when a neutral layer lacks both colour maps."""

from __future__ import annotations

from .material_model import WHITE, Layer, MaterialDesc
from .material_surface import BuildContext, metal_share, unmasked_layer

Resolved = tuple[int, Layer, MaterialDesc]
COLOUR_MAPS = frozenset({"diffuse", "specular"})


def _image_path(file: str) -> bool:
    """Distinguishes archive references from engine tokens and refused paths."""
    path = file.strip().replace("\\", "/")
    if path.casefold().startswith("data/"):
        path = path.split("/", 1)[1]
    return (
        path.isprintable()
        and not path.startswith("$")
        and ":" not in path
        and all(part not in ("", ".", "..") for part in path.split("/"))
    )


def _missing_neutral_maps(source: MaterialDesc, context: BuildContext) -> bool:
    """Distinguishes unavailable colour maps from an intentionally plain layer."""
    if (
        source.shader.casefold() != "layer"
        or source.diffuse != WHITE or source.specular != WHITE
        or any(source.slot(role) for role in COLOUR_MAPS)
    ):
        return False
    maps = context.materials[source.id].textures
    return {slot.usage for slot in maps if _image_path(slot.file)} >= COLOUR_MAPS


def missing_primary_maps(parent: MaterialDesc, source: MaterialDesc, context: BuildContext) -> bool:
    """Identifies a single unpainted layer whose white multipliers carry no metal colour."""
    if len(parent.layers) != 1 or not unmasked_layer(parent, source):
        return False
    primary = parent.layers[0]
    return (
        primary.material == source.id
        and primary.name.casefold() == "primary"
        and primary.palette is None and parent.palette is None
        and primary.tint_colour in (None, WHITE)
        and parent.stencil is None and parent.alpha_test == 0.0
        and not context.materials.get(parent.id, parent).textures
        and _missing_neutral_maps(source, context)
    )


def intact_base(
    parent: MaterialDesc, resolved: list[Resolved], context: BuildContext
) -> tuple[Layer, MaterialDesc] | None:
    """Returns the dielectric primary finish beneath an unavailable neutral wear layer."""
    if len(parent.layers) != 2 or len(resolved) != 2:
        return None
    (_, primary, base), (_, secondary, trim) = resolved
    if not unmasked_layer(parent, base) or any(base.slot(role) for role in COLOUR_MAPS):
        return None
    paint = context.palette.entry(secondary.palette) if context.palette else None
    if paint and (paint.tint != WHITE or paint.specular != WHITE):
        return None
    finish = context.palette.entry(primary.palette) if context.palette else None
    if metal_share(finish.specular if finish else base.specular):
        return None
    authored = context.materials.get(parent.id, parent)
    if any(slot.usage in ("blend", "mask", "diffuse") for slot in authored.textures):
        return None
    if any(slot.usage in COLOUR_MAPS for slot in context.materials[base.id].textures):
        return None
    return (primary, base) if _missing_neutral_maps(trim, context) else None
