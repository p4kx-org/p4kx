# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Shared paint detail for an inferred opaque surface in a package mesh."""

from __future__ import annotations

from collections import ChainMap
from collections.abc import Mapping
from dataclasses import replace

from .graph_spec import GraphSpec
from .material_graph import BuildContext, build_graph
from .material_model import Layer, MaterialDesc
from .material_panel import intact_panel_primary
from .material_panel_shading import PanelShading, panel_shading
from .package import Mesh

_PANEL_COUNT = 4


def _primary(desc: MaterialDesc, context: BuildContext) -> tuple[Layer, PanelShading] | None:
    if desc.no_draw or desc.palette or desc.two_sided:
        return None
    source = intact_panel_primary(desc, context)
    if not source or source.no_draw:
        return None
    coat = replace(desc.layers[0], gloss_mult=None, wear_tint=None)
    return coat, panel_shading(desc, context)


def _shared_coat(
    indices: object, mesh: Mesh, context: BuildContext,
) -> tuple[MaterialDesc, BuildContext] | None:
    # Blender IDPropertyArray implements the sequence protocol through indexed access.
    try:
        if isinstance(indices, Mapping) or len(indices) != _PANEL_COUNT:
            return None
        sources = tuple(indices)
    except TypeError:
        return None
    if any(type(i) is not int for i in sources):
        return None
    if len(set(sources)) != _PANEL_COUNT:
        return None
    by_index = {slot.index: slot.material for slot in mesh.materials}
    panels = [context.materials.get(by_index.get(i) or "") for i in sources]
    first = panels[0]
    if not first or not (shared := _primary(first, context)):
        return None
    if any(not panel or _primary(panel, context) != shared for panel in panels[1:]):
        return None
    coat, shading = shared
    layer = context.materials.get(coat.material or "")
    if not layer or not context.usable(layer).slot("diffuse"):
        return None
    if shading.detail_strength == 0.0:
        # The packed channel is data even after reducing the graph to one layer.
        colour = replace(layer, textures=tuple(t for t in layer.textures if t.usage != "detail"))
        context = replace(context, materials=ChainMap({layer.id: colour}, context.materials))
    return replace(
        first, layers=(coat,), layer_shares=(1.0,), parameters={},
        stated_vertex_colours=False, gen_mask=frozenset(),
    ), context


def shared_paint(
    indices: object, mesh: Mesh, context: BuildContext, roughness: float, metallic: float,
) -> GraphSpec | None:
    """Retains only the shared colour and normal paths, leaving the mesh finish intact."""
    coat = _shared_coat(indices, mesh, context)
    if not coat:
        return None
    graph = build_graph(*coat)
    if graph.warnings or not graph.linked("bsdf", "Base Color"):
        return None
    graph.properties.clear()
    graph.node("bsdf").inputs = {"Roughness": roughness, "Metallic": metallic}
    graph.links = [
        link for link in graph.links
        if link.target.key != "bsdf" or link.target.socket in {"Base Color", "Normal"}
    ]
    used = set()
    pending = ["output"]
    while pending:
        key = pending.pop()
        if key not in used:
            used.add(key)
            pending.extend(link.source.key for link in graph.links if link.target.key == key)
    graph.nodes = [node for node in graph.nodes if node.key in used]
    graph.links = [link for link in graph.links if link.target.key in used]
    return graph
