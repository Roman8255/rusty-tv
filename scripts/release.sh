#!/usr/bin/env bash
# Publishes a release: scripts/release.sh 0.2.0   (see RELEASING.md)
set -euo pipefail
cd "$(dirname "$0")/.."
version=${1:?usage: scripts/release.sh X.Y.Z}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Not a version: $version" >&2; exit 1; }
[ "$(git branch --show-current)" = main ] || { echo "Release from main." >&2; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "Commit or stash your changes first." >&2; exit 1; }
git pull --ff-only
git rev-parse -q --verify "refs/tags/v$version" >/dev/null && { echo "v$version already exists." >&2; exit 1; }

if ! grep -qx "version = \"$version\"" Cargo.toml; then
    sed -i.bak "s/^version = \".*\"/version = \"$version\"/" Cargo.toml
    rm Cargo.toml.bak
    cargo update --workspace --offline
    cargo test --locked -q
    git commit -qm "Version $version" Cargo.toml Cargo.lock
    git push
fi
git tag -a "v$version" -m "Rusty TV $version"
git push origin "v$version"
echo "Tagged. Watch the build: gh run watch"
