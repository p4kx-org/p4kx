# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Filesystem links for Blender package tests."""

from pathlib import Path

import pytest

ERROR_PRIVILEGE_NOT_HELD = 1314


def symlink_file(link: Path, target: Path) -> None:
    """Creates a file symlink unless Windows denies the symlink privilege."""
    try:
        link.symlink_to(target)
    except OSError as error:
        if getattr(error, "winerror", None) != ERROR_PRIVILEGE_NOT_HELD:
            raise
        pytest.skip(f"Windows symlink privilege unavailable: {error.strerror} (WinError {error.winerror})")
