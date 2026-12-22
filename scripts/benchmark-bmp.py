"""Compare two fliQ builds on private JPEG copies. Requires Python 3 and psutil.

python scripts/benchmark-bmp.py before.exe after.exe photo.jpg [more.jpg ...]
Use an RGB8 baseline. A different BMP representation fails the byte comparison.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import statistics
import subprocess
import tempfile
import time

measure = runpy.run_path(str(Path(__file__).with_name("benchmark-resources.py")))["measure"]


def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            result.update(block)
    return result.hexdigest()


def compare(args, photo, folder):
    source = folder / "input.jpg"
    output = folder / "input.bmp"
    shutil.copyfile(photo, source)
    original = digest(source)
    env = dict(os.environ, APPDATA=str(folder), XDG_CONFIG_HOME=str(folder))
    timings = {"before": [], "after": []}
    memory = {name: [] for name in timings}
    reference = None
    for i in range(1 + args.runs + 3):
        # Warm up both builds, alternate order and sample RSS only in the last three pairs.
        for name in list(timings)[::(-1 if i % 2 else 1)]:
            command = [getattr(args, name).resolve(), "convert", source, "--to", "bmp"]
            if i > args.runs:
                memory[name].append(measure(command, env)["peak_rss_mib"])
            else:
                start = time.perf_counter()
                subprocess.run(command, env=env, stdout=subprocess.DEVNULL, check=True)
                elapsed = time.perf_counter() - start
                if i:
                    timings[name].append(round(elapsed * 1000, 3))
            current = digest(output)
            if reference is None:
                reference = current
            if reference != current or original != digest(source):
                raise SystemExit(f"Input or BMP mismatch for {photo.name} in {name}")
            output.unlink()
    return {
        "photo": photo.name,
        "input_sha256": original,
        "bmp_sha256": reference,
        "ms": timings,
        "median_ms": {k: statistics.median(v) for k, v in timings.items()},
        "peak_rss_mib": memory,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("photos", type=Path, nargs="+")
    parser.add_argument("--runs", type=int, default=9)
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("--runs must be positive")
    with tempfile.TemporaryDirectory(prefix="fliq-bmp-") as tmp:
        folder = Path(tmp)
        config = folder / "fliQ"
        config.mkdir()
        (config / "config.toml").write_text(
            'notifications = false\nperformance_mode = "balanced"\n', encoding="utf8"
        )
        for photo in args.photos:
            print(json.dumps(compare(args, photo, folder)), flush=True)


if __name__ == "__main__":
    main()
