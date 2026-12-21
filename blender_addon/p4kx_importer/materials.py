# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Builds the Blender materials of an imported mesh from the package's descriptions (ADR-0100).

The mapping from a description to nodes is ``material_graph``; this module only creates what that
mapping describes, and the basic setup for materials without a description.
"""

from __future__ import annotations

from collections.abc import Iterable
from typing import Any

import bpy

from .glb_material_slots import ViewportFactor
from .graph_groups import group_spec
from .graph_spec import GraphSpec, Socket
from .image_pixels import has_unused_detail_red, minimum_alpha
from .material_graph import BuildContext, build_graph, transparent_surface
from .material_inferred import shared_paint
from .material_basic import basic_description
from .material_model import Palette
from .material_pairing import INDEX_PROPERTY, index_of, pair_by_index
from .material_panel import opaque_macro_maps
from .package import Mesh, Package, PackageError, Texture, resolve_file
from .package_digests import file_sha256
from .viewport_paint import TintedGlass, apply_sample, fill_glass_colours, viewport_paint
from .viewport_samples import BaseCoat, VertexWear, fill_viewport_colours

_COLOUR_SPACE_NAMES = {
    "srgb": "sRGB",
    "linear": "Non-Color",
    "data": "Non-Color",
    "linear_colour": "Linear Rec.709",
}
_ALPHA_MODES = {"opacity": "STRAIGHT", "smoothness": "CHANNEL_PACKED", "none": "NONE"}
_COLUMN = 280.0
_ROW = 260.0


class ImageCache:
    """Loads each texture of a package once and sets its colour space and alpha handling."""

    def __init__(self, package: Package) -> None:
        self._package = package
        descriptions = package.material_descriptions.values()
        self._packed = opaque_macro_maps(descriptions)
        # Mask and tattoo channels must survive sampling independently of coverage.
        self._packed.update(
            slot.texture
            for desc in descriptions
            for slot in desc.textures
            if slot.texture and (
                desc.shader.casefold() in ("eye", "hairpbr")
                or (desc.shader.casefold() == "humanskin_v2" and slot.slot in {
                    "TexSlot5", "TexSlot9", "TexSlot10", "TexSlot13", "TexSlot14", "TexSlot15",
                })
            )
        )
        self._images: dict[str, bpy.types.Image | None] = {}
        self._minimum_alpha: dict[str, float | None] = {}
        self._unused_detail_red: dict[str, bool] = {}
        self._verified: dict[str, bool] = {}
        self._existing = set(bpy.data.images) if package.cache else set()

    def get(self, texture_id: str) -> bpy.types.Image | None:
        """Returns the image of a texture, or ``None`` when its file cannot be loaded."""
        if texture_id not in self._images:
            texture = self._package.textures.get(texture_id)
            self._images[texture_id] = self._load(texture) if texture else None
        return self._images[texture_id]

    def loads(self, texture_id: str) -> bool:
        """Returns whether the file of a texture loads; loads it on the first call."""
        return self.get(texture_id) is not None

    def verified(self, texture_id: str) -> bool:
        """Check only the PNGs whose statistics or samples are requested."""
        if texture_id not in self._verified:
            self._verified[texture_id] = self._verify(texture_id)
        return self._verified[texture_id]

    def _verify(self, texture_id: str) -> bool:
        cache = self._package.cache
        facts = cache.textures.get(texture_id) if cache else None
        image = self.get(texture_id) if facts else None
        if image is None or image in self._existing or image.is_dirty or image.is_float:
            return False
        texture = self._package.textures[texture_id]
        try:
            path = resolve_file(self._package.root, texture.file)
        except (OSError, PackageError):
            return False
        if tuple(image.size) != facts.dimensions or not cache.matches(path, texture.file):
            return False
        self._minimum_alpha[texture_id] = facts.minimum
        self._unused_detail_red[texture_id] = facts.unused_red
        return True

    def lowest_opacity(self, texture_id: str) -> float | None:
        """Caches the minimum image alpha independently of material-specific cutoffs."""
        if texture_id not in self._minimum_alpha and not self.verified(texture_id):
            image = self.get(texture_id)
            self._minimum_alpha[texture_id] = minimum_alpha(image) if image is not None else None
        return self._minimum_alpha[texture_id]

    def unused_detail_red(self, texture_id: str) -> bool:
        """Checks a packed data map once across all paint bindings in the package."""
        if texture_id not in self._unused_detail_red and not self.verified(texture_id):
            texture = self._package.textures.get(texture_id)
            image = self.get(texture_id) if texture and texture.encoding == "data" else None
            self._unused_detail_red[texture_id] = image is not None and has_unused_detail_red(image)
        return self._unused_detail_red[texture_id]

    def _load(self, texture: Texture) -> bpy.types.Image | None:
        try:
            path = resolve_file(self._package.root, texture.file)
            if texture.format == "dds" and (
                path.stat().st_size != texture.byte_length or file_sha256(path) != texture.sha256
            ):
                raise PackageError("DDS file differs from its package byte binding.")
            image = bpy.data.images.load(str(path), check_existing=True)
            if texture.format == "dds":
                pixels = image.pixels[:4]
                if len(pixels) != 4 or tuple(image.size) != texture.dimensions or not image.has_data:
                    raise PackageError("Blender cannot decode the declared DDS mip.")
        except (OSError, PackageError, RuntimeError):
            self._package.warnings.append(f"Texture {texture.id} could not be loaded.")
            return None
        image.colorspace_settings.name = _COLOUR_SPACE_NAMES[texture.encoding or texture.colour_space]
        # Cycles otherwise multiplies RGB by the unused alpha of a straight image.
        packed = texture.alpha == "opacity" and texture.id in self._packed
        image.alpha_mode = "CHANNEL_PACKED" if packed else _ALPHA_MODES[texture.alpha]
        return image


def apply_materials(
    created: Iterable[bpy.types.Material],
    package: Package,
    mesh: Mesh,
    images: ImageCache,
    viewport_colours: dict[int, ViewportFactor],
    objects: Iterable[bpy.types.Object],
) -> None:
    """Builds the node trees of the glTF materials one mesh import created.

    Every material with the same ``p4kx_index`` receives its slot's node graph. Unindexed
    materials use the legacy name pairing. Slots without a description use their textures
    on the basic material graph when available.
    """
    materials = {material.name: material for material in created}
    for material in materials.values():
        if material.get("p4kx_static_overlay") is True:
            build_tree(material, transparent_surface(), images)
    pairs = pair_by_index(
        [(entry.index, entry.name) for entry in mesh.materials],
        [(name, index_of(m.get(INDEX_PROPERTY))) for name, m in materials.items()],
    )
    context = _context(
        package, images, package.palettes.get(mesh.palette_id) if mesh.palette_id else None
    )
    coats: dict[bpy.types.Material, BaseCoat | VertexWear] = {}
    glass: dict[bpy.types.Material, TintedGlass] = {}
    for entry in mesh.materials:
        description = package.material_descriptions.get(entry.material or "")
        names = []
        for name in pairs.get(entry.index, ()):
            material = materials[name]
            if material.get("p4kx_static_overlay") is True or material.get("p4kx_inferred_colour") is True:
                if material.get("p4kx_inferred_colour") is True:
                    _apply_inferred(material, mesh, context, images)
                if description is not None:
                    material["p4kx_material"] = description.id
            else:
                names.append(name)
        if not names:
            continue
        if description is not None:
            spec = build_graph(description, context)
        elif entry.textures:
            spec = build_graph(basic_description(entry, package), _context(package, images))
        else:
            continue
        factor = viewport_colours.get(entry.index) if description is not None else None
        for name in names:
            material = materials[name]
            translated = False
            if description is not None and package.programs is not None:
                from .compiled.material import apply
                translated = apply(package, images, material, description, context.palette)
            if translated:
                _settings(material, spec)
            else:
                for warning in spec.warnings:
                    if warning not in package.warnings:
                        package.warnings.append(warning)
                build_tree(material, spec, images)
            if factor is None or index_of(material.get(INDEX_PROPERTY)) != entry.index:
                continue
            paint = viewport_paint(material, description, context, spec, factor)
            if len(names) == 1 and factor.sample and apply_sample(material, factor, paint, images.verified):
                continue
            if isinstance(paint, (BaseCoat, VertexWear)):
                coats[material] = paint
            elif isinstance(paint, TintedGlass):
                glass[material] = paint
    fill_viewport_colours(objects, coats, images.get)
    fill_glass_colours(objects, glass)


def _apply_inferred(
    material: bpy.types.Material, mesh: Mesh, context: BuildContext, images: ImageCache,
) -> None:
    sources = material.get("p4kx_panel_sources")
    if sources is None or material.node_tree is None:
        return
    nodes = material.node_tree.nodes
    shader = next((node for node in nodes if node.type == "BSDF_PRINCIPLED"), None)
    if shader is None:
        return
    roughness = shader.inputs["Roughness"]
    metallic = shader.inputs["Metallic"]
    if roughness.is_linked or metallic.is_linked:
        return
    graph = shared_paint(sources, mesh, context, roughness.default_value, metallic.default_value)
    if graph is not None:
        build_tree(material, graph, images)


def build_tree(material: bpy.types.Material, spec: GraphSpec, images: ImageCache) -> None:
    """Replaces the node tree of ``material`` with the nodes and links of ``spec``."""
    if material.node_tree is None:
        material.use_nodes = True
    tree = material.node_tree
    tree.nodes.clear()
    _populate(tree, spec, images)
    _settings(material, spec)


def _settings(material, spec):
    material.use_backface_culling = not spec.two_sided
    material.surface_render_method = "BLENDED" if spec.alpha_mode == "blend" else "DITHERED"
    for name, value in spec.properties.items():
        material[name] = value


def ensure_group(name: str, images: ImageCache) -> bpy.types.ShaderNodeTree:
    """Returns the shared node group ``name``, creating it on the first use in the file."""
    group = bpy.data.node_groups.get(name)
    if group is not None:
        return group
    spec = group_spec(name)
    group = bpy.data.node_groups.new(name, "ShaderNodeTree")
    for socket_name, socket_type, default in spec.inputs:
        item = group.interface.new_socket(socket_name, in_out="INPUT", socket_type=socket_type)
        item.default_value = default
    for socket_name, socket_type in spec.outputs:
        group.interface.new_socket(socket_name, in_out="OUTPUT", socket_type=socket_type)
    _populate(group, spec.graph, images)
    return group


def _populate(tree: bpy.types.NodeTree, spec: GraphSpec, images: ImageCache) -> None:
    nodes: dict[str, bpy.types.Node] = {}
    for node_spec in spec.nodes:
        node = tree.nodes.new(node_spec.kind)
        for name, value in node_spec.props.items():
            setattr(node, name, value)
        if node_spec.texture:
            node.image = images.get(node_spec.texture)
        if node_spec.group:
            node.node_tree = ensure_group(node_spec.group, images)
        nodes[node_spec.key] = node
    for node_spec in spec.nodes:
        for socket, value in node_spec.inputs.items():
            _set_default(_socket(nodes[node_spec.key].inputs, socket), value)
        if node_spec.u_per_second is not None:
            _scroll_u(nodes[node_spec.key].inputs["Location"], node_spec.u_per_second)
    for link in spec.links:
        source = _socket(nodes[link.source.key].outputs, link.source.socket)
        target = _socket(nodes[link.target.key].inputs, link.target.socket)
        tree.links.new(source, target)
    _layout(nodes, spec)


def _scroll_u(location: bpy.types.NodeSocket, speed: float) -> None:
    """Drives the U offset in scene seconds from the first frame."""
    origin = float(location.default_value[0])
    driver = location.driver_add("default_value", 0).driver
    driver.type = "SCRIPTED"
    for name, path in (("start", "frame_start"), ("base", "render.fps_base"), ("fps", "render.fps")):
        variable = driver.variables.new()
        variable.name = name
        variable.type = "CONTEXT_PROP"
        target = variable.targets[0]
        target.context_property = "ACTIVE_SCENE"
        target.data_path = path
    # Only numeric literals enter the simple expression, never package text.
    driver.expression = f"{origin!r} + (frame - start) * base / fps * {float(speed)!r}"


def _socket(sockets: Any, selector: Socket) -> bpy.types.NodeSocket:
    if isinstance(selector, int):
        return sockets[selector]
    for socket in sockets:
        if socket.name == selector and socket.enabled:
            return socket
    return sockets[selector]


def _set_default(socket: bpy.types.NodeSocket, value: Any) -> None:
    current = getattr(socket, "default_value", None)
    if isinstance(value, tuple) and current is not None and hasattr(current, "__len__"):
        size = len(current)
        value = (*value, 1.0)[:size] if size == 4 else value[:size]
    try:
        socket.default_value = value
    except (TypeError, ValueError):
        return


def _layout(nodes: dict[str, bpy.types.Node], spec: GraphSpec) -> None:
    depth = dict.fromkeys(nodes, 0)
    for _ in range(len(nodes)):
        changed = False
        for link in spec.links:
            wanted = depth[link.source.key] + 1
            if depth[link.target.key] < wanted:
                depth[link.target.key] = wanted
                changed = True
        if not changed:
            break
    rows: dict[int, int] = {}
    for key, node in nodes.items():
        column = depth[key]
        row = rows.get(column, 0)
        rows[column] = row + 1
        node.location = (column * _COLUMN, -row * _ROW)


def _context(package: Package, images: ImageCache, palette: Palette | None = None) -> BuildContext:
    return BuildContext(
        package.material_descriptions,
        palette,
        {texture.id: texture.alpha for texture in package.textures.values()},
        images.loads,
        {
            texture.id: texture.ddna.smoothness
            for texture in package.textures.values()
            if texture.ddna is not None
        },
        images.lowest_opacity,
        images.unused_detail_red,
    )
