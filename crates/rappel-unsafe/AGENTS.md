# rappel-unsafe

The only crate allowed to contain unsafe code (vision 6.3). The root
`AGENTS.md` applies; these invariants add to it.

- It exports safe functions and types only, never a `pub unsafe fn`.
- Every unsafe block has a `// SAFETY:` comment, which clippy's
  `undocumented_unsafe_blocks` lint enforces, and every item has a test.
- A new item needs the maintainer's approval.
- Each item lives in a module of its own behind a feature, so that a crate
  builds only the dependencies of the items it uses: `wayland` for
  `WaylandSurfaceHandle`.
- `WaylandSurfaceHandle` hands out the raw pointer of a `wl_surface`. Nothing
  may destroy that surface while something made from the handle, such as a
  wgpu surface, still lives. In rappel that binds `rappel-linux` and the
  surface that rappel draws into: the band's, or in window mode the
  toplevel's.
- libwayland-client is loaded at run time (`dlopen`), so building needs
  nothing from it.
