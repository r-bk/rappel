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
Shell, KWin or labwc. Those of GNOME Shell need, besides GNOME Shell itself,
PipeWire, WirePlumber, python-dbusmock, which mocks logind and the systemd
user manager, and the desktop portals with GNOME's shortcuts provider:
`sudo apt install pipewire wireplumber python3-dbusmock xdg-desktop-portal
xdg-desktop-portal-gnome gnome-control-center`.

Those of KWin skip when `kwin_wayland` is not on the `PATH`. They need the
packages above and the portal of KDE, and a GPU, or the kernel module `vgem` in
its place, since KWin takes screenshots only with OpenGL:
`sudo apt install --no-install-recommends kwin-common kwin-style-breeze
kwin-wayland xdg-desktop-portal-kde qt6-wayland`.

Those of labwc skip when `labwc` is not on the `PATH`. They need no GPU:
`sudo apt install --no-install-recommends labwc`.

GitHub runs `cargo xtask harness` every week on `main`, on the GNOME Shell,
the KWin and the labwc of Ubuntu 26.04. Run it there on a branch with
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

## Kubuntu

`cargo xtask kubuntu` runs Kubuntu 26.04 in a virtual machine, to see what
rappel does on KDE Plasma. It needs Docker, KVM, curl and ssh, 20 GB of
disk, and 8 GB of memory while it runs. The machine lives in
`~/.local/share/rappel-kubuntu`; set `RAPPEL_KUBUNTU_DIR` to keep it
elsewhere.

1. `cargo xtask kubuntu create` builds the image that holds QEMU, and
   downloads and verifies the ISO of Kubuntu, which is 5 GB.
2. `cargo xtask kubuntu start --installer` boots that ISO. Open the screen
   with `remote-viewer vnc://127.0.0.1:5901`, from the package
   `virt-viewer`, or in a browser at <http://127.0.0.1:6080/vnc.html>.
   Install Kubuntu on the whole disk, with an English (US) keyboard and a
   user named `rappel` that logs in without asking for the password. Then
   shut the machine down from its menu instead of restarting it.
3. `cargo xtask kubuntu start` boots the installed Kubuntu. Run this in its
   terminal, which installs the updates and the ssh server, lets `rappel`
   use sudo without a password, and turns the screen lock and the sleep
   off:

   ```sh
   wget http://10.0.2.2:6080/setup.sh && sh setup.sh
   ```

4. `cargo xtask kubuntu stop` and `cargo xtask kubuntu save` keep this
   state. `cargo xtask kubuntu reset` goes back to it later, and drops
   everything done in the machine since. A later `save`, such as after
   an update of Kubuntu, replaces the state.

`shell` runs a command in the machine, and `session` runs one in its
graphical session. `shell` copies files too:

```sh
cargo xtask kubuntu shell 'cat > rappel.tar.gz' < rappel.tar.gz
```

The other commands control the desktop: `shot` saves a screenshot, and
`key`, `type`, `click` and more send input. `cargo xtask kubuntu` alone
lists them all. The key names are the ones of QEMU
([QKeyCode](https://www.qemu.org/docs/master/interop/qemu-qmp-ref.html#enum-QMP-ui.QKeyCode)).

The ports of the machine are open on 127.0.0.1 only, but without a
password, so any user of the computer can see and control it while it
runs. To remove the machine, delete its directory and run
`docker network rm rappel-kubuntu` and `docker image rm rappel-kubuntu-qemu`.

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
