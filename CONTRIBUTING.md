# Contributing

The rules for this repository are in `AGENTS.md`. They apply to humans and
agents alike.

## Setup

1. Install [rustup](https://rustup.rs/). The toolchain pinned in
   `rust-toolchain.toml` is installed on first use.
2. Install cargo-deny: `cargo install --locked cargo-deny`.
3. Install taplo, which formats the TOML files:
   `cargo install --locked taplo-cli`.
4. Install nightly rustfmt, which merges imports:
   `rustup toolchain install nightly --profile minimal --component rustfmt`.
5. Install cargo-fuzz, which `cargo xtask fuzz` runs on that nightly
   toolchain, and g++, with which it builds libFuzzer:
   `cargo install --locked cargo-fuzz` and `sudo apt install g++`.
6. Install pkg-config and the FreeType, PipeWire and xkbcommon development
   files, which the build finds and links against, libclang, with which the
   PipeWire bindings are generated, and Mesa's Vulkan drivers, whose
   software driver the GPU tests run on:
   `sudo apt install pkg-config libfreetype-dev libpipewire-0.3-dev
   libxkbcommon-dev libclang-dev mesa-vulkan-drivers`.
7. In your clone, run `cargo xtask hooks`, and again whenever
   `.githooks/pre-push` changes.
8. Run `cargo xtask check`. It must pass before you push.

## Harness

`cargo xtask harness` runs the tests that start an isolated headless GNOME
Shell. Besides GNOME Shell itself, they need PipeWire, WirePlumber,
python-dbusmock, which mocks logind, and the desktop portals with GNOME's
shortcuts provider:
`sudo apt install pipewire wireplumber python3-dbusmock xdg-desktop-portal
xdg-desktop-portal-gnome gnome-control-center`.
