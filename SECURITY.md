# Security

## Reporting a vulnerability

Please do not open a public issue. Use GitHub's private reporting: the repository's **Security** tab, then **Report a vulnerability**.

This is an early demo maintained in spare time, so there is no promised response time. Only the latest version gets fixes.

## What the remote protects, and what it does not

The remote is a small web server on the computer running Rusty TV. A paired phone can control the pointer and keyboard, so treat
pairing as handing over the computer.

- It is meant for a trusted home network (LAN) only.
- Traffic is plain HTTP, not encrypted. Anyone able to watch your network traffic can read the token, the PIN and what you type.
- Pairing needs the token from the QR code, or the PIN when the address is typed by hand. A short PIN is not protection against a
  determined attacker on your network.
- Do not forward the port on your router, and do not expose it to the internet through a tunnel or proxy.
- Do not run it on public, shared or guest networks.

Reports about weaknesses in pairing, input handling or wallpaper upload are welcome. The lack of encryption is known.
