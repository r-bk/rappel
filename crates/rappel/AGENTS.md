# rappel

The binary (vision 6.1): it wires the library crates together. The root
`AGENTS.md` applies; these invariants add to it.

- Until `rappel-vt` and `rappel-ui` exist, it draws the textlab sample,
  `crates/rappel-textlab/fixtures/sample.txt`, and below it the character
  typed last, as the window plan says.
- The app ID `io.rbk.rappel` names the window and the desktop file in
  `data/`, so the two change together (vision 16).
- Logs go to stderr. `RAPPEL_LOG` sets the filter, and the default is
  `warn`. Release builds compile `debug` and `trace` out (vision 16.1).
- Tests that need GNOME Shell run in a `rappel-harness` session and are
  `#[ignore]`.
