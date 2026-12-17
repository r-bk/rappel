# Bootstrap: vision, working rules, local checks

Status: done. `docs/plans/ci.md` has since moved the check from a
pre-push hook to a GitHub CI.

## Why

The repository starts empty. Before any terminal code, it needs two things:
a shared picture of what rappel is and how it is built, and rules that agents
and humans follow when they change it. There is no CI, so the checks that
guard the main branch run locally.

## What

Two stacked pull requests:

1. **Vision.** `docs/vision.md` with the product vision and high-level
   architecture, and this plan.
2. **Rules and tooling.**
   - A Cargo workspace with a pinned toolchain and workspace lints that forbid
     unsafe code.
   - An `xtask` crate whose `cargo xtask check` runs formatting, an ASCII
     scan, a lint inheritance check, cargo-deny, clippy and tests. A
     pre-push hook, installed by `cargo xtask hooks`, runs it.
   - `deny.toml` with the license allowlist.
   - `AGENTS.md` with the working rules, `CLAUDE.md` that imports it,
     `CONTRIBUTING.md` for humans, and an ADR template.

The repository allows rebase merges only.

## Decisions and their reasons

| Decision                                                                                                                                        | Reason                                                                                                                                                                                                                        |
| ----------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Wayland only on Linux, GNOME 50+ first                                                                                                          | Ubuntu 26.04 LTS is the first target and ships GNOME 50, which has every protocol and portal rappel relies on                                                                                                                 |
| No GUI toolkit; smithay-client-toolkit and our own widgets                                                                                      | Full control over drop-down behaviour and rendering; the look comes from the desktop's settings, read through the Settings portal as GTK 4 does                                                                               |
| No GNOME Shell extension                                                                                                                        | Chosen by the maintainer. The drop-down on GNOME is best effort, with the limits listed in vision 8.4                                                                                                                         |
| wgpu                                                                                                                                            | One renderer for Vulkan now and Metal and DX12 later                                                                                                                                                                          |
| The `vte` crate as the VT parser                                                                                                                | A mature, fast parser under MIT OR Apache-2.0; rappel writes the dispatch and the state on top                                                                                                                                |
| Ptyxis as the text baseline                                                                                                                     | It is Ubuntu's default terminal, and its look is the bar to meet before tuning further                                                                                                                                        |
| Unsafe code only in `rappel-unsafe`                                                                                                             | Keeps every other crate under `forbid(unsafe_code)` and makes the unsafe surface small and reviewable                                                                                                                         |
| Permissive dependency licenses, checked by cargo-deny                                                                                           | Keeps the MIT project free of copyleft through transitive dependencies                                                                                                                                                        |
| Reading other terminals' code only when it is MIT-licensed; desktop components such as GTK and VTE only to learn their behaviour, never to copy | Chosen by the maintainer, to keep borrowed ideas license-clean                                                                                                                                                                |
| KDL for the config file, read through the `kdl` crate's document model without serde                                                            | Idiomatic KDL (arguments, properties, children), errors that name their place in the file, and edits that keep the user's comments. YAML's Rust support is serde-based and drops comments when it writes; TOML was not wanted |
| Plans and ADRs in the repository                                                                                                                | Agents and humans read the same versioned context                                                                                                                                                                             |
| No comments in code except tests and `// SAFETY:`                                                                                               | Commit messages carry the why; tests explain what they exercise                                                                                                                                                               |
| Rebase merges only                                                                                                                              | Keeps a linear history where every commit is reviewed as written                                                                                                                                                              |

## Progress

- [x] Vision pull request
- [x] Rules and tooling pull request
- [x] Only rebase merging enabled on GitHub
