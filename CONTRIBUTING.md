# Contributing

The rules for this repository are in `AGENTS.md`. They apply to humans and
agents alike.

## Setup

1. Install [rustup](https://rustup.rs/). The toolchain pinned in
   `rust-toolchain.toml` is installed on first use.
2. Install cargo-deny: `cargo install --locked cargo-deny`.
3. In your clone, run `cargo xtask hooks`, and again whenever
   `.githooks/pre-push` changes.
4. Run `cargo xtask check`. It must pass before you push.
