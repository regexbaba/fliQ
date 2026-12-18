#!/usr/bin/env bash
# Inspect staged packages before compression, including both optional GUI paths.
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
tmp="$(mktemp -d)"
trap 'rm -rf -- "$tmp"' EXIT
export OUT_DIR="$tmp/output folder" FLIQ_BIN="$tmp/cli" APPIMAGETOOL="$tmp/appimagetool"
export PATH="$tmp:$PATH"
unset ARCH ARGV0
mkdir -p "$OUT_DIR/AppDir"
touch "$OUT_DIR/AppDir/keep"
printf '%s\n' '#!/bin/sh' 'echo "cli $*"' > "$FLIQ_BIN"
printf '%s\n' '#!/bin/sh' 'echo gui' > "$tmp/gui"
cat > "$tmp/dpkg-deb" <<'EOF'
#!/usr/bin/env bash
set -eu
test -f "$3/usr/bin/fliq"
entry="$3/usr/share/applications/fliq.desktop"
if [[ -n "$FLIQ_SETTINGS_BIN" ]]; then
    test -f "$3/usr/bin/fliq-settings"
    grep -qx 'Exec=fliq-settings' "$entry"
    grep -q libwebkit2gtk "$3/DEBIAN/control"
else
    test ! -e "$3/usr/bin/fliq-settings"
    test ! -e "$entry"
fi
touch "$4"
EOF
cat > "$APPIMAGETOOL" <<'EOF'
#!/usr/bin/env bash
set -eu
test "$("$1/AppRun" --version)" = "cli --version"
if [[ -n "$FLIQ_SETTINGS_BIN" ]]; then
    grep -qx 'Exec=fliq --settings' "$1/fliq.desktop"
    test "$("$1/AppRun")" = gui
    test "$("$1/AppRun" --settings)" = gui
else
    grep -qx 'Exec=fliq --help' "$1/fliq.desktop"
    test "$("$1/AppRun")" = "cli --help"
    if "$1/AppRun" --settings 2>/dev/null; then exit 1; fi
fi
touch "$2"
EOF
chmod +x "$tmp/dpkg-deb" "$APPIMAGETOOL" "$tmp/gui" "$FLIQ_BIN"
for script in packaging/linux/{appimage/build-appimage,deb/build-deb}.sh; do
    FLIQ_SETTINGS_BIN="" bash "$script"
    FLIQ_SETTINGS_BIN="$tmp/gui" bash "$script"
    if FLIQ_SETTINGS_BIN="$tmp/missing" bash "$script" 2>/dev/null; then exit 1; fi
    test -f "$OUT_DIR/AppDir/keep"
done
# Validate the staged workspace without downloading dependencies or SDKs.
export REAL_CARGO="$(command -v cargo)"
cat > "$tmp/cargo" <<'EOF'
#!/usr/bin/env bash
set -eu
test "$*" = "vendor --locked vendor"
"$REAL_CARGO" metadata --locked --offline --format-version 1 --no-deps >/dev/null
mkdir vendor
echo '# staged'
EOF
cat > "$tmp/flatpak-builder" <<'EOF'
#!/usr/bin/env bash
set -eu
src="$(dirname "$4")/source"
test -f "$src/.cargo/config.toml"
test -d "$src/vendor"
test -f "$src/src/bin/fliq.rs"
test ! -e "$src/target"
test ! -e "$src/.git"
grep -q 'path: source' "$4"
EOF
cat > "$tmp/flatpak" <<'EOF'
#!/usr/bin/env bash
set -eu
test "$1" = build-bundle
test "$4" = io.github.regexbaba.fliQ
touch "$3"
EOF
chmod +x "$tmp/cargo" "$tmp/flatpak-builder" "$tmp/flatpak"
bash packaging/linux/flatpak/build-flatpak.sh
test -f "$OUT_DIR/io.github.regexbaba.fliQ.flatpak"
grep -qx 'Exec=fliq --help' packaging/linux/flatpak/*.desktop
grep -qx 'command: fliq' packaging/linux/flatpak/*.yml
