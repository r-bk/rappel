# rappel-unsafe

The only crate allowed to contain unsafe code (vision 6.3). The root
`AGENTS.md` applies; these invariants add to it.

- It exports safe functions and types only, never a `pub unsafe fn`.
- Every unsafe block has a `// SAFETY:` comment, which clippy's
  `undocumented_unsafe_blocks` lint enforces, and every item has a test.
- A new item needs the maintainer's approval.
- Each item lives in a module of its own behind a feature, so that a crate
  builds only the dependencies of the items it uses: `wayland` for
  `WaylandSurfaceHandle`, `fontconfig` for `FontCharset` and
  `pattern_bool`.
- `WaylandSurfaceHandle` hands out the raw pointer of a `wl_surface`. Nothing
  may destroy that surface while something made from the handle, such as a
  wgpu surface, still lives. In rappel that binds `rappel-linux` and the
  surface that rappel draws into: the band's, or in window mode the
  toplevel's.
- libwayland-client is loaded at run time (`dlopen`), so building needs
  nothing from it.
- `FontCharset` holds a reference to the charset of a fontconfig font,
  taken from its pattern, so it stays valid after the pattern and the font
  set that held it are gone. libfontconfig is loaded at run time too, as
  the fontconfig crate loads it; the `dlopen` feature tells the calls of
  `ffi_dispatch!` so.
- `pattern_bool` reads a yes/no value of a fontconfig pattern, such as
  `antialias` or `hinting`, which the fontconfig crate cannot read.
