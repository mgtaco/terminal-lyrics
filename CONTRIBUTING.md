# Contributing

Thanks for wanting to help! Bug reports, lyrics that come out wrong, and pull requests are all welcome.

## Reporting a bug

Open an [issue](https://github.com/mgtaco/terminal-lyrics/issues) and paste what `lyrics status` prints while the song is playing. It shows the player, the track, and where the lyrics came from, which is usually most of the answer. Say which OS and terminal you're on, too.

For lyrics that are off or missing, `cargo run --example compare_providers` shows what every provider has for the playing track, so it's easy to see whether the problem is the source or the app.

## Making a change

You'll need Rust 1.88 or newer. Before opening a PR, make sure these pass (CI runs the same on Linux, macOS and Windows):

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

A few things that keep the project tidy:

- Tests can't need a real terminal or player. Anything that would goes through the scripted fake player in `src/player/fake.rs`, or a parse function that takes the platform's raw output.
- Tests must never run `osascript`, since that pops up the macOS Automation prompt.
- A new config key or flag goes in `config.example.toml` and the README in the same PR.
- The README isn't hard-wrapped: keep each paragraph and list item on one line.
- If your change alters what the demo GIFs show, re-render them with `cargo run --example demo_gif`.
- Keep it simple, and only comment what the code can't say for itself.

Handy while working:

```bash
cargo run --example pump_dump -- 15     # dump the live player event stream
cargo run --example font_sheet          # print every glyph, to check font art
```

Commit messages are a short imperative line about what changed for the user, like "Keep running when the player closes".

By contributing you agree your work is released under the [MIT license](LICENSE).
