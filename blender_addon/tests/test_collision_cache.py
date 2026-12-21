# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Bounds and fallback for optional local collider coordinates."""

import base64
import struct
import zlib

import pytest

from p4kx_importer import collision_cache
from p4kx_importer.collision_helpers import FILE, Helpers, Mesh
from p4kx_importer.import_cache import Cache
from p4kx_importer.package_digests import file_sha256


def encode(data):
    return base64.b64encode(zlib.compress(data)).decode("ascii")


@pytest.mark.parametrize("change", [
    {"positions": None}, {"positions": "$"}, {"positions": encode(b"")},
    {"positions": encode(bytes(4096))}, {"positions": encode(struct.pack("<fff", 1, 2, float("inf")))},
    {"positions": encode(bytes(12)) + "AAAA"}, {"slot": False}, {"count": 3}, {"packed_key": 2},
    {"model": 1}, {"chunk": 99}, {"positions": []},
])
def test_bad_cache_keeps_original_positions_and_frame(tmp_path, change):
    path = tmp_path / FILE
    path.write_bytes(b"fixture")
    digest = file_sha256(path)
    frame = ((1, 0, 0, 2), (0, 1, 0, 0), (0, 0, 1, 0))
    mesh = Mesh(((0, 1, 2),), (), frame, "source", 1, 0, 5, False)
    helpers = Helpers(((mesh,),), ())
    row = {"model": 0, "slot": 0, "chunk": 1, "count": 1, "packed_key": 5,
           "positions": encode(struct.pack("<fff", 2, 1, 2))}
    cache = Cache({FILE: digest}, {}, {}, {"sha256": digest, "slots": [row]})
    assert collision_cache.bind(helpers, cache, path).models[0][0].local_positions == ((2, 1, 2),)
    saved = row.copy()
    row.update(change)
    assert collision_cache.bind(helpers, cache, path) == helpers
    row.update(saved)
    path.write_bytes(b"edited")
    assert collision_cache.bind(helpers, cache, path) == helpers
