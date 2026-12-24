# Contributing

The rules for this repository are in `AGENTS.md`. They apply to humans and
agents alike.

## License

rappel is licensed under the [Apache License, Version 2.0](LICENSE-APACHE)
or the [MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in rappel by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.

## Setup

1. Install [rustup](https://rustup.rs/). The toolchain pinned in
   `rust-toolchain.toml` is installed on first use.
2. Install cargo-deny 0.20.2, the version of the CI:
   `cargo install --locked cargo-deny@0.20.2`.
3. Install taplo 0.10.0, the version of the CI, which formats and checks
   the TOML files: `cargo install --locked taplo-cli@0.10.0`.
4. Install shellcheck 0.11.0, the version of the CI and of Ubuntu 26.04
   ([shellcheck](https://packages.ubuntu.com/resolute/shellcheck)), which
   checks the `*.sh` files: `sudo apt install shellcheck`.
5. Install nightly rustfmt, which merges imports and checks that they are
   merged:
   `rustup toolchain install nightly --profile minimal --component rustfmt`.
6. Install cargo-fuzz, which `cargo xtask fuzz` runs on that nightly
   toolchain, and g++, with which it builds libFuzzer:
   `cargo install --locked cargo-fuzz` and `sudo apt install g++`.
7. Install pkg-config and the PipeWire and xkbcommon development files,
   which the build finds and links against, the FreeType ones, which the
   `freetype` feature and so `cargo xtask check` need, libclang, with which
   the PipeWire bindings are generated, and Mesa's Vulkan drivers, whose
   software driver the GPU tests run on:
   `sudo apt install pkg-config libfreetype-dev libpipewire-0.3-dev
   libxkbcommon-dev libclang-dev mesa-vulkan-drivers`.
8. Run `cargo xtask check` to reproduce locally what the CI checks.

## Harness

`cargo xtask harness` runs the tests that start an isolated headless GNOME
Shell. Besides GNOME Shell itself, they need PipeWire, WirePlumber,
python-dbusmock, which mocks logind and the systemd user manager, and the
desktop portals with GNOME's shortcuts provider:
`sudo apt install pipewire wireplumber python3-dbusmock xdg-desktop-portal
xdg-desktop-portal-gnome gnome-control-center`.

GitHub runs it every week on `main`, on the GNOME Shell of Ubuntu 26.04.
Run it there on a branch with
`gh workflow run harness.yml --ref <branch>`. When a test fails, the run
keeps the logs of its session for a week, under the artifact `sessions`.

The test in `crates/rappel/tests/unicode.rs` runs
[ucs-detect](https://github.com/jquast/ucs-detect) 2.3.13 in the band, and
skips when `ucs-detect` is not on the `PATH`. It comes from PyPI only, so
install it into a virtual environment of Python, which needs
`python3-venv`, and link it into a directory on the `PATH`:

```sh
sudo apt install python3-venv
python3 -m venv ~/.local/share/ucs-detect
~/.local/share/ucs-detect/bin/pip install ucs-detect==2.3.13
ln -s ~/.local/share/ucs-detect/bin/ucs-detect ~/.local/bin/
```

Leave the `bin` directory of the virtual environment off the `PATH`: its
`python3` would hide the one of the system, with which the harness starts
python-dbusmock.

## Measurements

`measure`, a binary of `rappel-harness`, times in the harness session
the start-up, the exit, the key latency, the frame pacing and the
throughput of the terminals that its command line names: rappel, Ptyxis,
foot and Alacritty. Install the three besides rappel with `sudo apt
install ptyxis foot alacritty`, build `measure` with rappel and name the
terminals:

```sh
cargo build --release -p rappel -p rappel-harness --bins
target/release/measure --rappel target/release/rappel \
    --ptyxis /usr/bin/ptyxis --foot /usr/bin/foot \
    --alacritty /usr/bin/alacritty
```

`--pause 20000` waits 20 s before each start and each exit, long enough
for an NVIDIA GPU on nouveau, which the client before may have woken, to
power down again.

For frame pacing, `measure` records 2 s of the frames of each terminal
while it prints `seq`. `--flood 5000` records 5 s, and `--flood 0`
leaves frame pacing out.

For throughput, build vtebench in a directory of its own, at the commit
that the terminal plan was measured with, and add its binary and its
benchmarks to the command line above:

```sh
git clone https://github.com/alacritty/vtebench ~/vtebench
git -C ~/vtebench checkout ead80032e57dee2e75f0b51f2ea67528647d9944
(cd ~/vtebench && cargo build --release)
target/release/measure --rappel target/release/rappel \
    --ptyxis /usr/bin/ptyxis --foot /usr/bin/foot \
    --alacritty /usr/bin/alacritty \
    --vtebench ~/vtebench/target/release/vtebench \
    --benchmarks ~/vtebench/benchmarks
```

Each terminal then runs vtebench once, at the grid of rappel's band,
which takes a few minutes. Without `--rappel` the terminals keep their
own sizes.

## vttest

Step 20 of the terminal plan checks the basics of vttest. Install it
with `sudo apt install vttest`, start `rappel run --window`, and run
`vttest -u 24x80.80` in it: `-u` keeps vttest in UTF-8, and `24x80.80`
keeps it at 80 columns.
