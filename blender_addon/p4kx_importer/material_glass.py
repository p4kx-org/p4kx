# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""The glass family of the material mapping: Base Color and tinted transparency (ADR-0258, ADR-0282)."""

from __future__ import annotations

from .graph_spec import GraphBuilder, Ref
from .material_model import WHITE, Colour, MaterialDesc
from .material_surface import (
    GLASS_BSDF_SHARE,
    PER_VERTEX_TINT,
    TINT_STRENGTH,
    BuildContext,
    reads_vertex_colours,
    vertex_tint,
)

FILM_FLAGS = frozenset({"THIN_FILM", "USE_TINT_PALETTE", PER_VERTEX_TINT})
# glTF glass coverage per face before the vertex alpha is applied.
FILM_ALPHA = 0.3


class GlassSurface:
    """Mixin of the mapping: the parts that only glass has."""

    desc: MaterialDesc
    context: BuildContext
    builder: GraphBuilder

    def _glass_inputs(self, colour: Ref | Colour) -> tuple[Ref | Colour, Ref | None]:
        """Returns the tinted glass colour and vertex coverage for active palette films."""
        desc, b = self.desc, self.builder
        tinted_film = False
        if desc.palette == "glass" and self.context.palette:
            given = desc.number(TINT_STRENGTH)
            strength = 1.0 if given is None else min(max(given, 0.0), 1.0)
            colour = self.context.palette.glass
            if strength < 1.0:
                r, g, bl = colour
                colour = (1.0 - strength * (1.0 - r), 1.0 - strength * (1.0 - g), 1.0 - strength * (1.0 - bl))
            tinted_film = (
                colour != WHITE
                and FILM_FLAGS.issubset(desc.gen_mask)
                and "REFRACTION" not in desc.gen_mask
                and (desc.number("ThinFilmStrength") or 0.0) > 0.0
                and desc.alpha_test == 0.0
            )
        if not reads_vertex_colours(desc):
            return colour, None
        tinted, alpha = vertex_tint(b, colour)
        return tinted, alpha if tinted_film else None

    def _glass_surface(
        self, bsdf: str, colour: Ref | Colour, opacity: Ref | float | None, film_alpha: Ref | None
    ) -> Ref:
        """Uses vertex coverage on tinted films and transparent tint on ordinary glass."""
        b = self.builder
        if film_alpha is not None and opacity is None:
            # Consecutive film faces would multiply the dark tint twice and obscure the frame.
            b.put(bsdf, "Alpha", b.math("MULTIPLY", film_alpha, FILM_ALPHA))
            return Ref(bsdf, "BSDF")
        b.spec.node(bsdf).inputs["Transmission Weight"] = 1.0
        b.spec.node(bsdf).inputs["IOR"] = 1.45
        tint = b.add("ShaderNodeBsdfTransparent")
        b.put(tint, "Color", colour)
        glass = b.add("ShaderNodeMixShader", inputs={"Fac": GLASS_BSDF_SHARE})
        b.link(Ref(tint, "BSDF"), glass, 1)
        b.link(Ref(bsdf, "BSDF"), glass, 2)
        if opacity is None:
            return Ref(glass, "Shader")
        clear = b.add("ShaderNodeBsdfTransparent")
        faded = b.add("ShaderNodeMixShader")
        b.put(faded, "Fac", opacity)
        b.link(Ref(clear, "BSDF"), faded, 1)
        b.link(Ref(glass, "Shader"), faded, 2)
        return Ref(faded, "Shader")


__all__ = ["GlassSurface"]
