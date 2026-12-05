"""Seed and check the isolated settings file used by the packaged macOS GUI."""

import argparse
from pathlib import Path
import tomllib


def settings_file(root: Path) -> Path:
    return root / "config" / "P4KX" / "settings.toml"


def prepare(root: Path) -> None:
    """Refuse an existing profile, including one left by another attempt."""
    root.mkdir(mode=0o700)
    path = settings_file(root)
    path.parent.mkdir(parents=True)
    with path.open("x", encoding="utf-8") as stream:
        stream.write("extraction_conversion = true\n")


def verify(root: Path) -> None:
    """Require the nondefault preference and a field added when the GUI saves."""
    path = settings_file(root)
    entry = path
    while entry != root.parent:
        if entry.is_symlink():
            raise ValueError("The isolated GUI profile must not contain links")
        entry = entry.parent
    if not path.is_file():
        raise ValueError("The packaged GUI settings file is missing")
    with path.open("rb") as stream:
        settings = tomllib.load(stream)
    if settings.get("extraction_conversion") is not True or settings.get("update_check") is not False:
        raise ValueError("The GUI must retain extraction conversion and write the default update preference")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("prepare", "verify"))
    parser.add_argument("root", type=Path)
    args = parser.parse_args()
    if args.action == "prepare":
        prepare(args.root)
    else:
        verify(args.root)
