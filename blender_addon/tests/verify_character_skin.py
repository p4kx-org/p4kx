# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks the rigid three-joint Character fixture against its exported GLB and evaluated skin."""

from __future__ import annotations

import itertools
import json
import math
import struct
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

TOLERANCE_METRES = 1e-5
ORIGINS = {"pelvis": (0, 0, 0), "spine": (0, 0, 1), "head": (0, 0, 2)}
PARENTS = {"pelvis": None, "spine": "pelvis", "head": "spine"}
BINDINGS = {"body": "pelvis", "head": "head", "teeth": "head"}


def require(condition: bool, message: str) -> None:
    """Rejects a mismatch even when Python assertions are disabled."""
    if not condition:
        raise RuntimeError(message)


def check_points(label: str, actual: list[Vector], expected: list[Vector]) -> float:
    """Matches the fixture's separated corners with multiplicity, independent of vertex order."""
    remaining = list(actual)
    require(len(remaining) == len(expected), f"{label}: vertex count differs")
    largest = 0.0
    for point in expected:
        index = min(range(len(remaining)), key=lambda i: (remaining[i] - point).length)
        distance = (remaining.pop(index) - point).length
        require(distance < TOLERANCE_METRES, f"{label}: missing corner near {tuple(point)}")
        largest = max(largest, distance)
    return largest


def source_points(name: str) -> list[Vector]:
    """Returns the seam-split cube after the selected CHF neutral displacement in Z-up metres."""
    corners = list(itertools.product((-2, 2), (-2, 2), (0, 4))) * 3
    if name != "body":
        corners[corners.index((2, 2, 0))] = (2.1, 2.1, 0.03)
    return [Vector(point) for point in corners]


def check_joints(nodes, joints, binds) -> list[str]:
    """Checks the rest chain and column-major inverse binds against the metre-spaced source bones."""
    names = [nodes[i]["name"] for i in joints]
    require(set(names) == ORIGINS.keys() and len(names) == len(ORIGINS), "GLB joint set differs")
    for index, values in zip(joints, binds, strict=True):
        node = nodes[index]
        name = node["name"]
        parent = PARENTS[name]
        parents = [i for i, item in enumerate(nodes) if index in item.get("children", [])]
        expected_parents = [] if parent is None else [joints[names.index(parent)]]
        require(parents == expected_parents, f"GLB joint parent differs for {name}")
        height = ORIGINS[name][2]
        offset = height - (ORIGINS[parent][2] if parent else 0)
        require(
            "matrix" not in node and node.get("translation", [0, 0, 0]) == [0, offset, 0]
            and node.get("rotation", [0, 0, 0, 1]) == [0, 0, 0, 1]
            and node.get("scale", [1, 1, 1]) == [1, 1, 1],
            f"GLB rest transform differs for {name}",
        )
        expected = Matrix.Translation((0, -height, 0))
        require(
            all(value == expected[i % 4][i // 4] for i, value in enumerate(values)),
            f"GLB inverse bind differs for {name}",
        )
    return names


def read_skin(path: Path) -> dict[str, list[Vector]]:
    """Reads the preflighted fixture's dense GLB streams independently of Blender."""
    raw = path.read_bytes()
    size, kind = struct.unpack_from("<I4s", raw, 12)
    end = 20 + size
    length, binary = struct.unpack_from("<I4s", raw, end)
    require(kind == b"JSON" and binary == b"BIN\0", "expected embedded fixture GLB")
    doc = json.loads(raw[20:end])
    data = memoryview(raw)[end + 8:end + 8 + length]

    def rows(index, shape, component, fmt, *, normalized=False):
        """Decodes one dense accessor using the fixture's expected component layout."""
        accessor = doc["accessors"][index]
        require(
            accessor["type"] == shape and accessor["componentType"] == component
            and accessor.get("normalized", False) == normalized and "sparse" not in accessor,
            f"unexpected fixture accessor {index}",
        )
        view = doc["bufferViews"][accessor["bufferView"]]
        layout = struct.Struct("<" + fmt)
        stride = view.get("byteStride", layout.size)
        start = view.get("byteOffset", 0)
        stream = data[start:start + view["byteLength"]]
        offset = accessor.get("byteOffset", 0)
        return [layout.unpack_from(stream, offset + i * stride) for i in range(accessor["count"])]

    (skin,) = doc["skins"]
    nodes = doc["nodes"]
    binds = rows(skin["inverseBindMatrices"], "MAT4", 5126, "16f")
    names = check_joints(nodes, skin["joints"], binds)

    meshes = {}
    for node in nodes:
        if "mesh" not in node:
            continue
        name = node["name"]
        require(name in BINDINGS and name not in meshes and node.get("skin") == 0, f"unexpected GLB binding for {name}")
        primitives = doc["meshes"][node["mesh"]]["primitives"]
        attrs = primitives[0]["attributes"]
        require(all(p["attributes"] == attrs for p in primitives), f"{name}: expected shared streams")
        joints = rows(attrs["JOINTS_0"], "VEC4", 5123, "4H")
        weights = rows(attrs["WEIGHTS_0"], "VEC4", 5121, "4B", normalized=True)
        points = [Vector((x, -z, y)) for x, y, z in rows(attrs["POSITION"], "VEC3", 5126, "3f")]
        require(len(joints) == len(points), f"{name}: GLB joint count differs from vertex count")
        for indices, factors in zip(joints, weights, strict=True):
            active = [(names[i], w) for i, w in zip(indices, factors) if w]
            require(active == [(BINDINGS[name], 255)], f"{name}: GLB skin weights differ")
        check_points(f"GLB {name}", points, source_points(name))
        meshes[name] = points
    require(meshes.keys() == BINDINGS.keys(), "GLB skin mesh set differs")
    return meshes


def check_geometry(
    armature: bpy.types.Object, meshes: dict[str, list[Vector]], shift: Vector, *, turned: bool = False
) -> float:
    """Checks evaluated world vertices, including each seam copy, under the fixture motion."""
    graph = bpy.context.evaluated_depsgraph_get()
    objects = [obj for obj in bpy.context.scene.objects if obj.type == "MESH" and obj.find_armature() == armature]
    require({obj.name for obj in objects} == meshes.keys(), "Blender skin mesh set differs")
    largest = 0.0
    for obj in objects:
        evaluated = obj.evaluated_get(graph)
        actual = [evaluated.matrix_world @ vertex.co for vertex in evaluated.data.vertices]
        points = meshes[obj.name]
        if turned and BINDINGS[obj.name] == "head":
            height = ORIGINS["head"][2]
            points = [Vector((x, height - z, height + y)) for x, y, z in points]
        expected = [shift + point for point in points]
        largest = max(largest, check_points(f"Blender {obj.name}", actual, expected))
    return largest


def check_rest(armature: bpy.types.Object, meshes: dict[str, list[Vector]]) -> float:
    """Checks joint origins and the evaluated rest geometry without assuming Blender bone roll."""
    largest = 0.0
    for name, origin in ORIGINS.items():
        point = armature.matrix_world @ armature.data.bones[name].head_local
        distance = (point - Vector(origin)).length
        require(distance < TOLERANCE_METRES, f"Blender rest joint differs: {name}")
        largest = max(largest, distance)
    for name, joint in BINDINGS.items():
        obj = bpy.context.scene.objects[name]
        for vertex in obj.data.vertices:
            active = [(obj.vertex_groups[g.group].name, g.weight) for g in vertex.groups if g.weight]
            require(active == [(joint, 1.0)], f"Blender skin weights differ for {name}")
    previous = armature.data.pose_position
    try:
        armature.data.pose_position = "REST"
        bpy.context.view_layer.update()
        return max(largest, check_geometry(armature, meshes, Vector((0, 0, 0))))
    finally:
        armature.data.pose_position = previous
        bpy.context.view_layer.update()


def check_head_turn(armature: bpy.types.Object, meshes: dict[str, list[Vector]], shift: Vector) -> float:
    """Turns only the head to distinguish incorrect bindings that follow the same root motion."""
    bone = armature.pose.bones["head"]
    previous = bone.matrix_basis.copy()
    try:
        # Apply a world-space turn around the imported pivot, independent of Blender's bone axes.
        world = armature.matrix_world @ bone.matrix
        centre = Matrix.Translation(world.translation)
        rotated = centre @ Matrix.Rotation(math.pi / 2, 4, "X") @ centre.inverted() @ world
        bone.matrix = armature.matrix_world.inverted() @ rotated
        bpy.context.view_layer.update()
        return check_geometry(armature, meshes, shift, turned=True)
    finally:
        bone.matrix_basis = previous
        bpy.context.view_layer.update()
