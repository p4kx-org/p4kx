# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Validates the mesh files used by the package before scene creation."""

from __future__ import annotations

from collections.abc import Iterable
from dataclasses import dataclass
from functools import lru_cache, partial
from pathlib import Path
from typing import TYPE_CHECKING

from .glb_material_slots import TileTint, ViewportFactor, bind_samples, collect_viewport_colours
from .glb_preflight import check_glb
from .manifest_fields import PackageError
from .material_panel import single_palette_tile
from .material_surface import BuildContext
from .material_tiles import illum_tile
from .package_paths import resolve_file
from .viewport_rgb_mask import rgb_mask_tint

if TYPE_CHECKING:
    from .package import Mesh, Package


@dataclass(frozen=True, slots=True)
class MeshProblem:
    """One mesh the preflight could not validate."""

    mesh_id: str
    detail: str

    def message(self) -> str:
        """Returns the package warning for this mesh."""
        return f"Mesh {self.mesh_id} could not be imported. {self.detail}"


@dataclass(frozen=True, slots=True)
class MeshPreflight:
    """Validated mesh paths, solid-view colours and import problems."""

    paths: dict[str, Path]
    problems: tuple[MeshProblem, ...]
    incomplete_counts: tuple[str, ...]
    viewport_colours: dict[str, dict[int, ViewportFactor]]


def preflight_meshes(package: Package) -> MeshPreflight:
    """Checks every mesh of a supported node without mutating Blender or the package."""
    wanted = {node.mesh for node in package.nodes if node.mesh is not None}
    return _preflight(package, wanted)


def preflight_all_meshes(package: Package) -> MeshPreflight:
    """Checks every mesh declared in the package."""
    return _preflight(package, package.meshes)


def _preflight(package: Package, mesh_ids: Iterable[str]) -> MeshPreflight:
    paths: dict[str, Path] = {}
    problems: list[MeshProblem] = []
    incomplete: list[str] = []
    colours: dict[str, dict[int, ViewportFactor]] = {}
    alpha = {texture.id: texture.alpha for texture in package.textures.values()}
    for mesh_id in sorted(mesh_ids):
        mesh = package.meshes[mesh_id]
        try:
            tints = _tile_tints(package, mesh, alpha)
            paths[mesh_id], counts_complete, colours[mesh_id] = _preflight_mesh(package.root, mesh, tints, package.cache)
            if not counts_complete:
                incomplete.append(mesh_id)
        except PackageError as error:
            problems.append(MeshProblem(mesh_id, str(error)))
    return MeshPreflight(paths, tuple(problems), tuple(incomplete), colours)


def _tile_tints(package: Package, mesh: Mesh, alpha: dict[str, str]) -> dict[int, TileTint]:
    """Binds plain GLB tile factors to their authored material slots."""
    palette = package.palettes.get(mesh.palette_id) if mesh.palette_id else None
    if mesh.rig is not None:
        return {}
    context = BuildContext(package.material_descriptions, palette, alpha, loadable=package.textures.__contains__)
    tints = {}
    for slot in mesh.materials:
        desc = context.materials.get(slot.material or "")
        if not desc:
            continue
        if palette and (paint := single_palette_tile(desc, context)):
            entry, _ = paint
            tints[slot.index] = TileTint(entry.tint, 0.0)
        elif tile := illum_tile(desc, context):
            tints[slot.index] = tile.plain
        elif tint := rgb_mask_tint(desc, context):
            tints[slot.index] = tint
    return tints


def _preflight_mesh(
    root: Path, mesh: Mesh, tile_tints: dict[int, TileTint], cache=None,
) -> tuple[Path, bool, dict[int, ViewportFactor]]:
    path = resolve_file(root, mesh.file)
    if not path.is_file():
        raise PackageError(f"{path.name} is missing or is not a regular file.")
    rig = mesh.rig
    verified_sha256 = None
    colours: dict[int, ViewportFactor] = {}
    if rig is not None and (mount_origins := rig.worn_mount_provenance) is not None:
        info = check_glb(path, inspect_json=partial(mount_origins.inspect, bones=rig.bones))
        mount_origins.check_artifact(path, info.bytes)
        verified_sha256 = mount_origins.sha256
    elif rig is None:
        @lru_cache(maxsize=1)
        def verify_mesh():
            return cache.matches(path, mesh.file)

        def inspect(document):
            collect_viewport_colours(colours, document, tile_tints=tile_tints)
            row = cache.meshes.get(mesh.id) if cache else None
            if (
                isinstance(row, dict) and mesh.file in cache.expected and row.get("sha256") == cache.expected[mesh.file]
            ):
                bindings = {m.index: m.material for m in mesh.materials}
                bind_samples(colours, document, row.get("slots"), bindings, verify_mesh)

        info = check_glb(path, inspect_json=inspect)
    else:
        info = check_glb(path)
    if rig is not None and rig.body_zones is not None:
        rig.body_zones.check_artifact(path, verified_sha256)
        rig.body_zones.check_glb(tuple(len(bindings) for bindings in info.primitive_bindings))
    if rig is None and info.material_slot_issue is not None:
        raise PackageError(f"{path.name}: {info.material_slot_issue}")
    if mesh.bytes and mesh.bytes != info.bytes:
        raise PackageError(f"{path.name}: GLB size does not match the manifest.")
    if info.geometry is not None:
        _check_count(path, "vertex", mesh.vertices, info.geometry.vertices)
        _check_count(path, "triangle", mesh.triangles, info.geometry.triangles)
    seen: set[int] = set()
    for material in mesh.materials:
        if material.index >= info.materials:
            raise PackageError(f"{path.name}: manifest material index {material.index} is out of range.")
        if material.index in seen:
            raise PackageError(f"{path.name}: manifest material index {material.index} is duplicated.")
        seen.add(material.index)
    counts_complete = (
        info.geometry is not None and mesh.vertices is not None and mesh.triangles is not None
    )
    return path, counts_complete, colours


def _check_count(path: Path, name: str, declared: int | None, actual: int) -> None:
    if declared is not None and declared != actual:
        raise PackageError(f"{path.name}: GLB {name} count {actual} differs from manifest count {declared}.")
