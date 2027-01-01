"""Exercise the public conversion catalog against a Windows portable build.

Run with Python 3.10+, Pillow, FFmpeg/ffprobe, Pandoc, Typst and LibreOffice
on PATH. Supply the verified fliQ tool cache and a real HEIC test image.
Only temporary copies are converted. No menus are registered.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
FIXTURES = ROOT / "tests" / "fixtures"
CATALOG = json.loads((ROOT / "assets/formats.json").read_text(encoding="utf8"))
AUDIO = {"mp3", "wav", "flac", "m4a", "ogg"}
VIDEO = {"mov", "mp4", "avi", "webm", "mkv"}


def run(*args, env=None):
    result = subprocess.run(args, env=env, stdin=subprocess.DEVNULL,
                            capture_output=True, timeout=120)
    if result.returncode:
        raise RuntimeError(result.stderr.decode("utf8", "replace")[-500:])
    return result.stdout


def validate(path, target):
    if not path.stat().st_size:
        raise ValueError("empty output")
    if target in AUDIO | VIDEO:
        expected = "audio" if target in AUDIO else "video"
        streams = json.loads(run("ffprobe", "-v", "error", "-show_streams",
                                 "-of", "json", path))["streams"]
        if not any(s["codec_type"] == expected for s in streams):
            raise ValueError("missing " + expected)
        run("ffmpeg", "-v", "error", "-xerror", "-i", path, "-f", "null", "-")
    elif target in {"xlsx", "docx"}:
        with zipfile.ZipFile(path) as archive:
            if archive.testzip() or "[Content_Types].xml" not in archive.namelist():
                raise ValueError("invalid Office document")
    elif target == "pdf":
        data = path.read_bytes()
        if not data.startswith(b"%PDF-") or not data.rstrip().endswith(b"%%EOF"):
            raise ValueError("invalid PDF")
    elif target == "json":
        json.loads(path.read_bytes())
    elif target == "html":
        if b"<" not in path.read_bytes():
            raise ValueError("missing markup")
    elif target == "md":
        if not path.read_text("utf8").strip():
            raise ValueError("missing text")
    elif target != "csv":
        with Image.open(path) as image:
            image.load()
            if image.format.lower() != {"jpg": "jpeg"}.get(target, target):
                raise ValueError(image.format)


def source(folder, ext, heic, exe, env):
    path = folder / ("şehir ışıkları." + ext)
    if ext in AUDIO | VIDEO and ext != "mkv":
        flags = ["-vn"] if ext in AUDIO else []
        run("ffmpeg", "-v", "error", "-i", FIXTURES / "clip.mkv", *flags, path)
    elif ext in {"docx", "odt", "pptx"}:
        run("pandoc", FIXTURES / "notes.md", "-o", path)
    elif ext in {"xlsx", "pdf"}:
        item = shutil.copyfile(FIXTURES / ("table.csv" if ext == "xlsx" else "drawing.svg"),
                               path.with_suffix(".csv" if ext == "xlsx" else ".svg"))
        run(exe, "convert", item, "--to", ext, env=env)
        item.unlink()
    else:
        fixture = {"svg": "drawing.svg", "md": "notes.md", "csv": "table.csv",
                   "mkv": "clip.mkv", "avif": "avif/rgb_420.avif"}.get(ext, "sample." + ext)
        shutil.copyfile(heic if ext == "heic" else FIXTURES / fixture, path)
    return path


def check(root, exe, env, heic, ext, target):
    folder = root / (ext + "-" + target)
    folder.mkdir()
    actual = CATALOG["aliases"].get(ext, ext)
    path = source(folder, actual, heic, exe, env)
    if ext != actual:
        path = path.rename(path.with_suffix("." + ext))
    original = path.read_bytes()
    run(exe, "convert", path, "--to", target, env=env)
    if path.read_bytes() != original:
        raise ValueError("input changed")
    output = (folder / (path.stem + "-pages") / ("page-001." + target)
              if ext == "pdf" else path.with_suffix("." + target))
    validate(output, target)


def check_heic_actions(root, exe, env, heic):
    folder = root / "heic-actions"
    folder.mkdir()
    path = shutil.copyfile(heic, folder / "şehir ışıkları.heic")
    original = path.read_bytes()

    run(exe, "resize", "--size", "50%", path, env=env)
    validate(folder / "şehir ışıkları-resized.jpg", "jpg")

    generous_kb = len(original) // 1000 + 100
    run(exe, "fit-size", "--kb", str(generous_kb), path, env=env)
    if (folder / "şehir ışıkları-fitted.jpg").exists():
        raise ValueError("fit-size did not skip HEIC within limit")
    if len(original) > 40_000:
        cap_kb = max(20, len(original) // 2000)
        run(exe, "fit-size", "--kb", str(cap_kb), path, env=env)
        fitted = folder / "şehir ışıkları-fitted.jpg"
        validate(fitted, "jpg")
        if fitted.stat().st_size > cap_kb * 1000:
            raise ValueError("HEIC fitted output exceeded limit")

    for profile_id, target in (("web", "webp"), ("email", "jpg")):
        run(exe, "profile", "--id", profile_id, path, env=env)
        validate(folder / f"şehir ışıkları-{profile_id}.{target}", target)

    for forbidden in ("compress", "strip"):
        result = subprocess.run(
            (exe, forbidden, path), env=env, stdin=subprocess.DEVNULL,
            capture_output=True, timeout=120,
        )
        if result.returncode == 0:
            raise ValueError(f"{forbidden} unexpectedly succeeded on HEIC")

    if path.read_bytes() != original:
        raise ValueError("HEIC input changed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("cache", type=Path, help="fliQ folder containing ffmpeg and pdfium")
    parser.add_argument("heic", type=Path)
    args = parser.parse_args()
    failures = []
    total = 0
    with tempfile.TemporaryDirectory(prefix="fliq-qa-") as tmp:
        root = Path(tmp)
        env = dict(os.environ, APPDATA=tmp, LOCALAPPDATA=tmp)
        config = root / "fliQ"
        config.mkdir()
        (config / "config.toml").write_text("notifications = false\n", encoding="utf8")
        for name in ("ffmpeg", "pdfium"):
            spec = CATALOG[name]
            dest = config / name / spec["sha256"]
            dest.mkdir(parents=True)
            for file, digest in spec["files"].items():
                copy = shutil.copyfile(args.cache / name / spec["sha256"] / file, dest / file)
                if hashlib.sha256(copy.read_bytes()).hexdigest() != digest:
                    raise ValueError("invalid cache file " + file)
        exe = args.exe.resolve()
        for ext in [*CATALOG["map"], *CATALOG["aliases"]]:
            key = CATALOG["aliases"].get(ext, ext)
            for target in CATALOG["map"][key]["targets"]:
                total += 1
                try:
                    check(root, exe, env, args.heic, ext, target)
                except Exception as error:
                    failures.append((ext, target))
                    print("FAIL", ext, target, error, flush=True)
                else:
                    print("PASS", ext, target, flush=True)
        total += 1
        try:
            check_heic_actions(root, exe, env, args.heic)
        except Exception as error:
            failures.append(("heic", "actions"))
            print("FAIL heic actions", error, flush=True)
        else:
            print("PASS heic actions", flush=True)
    print(f"{total - len(failures)}/{total} passed")
    if failures:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
