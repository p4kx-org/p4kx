# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Validate optional derived data against the receipt of the actual package."""

from __future__ import annotations

import hashlib
from array import array
from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING

from .package_digests import default_receipt, file_sha256, load_expected

if TYPE_CHECKING:
    from .package import Package

_BYTE_SCALE = array("f", [1 / 255])[0]


@dataclass(frozen=True, slots=True)
class Facts:
    dimensions: tuple[int, int]
    minimum: float
    unused_red: bool


@dataclass(frozen=True, slots=True)
class Cache:
    expected: dict[str, str]
    textures: dict[str, Facts]
    meshes: dict
    collision: dict | None

    def matches(self, path: Path, name: str) -> bool:
        """Check only a path resolved by the package reader."""
        try:
            return name in self.expected and file_sha256(path) == self.expected[name]
        except OSError:
            return False


def _facts(package: Package, document: dict, rows: object, expected: dict[str, str]) -> dict[str, Facts]:
    facts = {}
    if not isinstance(rows, dict) or len(rows) > len(package.textures):
        return facts
    for item in document.get("textures", []):
        key = item["id"]
        texture = package.textures.get(key)
        row = rows.get(key)
        if not texture or texture.format != "png" or not isinstance(row, dict):
            continue
        minimum, packed = row.get("min_alpha"), row.get("unused_red")
        size = (item.get("width"), item.get("height"))
        if (
            texture.file != f"textures/{key}.png" or item.get("bit_depth") != 8
            or texture.file not in expected or row.get("sha256") != expected[texture.file]
            or not all(type(side) is int and side > 0 for side in size)
            or type(minimum) is not int or not 0 <= minimum <= 255 or type(packed) is not bool
            or (packed and texture.encoding != "data")
        ):
            continue
        facts[key] = Facts(size, array("f", [minimum * _BYTE_SCALE])[0], packed)
    return facts


def verified_cache(package: Package, document: dict, raw: bytes) -> Cache | None:
    """Ignore unverified hints without changing the package's validation result."""
    data = document.get("import_cache")
    if package.version not in ((1, 26), (1, 27)) or not isinstance(data, dict) or type(data.get("schema")) is not int or data["schema"] != 1:
        return None
    try:
        receipt = default_receipt(package.root)
        if not receipt or receipt.stat().st_size > 64 * 1024 * 1024:
            return None
        expected = load_expected(receipt)
    except (OSError, ValueError, RecursionError):
        return None
    if hashlib.sha256(raw).hexdigest() != expected.get("scene.json"):
        return None
    meshes = data.get("meshes")
    if not isinstance(meshes, dict) or len(meshes) > len(package.meshes):
        meshes = {}
    collision = data.get("collision")
    return Cache(expected, _facts(package, document, data.get("textures"), expected), meshes,
                 collision if isinstance(collision, dict) else None)
