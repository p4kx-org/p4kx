# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Receipt, identity and threshold checks for optional image facts."""

import json
from array import array

import pytest

from p4kx_importer import package
from p4kx_importer.package_digests import file_sha256
from synthetic import manifest, write_package, write_receipt


def fixture(root, version="1.26", **facts):
    doc = manifest(version=version)
    scene = write_package(root, doc)
    texture = root / doc["textures"][0]["file"]
    row = {"min_alpha": 25, "unused_red": False, "sha256": file_sha256(texture), **facts}
    doc["import_cache"] = {"schema": 1, "textures": {"t0001": row}}
    scene.write_text(json.dumps(doc), encoding="utf-8")
    write_receipt(root)
    return scene, texture


@pytest.mark.parametrize("version", ["1.26", "1.27"])
def test_receipt_binds_fields_and_actual_png_independently(tmp_path, version):
    scene, texture = fixture(tmp_path, version)
    cache = package.load_package(scene).cache
    minimum = cache.textures["t0001"].minimum
    assert minimum == array("f", [25 * array("f", [1 / 255])[0]])[0]
    assert cache.matches(texture, "textures/t0001.png")
    texture.write_bytes(texture.read_bytes() + b"x")
    assert not cache.matches(texture, "textures/t0001.png")
    write_receipt(tmp_path)
    assert package.load_package(scene).cache.textures == {}
    scene.write_bytes(scene.read_bytes() + b" ")
    assert package.load_package(scene).cache is None
    (tmp_path / "receipt.json").unlink()
    assert package.load_package(scene).cache is None


@pytest.mark.parametrize("facts", [
    {"min_alpha": -1}, {"min_alpha": 256}, {"min_alpha": True}, {"min_alpha": 0.1},
    {"unused_red": 1}, {"unused_red": True}, {"sha256": "0" * 64},
])
def test_bad_facts_do_not_override_image_scans(tmp_path, facts):
    scene, _ = fixture(tmp_path, **facts)
    assert package.load_package(scene).cache.textures == {}


@pytest.mark.parametrize("version", ["1.0", "1.25", "1.28"])
def test_foreign_minor_has_no_trusted_cache(tmp_path, version):
    scene, _ = fixture(tmp_path, version)
    assert package.load_package(scene).cache is None


def test_future_major_fails_before_cache(tmp_path):
    scene, _ = fixture(tmp_path, "2.0")
    with pytest.raises(package.PackageError):
        package.load_package(scene)


def test_duplicate_receipt_never_enables_cache(tmp_path):
    scene, _ = fixture(tmp_path)
    path = tmp_path / "receipt.json"
    data = json.loads(path.read_text(encoding="utf-8"))
    data["files"].append(data["files"][0])
    path.write_text(json.dumps(data), encoding="utf-8")
    assert package.load_package(scene).cache is None
