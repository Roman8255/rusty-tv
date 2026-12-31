# Notes for working on Rusty TV

- Rust/egui TV home screen with a phone remote. Public repository: no personal data, addresses, names of networks or passwords.
- Check with `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. Linux-only code is linted by CI.
- One commit per change, on `main` (only the owner can push there; see CONTRIBUTING.md).
- Releasing: `scripts/release.sh X.Y.Z`, and read RELEASING.md first. Installed copies update themselves from GitHub Releases,
  so asset names, `SHA256SUMS` and `--version` output are a contract.
- Raspberry Pi kiosk: `packaging/kiosk/install.sh`. Restarting it closes whatever is playing: ask first.
