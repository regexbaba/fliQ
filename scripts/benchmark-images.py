"""Compare two fliQ builds on private image copies. Standard library only.

python scripts/benchmark-images.py before.exe after.exe photo.jpg=png art.png=compress
Each case is INPUT=TARGET, where TARGET is a format or the word "compress".
Runs alternate between the builds after a warm-up. CPU time and peak memory come
from the operating system's process counters, not from sampling. fliQ converts
images in one process. Use benchmark-resources.py for media with child processes.
Pillow is optional and only needed to compare pixels when the bytes differ.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys
import tempfile
import time


def usage(child):
    """Wait for a child, then return its exit code, CPU seconds and peak RSS bytes."""
    if os.name != "nt":
        _, status, used = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
        scale = 1 if sys.platform == "darwin" else 1024
        return child.returncode, used.ru_utime + used.ru_stime, used.ru_maxrss * scale
    import ctypes
    from ctypes import wintypes

    class Memory(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
            (name, ctypes.c_size_t)
            for name in ("peak", "current", "pp", "p", "pn", "n", "pagefile", "peak_pagefile")
        ]

    child.wait()
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    handle = wintypes.HANDLE(int(child._handle))
    times = [wintypes.FILETIME() for _ in range(4)]
    if not kernel.GetProcessTimes(handle, *map(ctypes.byref, times)):
        raise ctypes.WinError(ctypes.get_last_error())
    memory = Memory(cb=ctypes.sizeof(Memory))
    if not kernel.K32GetProcessMemoryInfo(handle, ctypes.byref(memory), memory.cb):
        raise ctypes.WinError(ctypes.get_last_error())
    cpu = sum((t.dwHighDateTime << 32) + t.dwLowDateTime for t in times[2:]) / 1e7
    return child.returncode, cpu, memory.peak


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def same_pixels(first, second):
    try:
        from PIL import Image
    except ImportError:
        return None
    with Image.open(first) as a, Image.open(second) as b:
        # Compare in RGBA. A lossless reduction may change the stored mode.
        return a.size == b.size and a.convert("RGBA").tobytes() == b.convert("RGBA").tobytes()


def compare(args, item, folder):
    photo, target = item
    inputs = [folder / f"input-{i}{photo.suffix}" for i in range(args.copies)]
    for path in inputs:
        shutil.copyfile(photo, path)
    original = digest(photo)
    command = (["compress", *inputs] if target == "compress"
               else ["convert", *inputs, "--to", target])
    env = dict(os.environ, APPDATA=str(folder), XDG_CONFIG_HOME=str(folder))
    runs = {"before": [], "after": []}
    outputs = {}
    kept = folder / "kept"
    kept.mkdir()
    for i in range(1 + args.runs):
        for name in list(runs)[::(-1 if i % 2 else 1)]:
            start = time.perf_counter()
            child = subprocess.Popen([getattr(args, name).resolve(), *command], env=env,
                                     stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
            code, cpu, peak = usage(child)
            elapsed = time.perf_counter() - start
            if code:
                raise SystemExit(f"{name} failed on {photo.name}={target}")
            if i:
                runs[name].append((round(elapsed * 1000, 1), round(cpu * 1000, 1),
                                   round(peak / 2**20, 1)))
            produced = sorted(p for p in folder.iterdir() if p.is_file() and p not in inputs)
            hashes = {digest(p) for p in produced}
            if len(produced) not in (0, args.copies) or len(hashes) > 1:
                raise SystemExit(f"{name} wrote unexpected outputs for {photo.name}={target}")
            if any(digest(path) != original for path in inputs):
                raise SystemExit(f"{name} changed an input for {photo.name}={target}")
            current = hashes.pop() if hashes else None
            if i == 0:
                size = produced[0].stat().st_size if produced else 0
                outputs[name] = (current, size)
                if produced:
                    shutil.copyfile(produced[0], kept / f"{name}{produced[0].suffix}")
            elif outputs[name][0] != current:
                raise SystemExit(f"{name} is not deterministic for {photo.name}={target}")
            for path in produced:
                path.unlink()
    identical = outputs["before"][0] == outputs["after"][0]
    pixels = True if identical else None
    files = sorted(kept.iterdir())
    if not identical and len(files) == 2:
        pixels = same_pixels(*files)
    shutil.rmtree(kept)
    for path in inputs:
        path.unlink()
    result = {"case": f"{photo.name}={target}", "copies": args.copies, "mode": args.mode,
              "max_threads": args.max_threads, "runs": args.runs,
              "identical_bytes": identical, "same_pixels": pixels,
              "output_bytes": {k: v[1] for k, v in outputs.items()}}
    for index, label in enumerate(("wall_ms", "cpu_ms", "peak_mib")):
        values = {k: [run[index] for run in v] for k, v in runs.items()}
        result[label] = {k: {"median": round(statistics.median(v), 1), "min": min(v),
                             "max": max(v)} for k, v in values.items()}
    before, after = (result["wall_ms"][k] for k in ("before", "after"))
    result["wall_change_percent"] = round(100 * (after["median"] / before["median"] - 1), 1)
    # True only if the two builds' timing ranges do not overlap at all.
    result["beyond_noise"] = after["max"] < before["min"] or before["max"] < after["min"]
    return result


def case(value):
    path, _, target = value.rpartition("=")
    if not path or not target or not Path(path).is_file():
        raise argparse.ArgumentTypeError("use INPUT=TARGET with an existing input")
    return Path(path), target


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("cases", type=case, nargs="+")
    parser.add_argument("--runs", type=int, default=7)
    parser.add_argument("--copies", type=int, default=1)
    parser.add_argument("--mode", choices=["eco", "balanced", "performance"], default="balanced")
    parser.add_argument("--max-threads", type=int, default=0)
    args = parser.parse_args()
    if args.runs < 1 or args.copies < 1 or args.max_threads < 0:
        parser.error("--runs and --copies must be positive, --max-threads cannot be negative")
    with tempfile.TemporaryDirectory(prefix="fliq-images-") as tmp:
        folder = Path(tmp)
        config = folder / "fliQ"
        config.mkdir()
        (config / "config.toml").write_text(
            f'notifications = false\nperformance_mode = "{args.mode}"\n'
            f"max_threads = {args.max_threads}\n", encoding="utf8")
        for item in args.cases:
            print(json.dumps(compare(args, item, folder)), flush=True)


if __name__ == "__main__":
    main()
