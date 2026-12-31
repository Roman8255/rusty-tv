# Releasing

Only the maintainer releases. Every installed Rusty TV looks for a newer release at start and every two hours and offers it,
so a release reaches people quickly: publish only what you would install on your own TV.

```sh
scripts/release.sh 0.2.0
```

It sets the version in `Cargo.toml`, runs the tests, commits, tags `v0.2.0` and pushes. The tag starts
[release.yml](.github/workflows/release.yml), which runs all of CI, builds seven archives, publishes them with `SHA256SUMS`
and build provenance, and then installs the release on Linux, macOS and Windows with the installers.

Versions are `MAJOR.MINOR.PATCH`. The app ignores anything else, so a tag such as `v1.0.0-rc.1` is not offered.

## What must not change

Installed copies can only update themselves while all of these stay as they are:

- asset names `rusty-tv-<linux|macos|windows>-<x86_64|aarch64|armv7>` as `.tar.gz` (`.zip` for Windows),
- the program at `<asset name>/rusty-tv[.exe]` inside, and a `SHA256SUMS` file in the release,
- `rusty-tv --version` printing exactly `rusty-tv X.Y.Z`.

The update replaces the program only. When a release also changes the kiosk files under `packaging/kiosk`, say so in the
release notes: a Pi then needs `git pull && packaging/kiosk/install.sh`.

## A bad release

Delete it (or mark it as a pre-release) so that `releases/latest` points at the one before, then release a higher version with
the fix. Copies that already updated are not downgraded.
