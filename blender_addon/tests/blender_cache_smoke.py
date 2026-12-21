# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Compare cached PNG decisions with Blender's decoded bytes."""

import json
from importlib import import_module
from pathlib import Path
from unittest.mock import patch

import bpy

import synthetic


def run(folder: Path, addon: str) -> None:
    """Check the signed channel thresholds, shared images and edits on disk."""
    materials = import_module(f"{addon}.materials")
    package = import_module(f"{addon}.package")
    pixels = import_module(f"{addon}.image_pixels")
    data = synthetic.manifest(version="1.26")
    detail = data["textures"][1]
    detail.update(encoding="data", width=2)
    scene = synthetic.write_package(folder, data)
    path = folder / detail["file"]
    path.write_bytes(synthetic.png(bytes([254, 127, 0, 128, 255, 128, 0, 127])))
    key = detail["id"]
    row = {"sha256": materials.file_sha256(path), "min_alpha": 127, "unused_red": True}
    data["import_cache"] = {"schema": 1, "textures": {key: row}, "meshes": {}}
    scene.write_text(json.dumps(data), encoding="utf-8")
    synthetic.write_receipt(folder)
    source = package.load_package(scene)
    images = materials.ImageCache(source)
    with patch.object(pixels, "rgba_pixels", side_effect=AssertionError("unexpected full image copy")):
        minimum = images.lowest_opacity(key)
        assert images.unused_detail_red(key) and images.verified(key)
    image = images.get(key)
    assert minimum == pixels.minimum_alpha(image)
    assert pixels.has_unused_detail_red(image)
    shared = materials.ImageCache(source)
    assert shared.get(key) == image and not shared.verified(key)
    assert shared.lowest_opacity(key) == minimum and shared.unused_detail_red(key)
    bpy.data.images.remove(image)
    path.write_bytes(synthetic.png(bytes([253, 127, 0, 128, 255, 128, 0, 0])))
    edited = materials.ImageCache(source)
    assert not edited.verified(key)
    assert edited.lowest_opacity(key) == 0 and not edited.unused_detail_red(key)
