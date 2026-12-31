# Security

## Reporting a vulnerability

Please do not open a public issue. Use GitHub's private reporting: the repository's **Security** tab, then **Report a vulnerability**.

This is an early demo maintained in spare time, so there is no promised response time. Only the latest version gets fixes.

## What the remote protects, and what it does not

The remote is a small web server on the computer running Rusty TV. A paired phone can control the pointer and keyboard, so treat
pairing as handing over the computer.

- It is meant for a trusted home network (LAN) only.
- A paired device can **see the screen**, not only control it: everything on it, including what other apps show. The
  pictures cross the network unencrypted like the rest. Turn this off in Settings > Live view.
- Traffic is plain HTTP, not encrypted. Anyone able to watch your network traffic can read the token, the PIN and what you type.
- Pairing needs the token from the QR code, or the PIN when the address is typed by hand. A short PIN is not protection against a
  determined attacker on your network.
- Do not forward the port on your router, and do not expose it to the internet through a tunnel or proxy.
- Do not run it on public, shared or guest networks.

Reports about weaknesses in pairing, input handling or wallpaper upload are welcome. The lack of encryption is known.

## Updates

Installers and the in-app update download from this repository's GitHub releases over HTTPS and check the file against the
release's `SHA256SUMS`. That catches damaged downloads, not a release published by someone who took over the repository:
the builds are not signed with a separate key. Release builds carry GitHub build provenance, which you can check with
`gh attestation verify <archive> --repo Roman8255/rusty-tv`. The automatic check can be turned off in Settings > Updates.
