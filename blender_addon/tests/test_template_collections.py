# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks the lifetime of scene links while Blender imports static mesh templates."""

import sys
from importlib import import_module
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import pytest

import p4kx_importer
from p4kx_importer.package import SUPPORTED_MAJOR, SUPPORTED_MINOR, Mesh, Package
from p4kx_importer.rig_model import Rig


class Children(list):
    link = list.append
    unlink = list.remove


class Collection:
    """A collection and its view layer share one tree in the test scene."""

    def __init__(self, name):
        self.name = name
        self.children = Children()
        self.collection = self
        self.exclude = False


@pytest.fixture
def importer():
    data = SimpleNamespace(collections=SimpleNamespace(new=Collection))
    bpy = SimpleNamespace(data=data, types=SimpleNamespace(Collection=Collection))
    mathutils = SimpleNamespace(Quaternion=tuple, Vector=tuple, Matrix=tuple)
    with (
        patch.dict(vars(p4kx_importer)),
        patch.dict(sys.modules, bpy=bpy, mathutils=mathutils),
    ):
        module = import_module("p4kx_importer.importer")
    for name in module._DATA_BLOCKS:
        setattr(data, name, set())
    return module


def load(importer, result, package, run):
    view = SimpleNamespace(
        layer_collection=result.root, active_layer_collection=result.root
    )
    paths = {key: package.root / mesh.file for key, mesh in package.meshes.items()}
    preflight = importer.MeshPreflight(paths, (), (), {key: {} for key in paths})
    with patch.object(importer, "_run_gltf", run):
        return importer._import_meshes(
            SimpleNamespace(view_layer=view), package, result.root, result, preflight
        )


def sample():
    rig = Rig(None, 1, 1, 0, (), ())
    meshes = {
        "m0001": Mesh("m0001", "m0001.glb", ()),
        "m0002": Mesh("m0002", "m0002.glb", (), rig=rig),
        "m0003": Mesh("m0003", "m0003.glb", ()),
    }
    return Package(Path(), (SUPPORTED_MAJOR, SUPPORTED_MINOR), "Ship", [], meshes, {})


@pytest.mark.parametrize("first", ["FINISHED", "CANCELLED", "error"])
def test_only_the_current_static_mesh_is_linked_during_import(importer, first):
    root = Collection("root")
    result = importer.ImportResult(root)
    package = sample()
    attempted = {}
    view = None

    def run(context, path):
        nonlocal view
        view = context.view_layer
        template = view.active_layer_collection
        assert root.children == [template]
        assert template.name == path.stem
        attempted[path.stem] = template
        if path.stem == "m0001":
            if first != "FINISHED":
                importer.bpy.data.meshes.add("partial")
            if first == "error":
                raise RuntimeError("mesh import failed")
            return {first}
        return {"FINISHED"}

    templates = load(importer, result, package, run)
    assert list(attempted) == ["m0001", "m0003"]
    assert view.active_layer_collection is root
    (holder,) = root.children
    assert holder.exclude
    assert holder.children == list(attempted.values())
    assert templates == (
        attempted if first == "FINISHED" else {"m0003": attempted["m0003"]}
    )
    assert result.meshes == len(templates)
    assert not importer.bpy.data.meshes
    assert package.warnings == (
        [] if first == "FINISHED" else ["Mesh m0001 could not be imported."]
    )


def test_an_unexpected_failure_restores_the_hidden_holder_and_propagates(importer):
    root = Collection("root")
    result = importer.ImportResult(root)

    def run(context, path):
        if path.stem == "m0003":
            raise ValueError("unexpected failure")
        return {"FINISHED"}

    with pytest.raises(ValueError, match="unexpected failure"):
        load(importer, result, sample(), run)
    (holder,) = root.children
    assert holder.exclude
    assert [child.name for child in holder.children] == ["m0001", "m0003"]
    assert result.meshes == 1
