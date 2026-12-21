# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Decode optional local Z-up positions after source geometry validation."""

from __future__ import annotations

import base64
import math
import struct
import zlib
from dataclasses import replace

from .collision_helpers import FILE, Helpers, Mesh
from .import_cache import Cache

_IDENTITY = ((1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0))
_MAX_RAW = 4 * 1024 * 1024
_MAX_ENCODED = 1024 * 1024
_MAX_SLOTS = 4096


def _local(mesh: Mesh, encoded: str | None) -> Mesh:
    if encoded is None:
        return replace(mesh, local_positions=mesh.positions) if mesh.frame == _IDENTITY else mesh
    size = 12 * len(mesh.positions)
    try:
        stream = zlib.decompressobj()
        raw = stream.decompress(base64.b64decode(encoded, validate=True), size + 1)
    except (ValueError, zlib.error):
        return mesh
    if len(raw) != size or not stream.eof or stream.unused_data or stream.unconsumed_tail:
        return mesh
    points = tuple(struct.iter_unpack("<fff", raw))
    if not all(math.isfinite(value) for point in points for value in point):
        return mesh
    return replace(mesh, local_positions=points)


def bind(document: Helpers, cache: Cache, path) -> Helpers:
    """Match the receipt, source slot, key and vertex count before reusing a position array."""
    collision = cache.collision
    if not collision or collision.get("sha256") != cache.expected.get(FILE):
        return document
    rows = collision.get("slots")
    if not isinstance(rows, list) or len(rows) > _MAX_SLOTS or not cache.matches(path, FILE):
        return document
    entries = {}
    raw, encoded = _MAX_RAW, _MAX_ENCODED
    for row in rows:
        if not isinstance(row, dict) or "positions" not in row:
            return document
        key = tuple(row.get(k) for k in ("model", "chunk", "slot", "packed_key", "count"))
        if any(type(n) is not int or n < 0 for n in key) or key in entries:
            return document
        data = row["positions"]
        if data is not None:
            if not isinstance(data, str):
                return document
            raw -= 12 * key[-1]
            encoded -= len(data)
            if raw < 0 or encoded < 0:
                return document
        entries[key] = data

    def checked(index: int, mesh: Mesh) -> Mesh:
        key = (index, mesh.chunk, mesh.slot, mesh.packed_key, len(mesh.positions))
        return _local(mesh, entries[key]) if key in entries else mesh

    models = tuple(tuple(checked(i, mesh) for mesh in model) for i, model in enumerate(document.models))
    return Helpers(models, document.instances)
