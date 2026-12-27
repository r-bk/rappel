# rappel

rappel is a GPU-accelerated drop-down terminal: a hotkey shows it at the
top of the screen and hides it again. It can also run as an ordinary
window. It has tabs and splits, follows the dark and light style of the
desktop, and can draw a system monitor next to the terminal.

It also has a small integration with
[Claude Code](https://code.claude.com/docs/en/overview): a tab shows the
status of the session that runs in it, a session can resume after a
restart of rappel, and the system monitor can show the sessions and the
usage ([docs/claude.md](docs/claude.md)).

## What it needs

- GNOME Shell 50 or newer, KDE Plasma 6.6 or newer, or Budgie 10.10 or
  newer, on Wayland, such as on Ubuntu 26.04, Kubuntu 26.04, Ubuntu Budgie
  26.04 and Fedora 45
- an x86_64 machine with a Vulkan driver, such as Mesa's

## Install

Run this in a terminal of the GNOME, Plasma or Budgie session where you
use rappel, as yourself and without `sudo`:

```sh
curl -fsSL https://github.com/r-bk/rappel/releases/latest/download/install.sh | sh
```

or, with wget, since Ubuntu's desktop comes without curl:

```sh
wget -nv -O- https://github.com/r-bk/rappel/releases/latest/download/install.sh | sh
```

The script fetches the archive of the latest release, checks it against
the release's `SHA256SUMS` and runs `rappel install`. That checks that
rappel supports the system and that it runs in a GNOME, Plasma or Budgie
session on Wayland before it writes anything, and installs rappel into your
home:
the binary into `~/.local/bin`, and its desktop file, D-Bus service,
systemd user unit, icons and licenses into `~/.local/share`. It creates
`~/.config/rappel` for your settings, which go to `config.kdl` there, and
`rappel config defaults` prints every setting. Then it starts rappel. On
its first start the desktop asks you to confirm the hotkey. Budgie does not
ask: there the install adds F12 to your keyboard shortcuts, unless F12 has
another use.

To update, run the same command again. To install a given release, put
`download/<version>` in place of `latest/download`. The install refuses
to replace a newer rappel unless given `--allow-downgrade`, as in this
install of 0.20.0 over a newer release:

```sh
wget -nv -O- https://github.com/r-bk/rappel/releases/download/0.20.0/install.sh | sh -s -- --allow-downgrade
```

To install over ssh or from a script, outside the session, give the
install `--unattended`. It then needs no graphical session, but still
refuses an X11 session, and the session of another desktop unless you name
one with `--desktop`. rappel starts at the next login if it cannot start
now:

```sh
wget -nv -O- https://github.com/r-bk/rappel/releases/latest/download/install.sh | sh -s -- --unattended
```

Outside a session, on a system with more than one desktop that rappel
supports, name yours with `--desktop gnome`, `--desktop plasma` or
`--desktop budgie`:

```sh
wget -nv -O- https://github.com/r-bk/rappel/releases/latest/download/install.sh | sh -s -- --unattended --desktop budgie
```

### Check an archive

The archive of a release comes with a signed statement of how it was
built. To check that an archive was built by rappel's release workflow
from the tag of its version, and has not changed since, download it and
run [`gh attestation verify`](https://cli.github.com/manual/gh_attestation_verify)
on it. That needs `gh`
[2.68.0](https://github.com/cli/cli/releases/tag/v2.68.0) or newer, logged
in. The [package of Ubuntu 26.04](https://packages.ubuntu.com/resolute/gh)
is older, so install `gh`
[from GitHub](https://github.com/cli/cli/blob/trunk/docs/install_linux.md)
there:

```sh
wget https://github.com/r-bk/rappel/releases/download/0.20.0/rappel-0.20.0-x86_64-linux.tar.gz
gh attestation verify rappel-0.20.0-x86_64-linux.tar.gz -R r-bk/rappel \
  --signer-workflow r-bk/rappel/.github/workflows/release.yml \
  --source-ref refs/tags/0.20.0
```

With such a `gh`, `install.sh` makes the same check before it installs
when given `--verify-attestation`:

```sh
wget -nv -O- https://github.com/r-bk/rappel/releases/latest/download/install.sh | sh -s -- --verify-attestation
```

### Check an installed rappel

`SHA256SUMS` lists the files inside the archive too, and the install
copies the binary as it is. To check an installed rappel against its
release, run this with the version that you installed:

```sh
wget -nv -O- https://github.com/r-bk/rappel/releases/download/0.20.0/SHA256SUMS |
  sed -n 's|  .*/rappel$|  .local/bin/rappel|p' | env -C ~ sha256sum -c
```

The signed statement covers every file that `SHA256SUMS` lists, so `gh`
can check the binary as it checks the archive:

```sh
gh attestation verify ~/.local/bin/rappel -R r-bk/rappel \
  --signer-workflow r-bk/rappel/.github/workflows/release.yml \
  --source-ref refs/tags/0.20.0
```

## Uninstall

```sh
rappel uninstall
```

It removes what the install wrote, and the hooks and the status line
that rappel added to the settings of Claude Code. A running rappel keeps
running until it quits. Your settings in `~/.config/rappel` and your saved
tabs in `~/.local/state/rappel` stay, unless you give the uninstall
`--purge`. Run `rappel quit` before a purge, since a running rappel may
save its tabs again. With `--dry-run` the uninstall only prints what it
would remove.

## Build from source

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

rappel is licensed under either of the [Apache License 2.0](LICENSE-APACHE)
or the [MIT license](LICENSE-MIT), at your option.
