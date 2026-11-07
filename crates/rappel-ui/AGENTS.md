# rappel-ui

The scene that `rappel-render` draws (vision 6.1). The root `AGENTS.md`
applies; these invariants add to it.

- No GPU, no windowing and no threads. The workspace crates it depends on
  are `rappel-text`, `rappel-vt` and, later, `rappel-sysmon` and
  `rappel-config` (vision 6.2).
- The scene is in device pixels. Colors are straight, not premultiplied;
  `rappel-render` premultiplies them.
