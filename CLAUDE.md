# terminal-lyrics

Rules for working in this repo. Keep this file to rules: what the app does and
how it is built belongs in the README and the code, where it is kept current.
A line here that only describes the app goes stale the first time it changes.

Repo: https://github.com/mgtaco/terminal-lyrics (`origin`, branch `main`).

## Writing code

- Keep it simple.
- Do not edit code in response to a question.
- Comment only what the code cannot say: a non-obvious why, a trap, a
  workaround. Never narrate what the code does or restate a name. Keep it to a
  line or two, and delete useless or paragraph comments you come across.

## Checks

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

All three must pass before a change is called done; CI runs the same on Linux,
macOS and Windows. Tests need no terminal or player: anything that cannot be
pure goes through the scripted fake player (`src/player/fake.rs`) or a parse
function that takes the platform's raw output, so add new tests the same way.

Useful while working (see `examples/`):

```bash
cargo run --example pump_dump -- 15     # dump the live player event stream
cargo run --example demo_gif            # re-render the README demo GIFs
cargo run --example font_sheet          # print every glyph, to check font art
cargo run --example compare_providers   # what each provider has for the track
lyrics status                           # what it sees: player, track, source
```

Re-render the demo GIFs when a change alters what they show.

## Constraints

- Tests must never shell out to `osascript`: it raises the macOS Automation
  prompt. Keep platform decisions in functions that parse the probe's output.
- `src/lyrics/` is a port of DankMaterialShell's `dankgo/lyrics` (MIT, notice
  in `licenses/`) and shares its cache. Keep the lookup, request shape and cache
  format compatible with upstream, but do not name it in user-facing docs or
  code comments.
- Additions upstream lacks are fine and stay; just keep them out of the shared
  cache's track key.
- Nothing estimated or interpolated (e.g. the sweep highlight) is written to
  disk.
- A new config key or flag goes in `config.example.toml` and the README in the
  same change.
- The README is not hard-wrapped: each paragraph and list item is one line, so
  it can be edited from a phone without re-wrapping.
- Release archive names come from `.github/workflows/release.yml`;
  `install.sh`, `packaging/aur-bin/PKGBUILD` and `src/update.rs` download them
  by name, so change all four together.
- After pushing a release tag, `git pull` before the next push: the release
  workflow commits the PKGBUILD bump to `main` once the release is up.
- When trying `install.sh`, set `LYRICS_INSTALL_DIR` to a scratch directory.
  Its default, `~/.local/bin`, would replace the user's `lyrics` with the last
  release.

## After making changes

1. **Commit and push** to `origin main` only once the user has tried it and
   says it is right.

3. **Commit messages**: an imperative subject saying what changed for the
   user ("Keep running when the player closes"), no prefix, then a body only if required in
   plain prose.
