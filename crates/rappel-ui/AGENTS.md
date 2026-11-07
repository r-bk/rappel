# rappel-ui

The scene that `rappel-render` draws, and the glyphs placed in it (vision
6.1). The root `AGENTS.md` applies; these invariants add to it.

- No GPU, no windowing and no threads. The only IO is what `rappel-text`
  does to find and read fonts.
- The workspace crates it depends on are `rappel-text`, `rappel-vt` and,
  later, `rappel-sysmon` and `rappel-config` (vision 6.2).
- The scene is in device pixels. Colors are straight, not premultiplied;
  `rappel-render` premultiplies them.
- `Fonts` returns the errors of `rappel-text` as they are: rappel-ui has
  no errors of its own, and tighterror refuses an error module whose only
  category wraps another crate's errors.
- `Fonts` remembers a face that FreeType cannot set up, so its failure is
  logged once.
