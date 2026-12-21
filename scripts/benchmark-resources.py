"""Sample fliQ's process tree on private input copies. Requires Python 3 and psutil."""
import argparse
from decimal import Decimal, InvalidOperation
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

import psutil

DECIMAL_MB = 1_000_000
SAMPLE_INTERVAL_SECONDS = 0.01


def positive_decimal(value):
    try:
        parsed = Decimal(value)
    except InvalidOperation as exc:
        raise argparse.ArgumentTypeError("must be a positive number") from exc
    if not parsed.is_finite() or parsed <= 0:
        raise argparse.ArgumentTypeError("must be a positive finite number")
    return parsed


def measure(command, env):
    # Child counters are sampled, not kernel accounting. Short-lived processes
    # can disappear between samples. RSS can count shared pages more than once.
    peaks = {"rss": 0, "ffmpeg": 0}
    totals = {}
    start = time.perf_counter()
    with subprocess.Popen(command, env=env, stdout=subprocess.DEVNULL,
                          stdin=subprocess.DEVNULL) as child:
        try:
            root = psutil.Process(child.pid)
        except psutil.NoSuchProcess:
            root = None
        while root is not None:
            rss = peak_single = encoders = 0
            try:
                children = root.children(recursive=True)
            except psutil.NoSuchProcess:
                break
            except psutil.AccessDenied:
                children = []
            for process in (root, *children):
                try:
                    with process.oneshot():
                        mem = process.memory_info()
                        rss += mem.rss
                        peak_wset = getattr(mem, "peak_wset", 0)
                        if type(peak_wset) is int:
                            peak_single = max(peak_single, peak_wset)
                        encoders += process.name().lower() in ("ffmpeg.exe", "ffmpeg")
                        cpu = process.cpu_times()
                        key = (
                            process.pid,
                            process.create_time() if hasattr(process, "create_time") else None,
                        )
                        try:
                            io = process.io_counters()
                            read_bytes, write_bytes = io.read_bytes, io.write_bytes
                        except (psutil.NoSuchProcess, psutil.AccessDenied, AttributeError, NotImplementedError):
                            _, read_bytes, write_bytes = totals.get(key, (0, 0, 0))
                        totals[key] = (cpu.user + cpu.system, read_bytes, write_bytes)
                except (psutil.NoSuchProcess, psutil.AccessDenied):
                    continue
            peaks["rss"] = max(peaks["rss"], rss, peak_single)
            peaks["ffmpeg"] = max(peaks["ffmpeg"], encoders)
            try:
                child.wait(timeout=SAMPLE_INTERVAL_SECONDS)
                break
            except subprocess.TimeoutExpired:
                pass
        if child.wait():
            raise SystemExit("Conversion failed")
    cpu, read, written = map(sum, zip(*totals.values())) if totals else (0, 0, 0)
    return dict(seconds=round(time.perf_counter() - start, 3), cpu_s=round(cpu, 2),
                peak_rss_bytes=peaks["rss"], peak_rss_mib=round(peaks["rss"] / 2**20, 1),
                peak_ffmpeg=peaks["ffmpeg"],
                read_mib=round(read / 2**20, 1), write_mib=round(written / 2**20, 1))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("input", type=Path)
    parser.add_argument("--to", help="Use convert instead of compress-video")
    parser.add_argument("--copies", type=int, default=1)
    parser.add_argument("--mode", choices=["eco", "balanced", "performance"])
    parser.add_argument("--max-mb", type=positive_decimal,
                        help="Fail if sampled peak RSS exceeds this decimal MB limit (1 MB = 1,000,000 bytes)")
    parser.add_argument("--max-seconds", type=positive_decimal,
                        help="Fail after completion if conversion takes longer than this many seconds")
    args = parser.parse_args()
    if args.copies < 1:
        parser.error("copies must be positive")
    with tempfile.TemporaryDirectory(prefix="fliq-benchmark-") as temp:
        folder = Path(temp)
        config = folder / "fliQ"
        config.mkdir()
        mode = f'performance_mode = "{args.mode}"\n' if args.mode else ""
        (config / "config.toml").write_text("notifications = false\n" + mode, encoding="utf8")
        inputs = [folder / f"input-{i}{args.input.suffix}" for i in range(args.copies)]
        for path in inputs:
            shutil.copyfile(args.input, path)
        command = [args.exe.resolve(), "convert" if args.to else "compress-video", *inputs]
        if args.to:
            command.extend(["--to", args.to])
        result = measure(command, dict(os.environ, APPDATA=temp))
        outputs = [p for p in folder.rglob("*") if p.is_file() and p not in inputs and config not in p.parents]
        print(json.dumps(dict(mode=args.mode or "default", copies=args.copies,
                              outputs=len(outputs), output_bytes=sum(p.stat().st_size for p in outputs),
                              **result)), flush=True)
        violations = []
        if args.max_mb is not None:
            limit_bytes = args.max_mb * DECIMAL_MB
            peak_bytes = result["peak_rss_bytes"]
            if peak_bytes > limit_bytes:
                peak_mb = Decimal(peak_bytes) / DECIMAL_MB
                violations.append(
                    f"Peak RSS {peak_bytes} bytes ({peak_mb:.2f} MB) exceeded "
                    f"--max-mb {args.max_mb:f} ({limit_bytes.normalize():f} bytes)"
                )
        if args.max_seconds is not None and Decimal(str(result["seconds"])) > args.max_seconds:
            violations.append(f"Elapsed {result['seconds']}s exceeded --max-seconds {args.max_seconds:f}")
        if violations:
            raise SystemExit("\n".join(violations))


if __name__ == "__main__":
    main()
