#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")/../../.."
id=io.github.regexbaba.fliQ
out="${OUT_DIR:-$PWD/dist}"
mkdir -p "$out"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
src="$work/source"
mkdir -p "$src/.cargo" "$src/scripts" "$src/packaging/linux"
cp -R Cargo.toml Cargo.lock build.rs LICENSE THIRD-PARTY-NOTICES.txt THIRD_PARTY_LICENSES.md src assets "$src/"
cp scripts/make-icon.rs "$src/scripts/"
cp -R packaging/linux/flatpak "$src/packaging/linux/"
for member in fliq-shell fliq-settings; do
    mkdir "$src/$member"
    cp -R "$member/Cargo.toml" "$member/src" "$src/$member/"
done
cp "packaging/linux/flatpak/$id.yml" "$work/"
# Resolve the entire workspace on the host, without importing host binaries.
(cd "$src" && cargo vendor --locked vendor > .cargo/config.toml)
flatpak-builder --state-dir="$work/state" --repo="$work/repo" "$work/build" "$work/$id.yml"
flatpak build-bundle "$work/repo" "$out/$id.flatpak" "$id" master
