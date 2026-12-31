# Contributing

Bug reports, ideas and pull requests are welcome. Vulnerabilities go through [SECURITY.md](SECURITY.md), not public issues.

## How changes get in

`main` is protected: only the maintainer pushes to it. Everyone else forks the repository and opens a pull request, which the
maintainer reviews and merges once CI (`ci-ok`) is green. Releases and version tags are the maintainer's alone
([RELEASING.md](RELEASING.md)).

## Before you open a pull request

```sh
cargo fmt --all
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
node web/games/fuzz.test.js   # if you touched the games
```

- One topic per pull request, with a commit message that says why.
- Keep it small and fast: it has to run well on a Raspberry Pi. Explain any new dependency; `cargo deny check` must pass.
- A change on screen comes with a picture. `scripts/screenshots.sh` draws them from made-up data.
- Tests must not touch the real settings, move the pointer or need a network.
- Never commit passwords, tokens, Wi-Fi names, addresses, host names or other personal data, in code or in pictures.
- Code, comments and documentation are in English.

## Terms

By contributing you agree that your work is published under the project's [MIT license](LICENSE), and you confirm that you
have the right to submit it. Code and pictures copied from elsewhere need a compatible license and a note of where they came
from. The maintainer may decline any change.

## Running it

See [Run](README.md#run). Debug builds never update themselves. To try the updater against your own server, start a debug build
with `RUSTY_TV_UPDATE_URL=http://127.0.0.1:8000`, which must answer like GitHub's `releases/latest` and `releases/download`.
