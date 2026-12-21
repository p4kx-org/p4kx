# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Reading and validating a P4KX Blender package (``scene.json``) without Blender.

Everything in a package is untrusted input: this module checks the format name, the version,
the fields it relies on and every file reference, and never executes anything from the package.
"""

from __future__ import annotations

import json
import re
from dataclasses import dataclass, field, replace
from itertools import chain
from pathlib import Path
from typing import Any

from . import collision_helpers as collisions
from . import ddna_pair, material_source, palette_provenance, scene_provenance
from . import glb_preflight as _glb_preflight
from . import package_paths as _package_paths
from .body_zones import VERSION as BODY_ZONES_VERSION
from .manifest_fields import (
    PackageError,
    PackageTooNewError,
    Quaternion,
    Vector3,
    read_array,
    read_object,
    read_text,
    report_texture_issues,
)
from .material_model import MaterialDesc, Palette, parse_materials, parse_palettes
from .node_model import Node, parse_nodes
from .package_digests import is_sha256
from .import_cache import Cache, verified_cache
from .compiled import Programs, load as load_programs
from . import environment
from .rig_model import Rig, RigError, parse_rig
from .soc_scene import parse_ref as parse_soc_ref

check_glb = _glb_preflight.check_glb
resolve_file = _package_paths.resolve_file
require_exact_asset_case = _package_paths.require_exact_asset_case

FORMAT_NAME = "p4kx-blender-package"
SUPPORTED_MAJOR = 1
SUPPORTED_MINOR = 27
MANIFEST_NAME = "scene.json"
MAX_MANIFEST_BYTES = 64 * 1024 * 1024
BLENDER_NAME_BYTES = 63

_VERSION = re.compile(r"^([0-9]+)\.([0-9]+)$")
_MESH_ID = re.compile(r"^m[0-9]{4,}$")
_TEXTURE_ID = re.compile(r"^t[0-9]{4,}$")
_MESH_FILE = re.compile(r"^meshes/m[0-9]{4,}\.glb$")
_TEXTURE_FILE = re.compile(r"^textures/t[0-9]{4,}\.(png|dds)$")
_ROLES = ("diffuse", "normal", "specular")
_COLOUR_SPACES = frozenset({"srgb", "linear"})
_TEXTURE_ENCODINGS = frozenset({"srgb", "linear_colour", "data"})
_ALPHA_MEANINGS = frozenset({"none", "opacity", "smoothness"})

@dataclass(frozen=True, slots=True)
class MeshMaterial:
    """A material of a mesh file and the texture ids written for it."""

    index: int
    name: str
    textures: dict[str, str]
    material: str | None = None


@dataclass(frozen=True, slots=True)
class Mesh:
    """One GLB file of the package."""

    id: str
    file: str
    materials: tuple[MeshMaterial, ...]
    palette_id: str | None = None
    rig: Rig | None = None
    bytes: int | None = None
    vertices: int | None = None
    triangles: int | None = None
    vertex_map: str | None = None


@dataclass(frozen=True, slots=True)
class Texture:
    """One PNG or DDS texture file of the package."""

    id: str
    file: str
    colour_space: str
    alpha: str
    encoding: str | None = None
    format: str = "png"
    dimensions: tuple[int, int] | None = None
    byte_length: int | None = None
    sha256: str | None = None
    ddna: ddna_pair.Pair | None = None
    dds_pixel_format: str | None = None
    dds_mip: int | None = None


@dataclass(slots=True)
class Package:
    """A validated package: the nodes this add-on understands and the files they use."""

    root: Path
    version: tuple[int, int]
    entity_name: str
    nodes: list[Node]
    meshes: dict[str, Mesh]
    textures: dict[str, Texture]
    warnings: list[str] = field(default_factory=list)
    material_descriptions: dict[str, MaterialDesc] = field(default_factory=dict)
    palettes: dict[str, Palette] = field(default_factory=dict)
    authored_soc: str | None = None
    collision_helpers: str | None = None
    material_sources: dict[int, str] = field(default_factory=dict)
    cache: Cache | None = None
    programs: Programs | None = None
    shader_graphs: bool = False
    system_sky: environment.Sky | None = None


def load_package(location: Path) -> Package:
    """Reads and validates the package at ``location``, a package folder or its ``scene.json``."""
    manifest_path = location / MANIFEST_NAME if location.is_dir() else location
    if manifest_path.name != MANIFEST_NAME:
        raise PackageError(f"Select the {MANIFEST_NAME} of a package, not {manifest_path.name}.")
    try:
        size = manifest_path.stat().st_size
    except OSError as error:
        raise PackageError(f"Cannot read {manifest_path}: {error.strerror}.") from error
    if size > MAX_MANIFEST_BYTES:
        raise PackageError(f"{MANIFEST_NAME} is larger than {MAX_MANIFEST_BYTES} bytes.")
    try:
        raw = manifest_path.read_bytes()
        data = json.loads(raw.decode("utf-8"))
    except (OSError, RecursionError, ValueError) as error:
        raise PackageError(f"{MANIFEST_NAME} is not valid JSON: {error}") from error
    package = parse_manifest(data, manifest_path.parent)
    assets = chain(package.meshes.values(), package.textures.values())
    maps = (mesh.vertex_map for mesh in package.meshes.values() if mesh.vertex_map is not None)
    require_exact_asset_case(package.root, chain((asset.file for asset in assets), maps, package.material_sources.values()))
    package.cache = verified_cache(package, data, raw)
    package.programs = load_programs(package, data, raw)
    package.shader_graphs = data.get("shader_graphs") == "shader-graphs.json"
    package.system_sky = environment.read(package, data, raw)
    return package


def parse_manifest(data: object, root: Path) -> Package:
    """Validates a decoded ``scene.json`` and returns the package, or raises ``PackageError``."""
    manifest = read_object(data, MANIFEST_NAME)
    if manifest.get("format") != FORMAT_NAME:
        raise PackageError(f"Not a P4KX Blender package: format is not {FORMAT_NAME}.")
    version, warnings = _check_version(manifest.get("version"))
    _check_coordinates(read_object(manifest.get("coordinates"), "coordinates"))
    textures = _parse_textures(read_array(manifest.get("textures"), "textures"), version, warnings)
    ddna_pair.validate_pairs(textures)
    meshes = _parse_meshes(read_array(manifest.get("meshes"), "meshes"), textures, version)
    nodes = parse_nodes(
        manifest.get("nodes"), {mesh_id: mesh.rig is not None for mesh_id, mesh in meshes.items()}, warnings
    )
    palette_provenance.validate(manifest.get("palette_provenance"), manifest)
    scene_provenance.validate(manifest)
    report_texture_issues(manifest, warnings)
    return Package(
        root=root,
        version=version,
        entity_name=_entity_name(manifest),
        nodes=nodes,
        meshes=meshes,
        textures=textures,
        warnings=warnings,
        material_descriptions=parse_materials(manifest.get("materials"), warnings),
        palettes=parse_palettes(manifest.get("palettes"), warnings),
        authored_soc=parse_soc_ref(manifest.get("authored_soc")),
        collision_helpers=collisions.parse_ref(manifest.get("collision_helpers"), version[1]),
        material_sources=material_source.parse_refs(manifest.get("material_libraries")),
    )


def blender_name(name: str, limit: int = BLENDER_NAME_BYTES) -> str:
    """Shortens ``name`` to at most ``limit`` UTF-8 bytes without splitting a character."""
    encoded = name.encode("utf-8")
    if len(encoded) <= limit:
        return name
    return encoded[:limit].decode("utf-8", errors="ignore")


def gltf_to_blender_vector(vector: Vector3) -> Vector3:
    """Converts a glTF (Y up) vector to Blender's Z-up axes."""
    x, y, z = vector
    return (x, -z, y)


def gltf_to_blender_scale(scale: Vector3) -> Vector3:
    """Converts a glTF scale to Blender's axes: the Y and Z factors swap."""
    x, y, z = scale
    return (x, z, y)


def gltf_to_blender_quaternion(rotation: Quaternion) -> Quaternion:
    """Converts a glTF quaternion ``[x, y, z, w]`` to Blender's ``(w, x, y, z)`` in Z-up axes."""
    x, y, z, w = rotation
    return (w, x, -z, y)


def pair_materials(manifest_names: list[tuple[int, str]], blender_names: list[str]) -> dict[int, str]:
    """Pairs manifest materials with the Blender materials one GLB import created.

    Blender suffixes a repeated name with ``.001``; the pairing strips that suffix when the bare
    name is one the manifest knows, then matches equal names in order of index and of name.
    """
    manifest_names = [(index, blender_name(name)) for index, name in manifest_names]
    known = {name for _, name in manifest_names}
    groups: dict[str, list[str]] = {}
    for blender_name_ in sorted(blender_names):
        stripped = re.sub(r"\.[0-9]{3}$", "", blender_name_)
        base = stripped if stripped in known and blender_name_ not in known else blender_name_
        groups.setdefault(base, []).append(blender_name_)
    pairs: dict[int, str] = {}
    for index, name in sorted(manifest_names):
        candidates = groups.get(name)
        if candidates:
            pairs[index] = candidates.pop(0)
    return pairs


def _check_version(value: object) -> tuple[tuple[int, int], list[str]]:
    match = _VERSION.fullmatch(value) if isinstance(value, str) else None
    if match is None:
        raise PackageError("The package version is missing or not <major>.<minor>.")
    major, minor = int(match.group(1)), int(match.group(2))
    if major > SUPPORTED_MAJOR:
        raise PackageTooNewError(
            f"This package has format version {major}.{minor}, but this add-on reads "
            f"version {SUPPORTED_MAJOR}.x. Update the P4KX Blender add-on to the one that "
            "ships with your P4KX release."
        )
    if major < SUPPORTED_MAJOR:
        raise PackageError(f"Package format version {major}.{minor} is not supported.")
    warnings: list[str] = []
    if minor > SUPPORTED_MINOR:
        warnings.append(
            f"The package has format version {major}.{minor}, newer than the "
            f"{SUPPORTED_MAJOR}.{SUPPORTED_MINOR} this add-on reads: parts of it are ignored. "
            "Update the P4KX Blender add-on."
        )
    return (major, minor), warnings


def _check_coordinates(coordinates: dict[str, Any]) -> None:
    if coordinates.get("basis") != "gltf_y_up":
        raise PackageError("The package uses a coordinate basis this add-on does not know.")
    if coordinates.get("unit") != "metre":
        raise PackageError("The package uses a length unit this add-on does not know.")


def _entity_name(manifest: dict[str, Any]) -> str:
    source = manifest.get("source")
    entity = source.get("entity") if isinstance(source, dict) else None
    name = entity.get("class_name") if isinstance(entity, dict) else None
    return name if isinstance(name, str) and name else "P4KX package"


def _parse_textures(
    items: list[Any], version: tuple[int, int], warnings: list[str]
) -> dict[str, Texture]:
    textures: dict[str, Texture] = {}
    for position, item in enumerate(items):
        where = f"textures[{position}]"
        entry = read_object(item, where)
        texture_id = read_text(entry, "id", where)
        if not _TEXTURE_ID.fullmatch(texture_id):
            raise PackageError(f"{where}: id {texture_id!r} is not a texture id.")
        if texture_id in textures:
            raise PackageError(f"{where}: duplicate texture id {texture_id}.")
        image_format = entry.get("format")
        if image_format != "png" and (image_format != "dds" or version < (1, 14)):
            warnings.append(f"Texture {texture_id} has a format this add-on does not read.")
            continue
        file = read_text(entry, "file", where)
        matched = _TEXTURE_FILE.fullmatch(file)
        if not matched or matched.group(1) != image_format:
            raise PackageError(f"{where}: file {file!r} does not match its texture format.")
        colour_space = read_text(entry, "colour_space", where)
        alpha = read_text(entry, "alpha", where)
        if colour_space not in _COLOUR_SPACES or alpha not in _ALPHA_MEANINGS:
            warnings.append(f"Texture {texture_id} has a colour space or alpha this add-on does not know.")
            continue
        encoding = entry.get("encoding")
        if encoding is not None and (
            not isinstance(encoding, str) or encoding not in _TEXTURE_ENCODINGS
        ):
            warnings.append(f"Texture {texture_id} has an unknown input encoding.")
            encoding = None
        pair = ddna_pair.pairing(entry, where, version)
        if pair is not None and image_format != "dds":
            raise PackageError(f"{where}: a DDNA pair must use DDS.")
        if image_format == "dds":
            textures[texture_id] = _parse_dds_texture(
                                entry,
                where,
                Texture(texture_id, file, colour_space, alpha, encoding, ddna=pair),
            )
        else:
            textures[texture_id] = Texture(texture_id, file, colour_space, alpha, encoding)
    return textures


def _parse_dds_texture(entry: dict[str, Any], where: str, texture: Texture) -> Texture:
    if texture.file != f"textures/{texture.id}.dds" or entry.get("dds_fallback") is not None:
        raise PackageError(f"{where}: invalid DDS texture identity or fallback.")
    asset = read_object(entry.get("dds_asset"), f"{where}.dds_asset")
    artifact = read_object(asset.get("artifact"), f"{where}.dds_asset.artifact")
    digest = artifact.get("sha256")
    byte_length = artifact.get("byteLength")
    width, height = entry.get("width"), entry.get("height")
    if not is_sha256(digest) or not _valid_dds_length(byte_length):
        raise PackageError(f"{where}: invalid DDS artifact digest or byte length.")
    if type(width) is not int or type(height) is not int or min(width, height) < 1:
        raise PackageError(f"{where}: invalid DDS texture dimensions.")
    original = asset.get("dds")
    normalized = original.get("normalized") if isinstance(original, dict) else None
    pixel_format = normalized.get("format") if isinstance(normalized, dict) else None
    mip = asset.get("mip_level")
    return replace(
        texture,
        format="dds",
        dimensions=(width, height),
        byte_length=int(byte_length),
        sha256=digest,
        dds_pixel_format=pixel_format if isinstance(pixel_format, str) else None,
        dds_mip=mip if type(mip) is int and mip >= 0 else None,
    )


def _valid_dds_length(value: object) -> bool:
    return (
        isinstance(value, str)
        and 1 <= len(value) <= 20
        and value.isascii()
        and value.isdecimal()
        and value[0] != "0"
        and int(value) <= (1 << 64) - 1
    )


def _parse_meshes(
    items: list[Any], textures: dict[str, Texture], version: tuple[int, int]
) -> dict[str, Mesh]:
    meshes: dict[str, Mesh] = {}
    for position, item in enumerate(items):
        where = f"meshes[{position}]"
        entry = read_object(item, where)
        mesh_id = read_text(entry, "id", where)
        if not _MESH_ID.fullmatch(mesh_id):
            raise PackageError(f"{where}: id {mesh_id!r} is not a mesh id.")
        if mesh_id in meshes:
            raise PackageError(f"{where}: duplicate mesh id {mesh_id}.")
        file = read_text(entry, "file", where)
        if not _MESH_FILE.fullmatch(file):
            raise PackageError(f"{where}: file {file!r} is not a package mesh path.")
        materials = tuple(
            _parse_material(material, f"{where}.materials[{slot}]", textures)
            for slot, material in enumerate(read_array(entry.get("materials"), f"{where}.materials"))
        )
        palette_id = entry.get("palette_id")
        rig = _rig(entry.get("rig"), f"{where}.rig", version)
        if rig is not None and rig.worn_mount_provenance is not None:
            rig.worn_mount_provenance.check_mesh(file, version)
        meshes[mesh_id] = Mesh(
            mesh_id,
            file,
            materials,
            palette_id if isinstance(palette_id, str) else None,
            rig,
            _mesh_count(entry, "bytes", where),
            _mesh_count(entry, "vertices", where),
            _mesh_count(entry, "triangles", where),
            _vertex_map(entry.get("vertex_map"), file, version, where),
        )
    return meshes


def _vertex_map(value: Any, glb: str, version: tuple[int, int], where: str) -> str | None:
    if value is None:
        return None
    if version < (1, 19) or value != glb.removesuffix(".glb") + ".vertex-map.jsonl":
        raise PackageError(f"{where}: invalid mesh vertex map path or format version.")
    return value


def _mesh_count(entry: dict[str, Any], key: str, where: str) -> int | None:
    value = entry.get(key)
    if value is not None and (type(value) is not int or value < 0):
        raise PackageError(f"{where}: {key} is not a non-negative integer.")
    return value


def _parse_material(item: Any, where: str, textures: dict[str, Texture]) -> MeshMaterial:
    entry = read_object(item, where)
    index = entry.get("index")
    if not isinstance(index, int) or isinstance(index, bool) or index < 0:
        raise PackageError(f"{where}: index is not a non-negative integer.")
    named = read_object(entry.get("textures"), f"{where}.textures")
    used = {
        role: texture_id
        for role in _ROLES
        if isinstance(texture_id := named.get(role), str) and texture_id in textures
    }
    description = entry.get("material")
    return MeshMaterial(
        index,
        read_text(entry, "name", where),
        used,
        description if isinstance(description, str) else None,
    )


def _rig(value: object, where: str, version: tuple[int, int]) -> Rig | None:
    if value is None:
        return None
    try:
        rig = parse_rig(value, where)
    except RigError as error:
        raise PackageError(str(error)) from error
    if rig.body_zones is not None and version < BODY_ZONES_VERSION:
        raise PackageError(f"{where}.body_zones requires format 1.24 or later.")
    return rig
