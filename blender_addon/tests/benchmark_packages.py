# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Run a warm-up and repeated exports and fresh background imports of synthetic packages."""

from __future__ import annotations

import argparse
import json
import os
import statistics
import subprocess
from pathlib import Path
from time import perf_counter

import psutil

CASES = {
    "ship": ("TEST_Dual_Gimbal_Ship",),
    "interior": ("TEST_Hull", "--interior"),
    "collision": ("TEST_Thruster", "--collision-helpers"),
    "character": ("--chf", "hero.chf", "--anim", "all", "--expression", "CTL_a", "--materials", "colours"),
}


def run(args: list, cwd: Path, log: Path) -> tuple[float, int]:
    """Return wall milliseconds and peak resident bytes, sampling RSS if the OS has no high-water mark."""
    peak = 0
    start = perf_counter()
    with log.open("wb") as stream, psutil.Popen(args, cwd=cwd, stdout=stream, stderr=subprocess.STDOUT) as proc:
        while proc.poll() is None:
            try:
                memory = proc.memory_info()
                peak = max(peak, getattr(memory, "peak_wset", memory.rss))
                proc.wait(timeout=0.005)
            except psutil.TimeoutExpired:
                continue
            except psutil.NoSuchProcess:
                break
        if proc.wait():
            raise RuntimeError(f"Process failed, see {log}")
    return (perf_counter() - start) * 1000, peak


def benchmark(options, name: str, index: int, variant: str) -> dict:
    """Use a new folder for each run, with identical LOD and texture mip."""
    source = options.fixtures
    root = options.output / variant / str(index)
    root.mkdir(parents=True, exist_ok=True)
    exe, addon = (options.cli, options.addon) if variant == "candidate" else (options.baseline_cli, options.baseline_addon)
    package = root / name
    kind = "character" if name == "character" else "entity"
    cli = [
        exe, "--json", "--key-file", source / "synthetic.key", kind, "package", source / f"{name}.p4k",
        *CASES[name], "--lod", "0", "--out", package,
    ]
    if kind == "entity":
        cli.extend(["--texture-mip", "0"])
    elapsed, peak = run(cli, source, root / f"{name}-export.log")
    importer = Path(__file__).with_name("benchmark_import.py").resolve()
    log = root / f"{name}-import.log"
    command = [
        options.blender, "--background", "--factory-startup", "--disable-autoexec", "--threads", "2",
        "--python-exit-code", "1", "--python", importer, "--", addon, package,
    ]
    _, resident = run(command, source, log)
    data = next(json.loads(line[10:]) for line in log.read_text("utf-8").splitlines() if line.startswith("BENCHMARK "))
    size = sum(path.stat().st_size for path in package.rglob("*") if path.is_file())
    return dict(data, export=elapsed, export_peak=peak, import_peak=resident, bytes=size)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("cli", "addon", "fixtures", "output", "blender"):
        parser.add_argument("--" + key, type=lambda s: Path(s).resolve(), required=True)
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--baseline-cli", type=lambda s: Path(s).resolve())
    parser.add_argument("--baseline-addon", type=lambda s: Path(s).resolve())
    options = parser.parse_args()
    if bool(options.baseline_cli) != bool(options.baseline_addon) or options.runs < 1:
        parser.error("Provide both baseline paths or neither and at least one measured run.")
    options.output.mkdir(parents=True, exist_ok=False)
    os.environ.pop("P4KX_ARCHIVE_KEY", None)
    os.environ.pop("P4KX_KEY_FILE", None)
    os.environ["P4KX_GAME_CHECK"] = "off"
    os.environ["PYTHONDONTWRITEBYTECODE"] = "1"
    os.environ["RAYON_NUM_THREADS"] = "4"
    variants = ["baseline", "candidate"] if options.baseline_cli else ["candidate"]
    report = {name: {} for name in variants}
    for case in CASES:
        measurements = {name: [] for name in variants}
        for i in range(options.runs + 1):
            for name in variants if i % 2 == 0 else reversed(variants):
                measurements[name].append(benchmark(options, case, i, name))
        for name, rows in measurements.items():
            median = {key: statistics.median(row[key] for row in rows[1:]) for key in rows[0] if key != "blender"}
            report[name][case] = {"runs": rows, "median": median}
            print(name, case, median, flush=True)
        (options.output / "report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
