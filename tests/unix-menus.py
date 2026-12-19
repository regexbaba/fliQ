"""Exercise native fliQ registration in a temporary home on Linux or macOS."""
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tempfile


def verify(binary):
    if sys.platform not in ("linux", "darwin"):
        raise SystemExit("Requires a Linux or macOS executable")
    fixture = (Path(__file__).parent / "fixtures/sample.webp").read_bytes()
    with tempfile.TemporaryDirectory(prefix="fliQ user's ") as tmp:
        home = Path(tmp)
        # On case-insensitive volumes, APPDATA/fliQ must not alias the executable.
        bindir = home / "bin"
        bindir.mkdir()
        exe = Path(shutil.copy2(binary, bindir / "fliq"))
        data = home / "data"
        env = dict(os.environ, HOME=tmp, XDG_DATA_HOME=str(data), APPDATA=tmp,
                   XDG_CONFIG_HOME=tmp, LOCALAPPDATA=tmp)
        for key in ("APPIMAGE", "APPDIR"):
            env.pop(key, None)

        def run(*args):
            subprocess.run(args, cwd=tmp, env=env, check=True, timeout=30)

        name = "-şehir ışıkları\nphoto"
        original = home / (name + ".webp")
        original.write_bytes(fixture)
        run(exe, "register")
        run(exe, "register")
        if sys.platform == "darwin":
            services = home / "Library/Services"
            bundle = services / "fliQ - Convert to PNG.workflow"
            contents = bundle / "Contents"
            assert plistlib.loads((contents / "Info.plist").read_bytes())["FliqManaged"]
            workflow = plistlib.loads((contents / "document.wflow").read_bytes())
            script = workflow["actions"][0]["action"]["ActionParameters"]["COMMAND_STRING"]
            run("/bin/sh", "-c", script, "workflow", original.name)
            generated = [bundle]
            custom = services / "Personal.workflow"
        else:
            script = data / "nautilus/scripts/fliQ/Convert to PNG"
            kde = data / "kio/servicemenus/fliq.desktop"
            nemo = data / "nemo/actions/fliq-to-png.nemo_action"
            for launcher in (kde, nemo):
                assert "convert --to png -- %F" in launcher.read_text(encoding="utf8")
            run(script, original.name)
            generated = [script, kde, nemo]
            custom = script.parent / "Personal"
        assert (home / (name + ".png")).read_bytes().startswith(b"\x89PNG\r\n\x1a\n")
        assert original.read_bytes() == fixture
        custom.write_bytes(b"keep")
        run(exe, "unregister")
        run(exe, "unregister")
        assert not any(path.exists() for path in generated)
        assert custom.read_bytes() == b"keep"


if __name__ == "__main__":
    verify(Path(sys.argv[1]).resolve(strict=True))
