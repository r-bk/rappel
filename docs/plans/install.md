# M14 Install: rappel in one command, without root

Status: done.

## Why

rappel installs only from its source today: `cargo xtask install-dev`
needs a clone of the repository, the Rust toolchain and the build
packages of `CONTRIBUTING.md`. The maintainer asked for an install that a
user runs in one step and that needs no root.

Every package format of the system needs root, and every other package
manager has to be installed first (Sources). So rappel installs itself
into the user's home, as `install-dev` already does, and a release
carries a script that fetches it.

## Sources

- Installing a snap asks for an admin password: snapd's install and
  remove calls need the polkit action `io.snapcraft.snapd.manage`, which
  is `auth_admin_keep`
  ([policy](https://github.com/canonical/snapd/blob/2.78/data/polkit/io.snapcraft.snapd.policy),
  [api_snaps.go](https://github.com/canonical/snapd/blob/2.78/daemon/api_snaps.go#L75)).
  A `.deb` and a PPA need `sudo` to install. Flatpak packaging is a
  non-goal (vision 3). An AppImage would still have to install the unit,
  the D-Bus service file and the desktop file into the user's home, which
  is what rappel does here without one.
- Homebrew's installer creates its prefix, `/home/linuxbrew/.linuxbrew`,
  through `sudo`
  ([install.sh](https://github.com/Homebrew/install/blob/6e00322e1cb8d4a9f048a35857771ab8a3f4eb00/install.sh#L871)),
  and a prefix in the user's home is "new and may not yet be fully stable"
  ([custom prefixes](https://docs.brew.sh/Support-Tiers#custom-prefixes)).
  Nix's installer creates `/nix` through `sudo`, also for a single-user
  install
  ([installer](https://nix.dev/manual/nix/latest/installation/installing-binary)).
  Both are a second step besides: the manager has to be installed first.
- Every library that rappel links or opens comes with GNOME Shell on
  Ubuntu 26.04. `gnome-shell` depends on `libmutter-18-0` and
  `libgtk-4-1`, which depend on `libxkbcommon0`, `libfontconfig1`,
  `libvulkan1` and `libwayland-client0`, and `libvulkan1` recommends
  `mesa-vulkan-drivers`
  ([gnome-shell](https://packages.ubuntu.com/resolute/gnome-shell),
  [libmutter-18-0](https://packages.ubuntu.com/resolute/libmutter-18-0),
  [libgtk-4-1](https://packages.ubuntu.com/resolute/libgtk-4-1),
  [libvulkan1](https://packages.ubuntu.com/resolute/libvulkan1)).
  rappel builds SQLite in. The binary links only glibc, `libgcc_s` and
  `libxkbcommon`, and opens the others when it starts.
- The image of the Kubuntu 26.04.1 desktop carries the same libraries,
  `mesa-vulkan-drivers`, `curl` and `wget`
  ([manifest](https://cdimage.ubuntu.com/kubuntu/releases/26.04/release/kubuntu-26.04.1-desktop-amd64.manifest)).
- On Fedora the packages are `libwayland-client`, `fontconfig`,
  `vulkan-loader` and `mesa-vulkan-drivers`, which `vulkan-loader`
  recommends
  ([vulkan-loader.spec](https://src.fedoraproject.org/rpms/vulkan-loader/blob/f45/f/vulkan-loader.spec#_29),
  [libwayland-client](https://packages.fedoraproject.org/pkgs/wayland/libwayland-client/),
  [fontconfig](https://packages.fedoraproject.org/pkgs/fontconfig/fontconfig/),
  [vulkan-loader](https://packages.fedoraproject.org/pkgs/vulkan-loader/vulkan-loader/),
  [mesa-vulkan-drivers](https://packages.fedoraproject.org/pkgs/mesa/mesa-vulkan-drivers/)).
- `gnome-shell --version` prints `GNOME Shell <version>`
  ([main.c](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/50.0/src/main.c#L501-L508)),
  and `kwin_wayland --version` prints `kwin <version>`
  ([main.cpp](https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/main.cpp#L165-L169)).
  `XDG_CURRENT_DESKTOP` is a colon-separated list of desktop names
  ([desktop entry spec](https://specifications.freedesktop.org/desktop-entry-spec/latest/recognized-keys.html)).
  The XDG base directory spec names `$HOME/.local/bin` for the user's
  programs and asks distributions to put it in `PATH`
  ([spec](https://specifications.freedesktop.org/basedir-spec/latest/)).
  Fedora's `~/.bashrc` puts it in `PATH` in every bash, whether it exists
  or not
  ([dot-bashrc](https://src.fedoraproject.org/rpms/bash/blob/rawhide/f/dot-bashrc)).
- GitHub serves an asset of the latest release under
  `/releases/latest/download/<asset>`
  ([linking to releases](https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases)).
- Neither `ubuntu-desktop` nor `ubuntu-desktop-minimal` depends on `curl`,
  `wget` or `ubuntu-standard`, which depends on `wget`
  ([ubuntu-desktop-minimal](https://packages.ubuntu.com/resolute/ubuntu-desktop-minimal),
  [ubuntu-standard](https://packages.ubuntu.com/resolute/ubuntu-standard)).
  The image of the Ubuntu 26.04 desktop carries `wget` and no `curl`
  ([manifest](https://releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.manifest)).

## What

1. **This plan**, with M14 in vision 21 and the install in vision 16.
2. **`rappel install` and `rappel uninstall`.**
   - `rappel install` refuses root, into whose home it would install.
     Before it writes anything, it checks that rappel
     supports the system, and else names what is missing and writes
     nothing: GNOME Shell 50 or newer, as `gnome-shell --version`
     reports it, KDE Plasma 6.6 or newer, as `kwin_wayland --version`
     reports it, or Budgie 10.10 or newer, as `budgie-desktop --version`
     reports it, a session of one of the three when the command runs in a
     graphical one (`XDG_CURRENT_DESKTOP`), a session other than X11
     (`XDG_SESSION_TYPE`), a Vulkan adapter, as the renderer asks wgpu
     for one, `libwayland-client`, as wayland-sys loads it, and
     fontconfig, as `rappel-text` opens it. Only the desktop that
     `--desktop` names counts, or without it the one of the session, and
     without both one of the three is enough. When the system lacks only
     some of the last three, it names the `sudo apt install` command that
     adds them on Ubuntu and the `sudo dnf install` command that adds them
     on Fedora, and runs neither.
   - Unless given `--unattended`, it then checks that it runs in a
     terminal of the GNOME, Plasma or Budgie session on Wayland that it
     installs for:
     `XDG_CURRENT_DESKTOP` is set, `XDG_SESSION_TYPE` is `wayland`, and
     a compositor accepts a connection on the socket that
     `WAYLAND_DISPLAY` names, found as libwayland-client finds it. Else
     it names what it found and `--unattended`, and writes nothing.
     `--unattended` serves an install over ssh or from a script.
   - It installs for one desktop: the one of the session, or, with
     `--unattended`, the one that `--desktop gnome`, `plasma` or `budgie`
     names, which counts over the session. The named one has to be there
     and new enough too. Without a session and without `--desktop`, it
     takes the only desktop of the system that rappel supports. When there
     are several, it names them and `--desktop`, and writes nothing.
   - Unless given `--allow-downgrade`, it then runs `rappel version` of
     the copy in `~/.local/bin`, and refuses, before it writes anything,
     when that copy is newer than itself. It names both versions and
     `--allow-downgrade`, and not `install.sh`, which is one way of many
     to run it. A copy whose `rappel version` fails or prints no version
     of three numbers does not stop the install.
   - It copies the binary that runs it to `~/.local/bin/rappel`, unless
     it runs from there, and writes the files that `install-dev` writes,
     with the program pointing at that copy: the desktop file, the D-Bus
     service file, the systemd user unit, the two icons, and the
     completion script of the shell that runs the command when that is
     bash or fish, and of the other when an earlier install left it.
     For Budgie it also writes an autostart entry and adds a shortcut on
     F12 (`docs/plans/budgie.md`). The files are built into the binary. It
     copies the documents that lie next to the binary, as in the archive
     of step 3, to `doc/rappel` of the data directory: `LICENSE-MIT`,
     `LICENSE-APACHE`, `THIRD_PARTY_NOTICES.md` and
     `THIRD_PARTY_LICENSES.md`. It writes each file beside its place,
     under its name with a dot before it and `.install` after it, and
     renames it over the old one. It updates the time of the icon
     theme's directory.
   - It creates the directory of `config.kdl` when it is missing,
     `~/.config/rappel` or `rappel` in `XDG_CONFIG_HOME`, with mode 0700,
     as the XDG base directory spec asks
     ([spec](https://specifications.freedesktop.org/basedir-spec/latest/#referencing)).
     It writes no file there. rappel runs without the directory, so when
     that fails the install says so and goes on.
   - It reloads the user manager before it writes anything, so that it
     stops there when none runs, as from cron. After the last file it
     reloads it again, enables the unit, and starts it when it is not
     active. When a reload or the enable fails, it exits with an error.
     When only the start fails, as outside a graphical session, it says
     that the next graphical login starts the unit again, and that
     `systemctl --user status` says why the start failed.
   - It carries the notes of `install-dev` over: a running rappel keeps
     its old binary until `rappel restart`, and a new `dbus-1/services`
     directory is read by the session bus at the next login.
   - When `~/.local/bin` is not in `PATH`, it says so with the full path
     of the binary. When the install created the directory, it adds that
     a new login adds it where `~/.profile` adds the directory once it
     exists, as on Ubuntu, and else to add it to `PATH` in the startup
     file of the shell. When the directory was there before, the next
     login will not add it either, and it says to add it.
   - `rappel uninstall` removes the hooks of Claude Code as
     `rappel claude uninstall` does, disables the unit, removes what
     `install` writes, the scripts of both bash and fish, the documents
     and the parts that an interrupted install left included, and reloads
     the user manager. A running rappel keeps running, and the command
     says how to stop it.
   - It leaves `config.kdl`, the saved tabs in `~/.local/state/rappel`
     and the directories of both alone unless given `--purge`. It then
     removes the files, and each directory when it holds nothing else, and
     else says that the directory stays. The saved tabs are the database,
     the files that SQLite keeps beside it and a broken one that rappel
     kept aside. Of a link in the place of a directory, as a manager of
     dotfiles makes, it removes the link alone. The settings and the tabs
     go last, so that a file that it cannot remove does not stop the rest.
   - A rappel that runs during a `--purge` takes the default settings, as
     it follows `config.kdl`, and keeps its tabs in files that are gone,
     so they do not come back. Where `restore-tabs` was `#false`, the
     default turns it on, and that rappel makes a new store. The command
     and the Install page say so, since a stop would end the shells of the
     band.
   - Given `--dry-run`, it changes nothing and prints what it would do,
     also with `--purge`: the unit that it would disable, the settings of
     Claude Code that name rappel, the store of the reports of Claude
     Code, and each file and directory that it would remove. An uninstall
     removes the files that the same code finds.
   - Both print each file as it is done, and go on when the print fails,
     as into a closed pipe.
   - `cargo xtask install-dev` builds rappel and runs
     `rappel install --allow-downgrade` of the build. `uninstall-dev`
     builds it too and runs `rappel uninstall` of the build.
   - The step updates what describes the commands: `AGENTS.md`
     (Commands), vision 16 (Development), `docs/claude.md`,
     `crates/rappel/AGENTS.md` and the launchers in
     `docs/plans/completions.md`.
3. **A release on a version tag.** `.github/workflows/release.yml` runs
   when a version tag is pushed. A build job with a read-only token builds
   and packs the release, and a publish job, which alone may write,
   attests the files of the release and creates it.
   - It fails when the tag differs from the version in `Cargo.toml` or
     names a commit that is not on `main`.
   - A pull request that changes the workflow, a file in `release/`,
     `deny.toml` or `Cargo.lock` runs its build job too.
   - On `ubuntu-26.04` it builds `rappel` with `--locked --release`,
     without `SOURCE_DATE_EPOCH`, and prints the newest glibc symbol that
     the binary uses.
   - After the build, cargo-about writes the licenses of the normal and
     build dependencies of the `rappel` package, without the dev
     dependencies, outside the checkout, into `THIRD_PARTY_LICENSES.md`
     through the template `release/about.hbs`. `release/about.toml`
     accepts the licenses of `deny.toml`, MIT first, and leaves out
     rappel's own crates, which `publish = false` makes private.
   - It packs `rappel-<version>-x86_64-linux.tar.gz`: the binary,
     `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD_PARTY_NOTICES.md` and the
     licenses of the crates. It writes the tag into a copy of
     `install.sh`, writes the sums of the archive, of that `install.sh`
     and of each file in the archive into `SHA256SUMS`, attests the
     provenance of all that `SHA256SUMS` lists, and creates the GitHub
     release with the section of the version in `CHANGELOG.md` as its
     notes and with the archive, the sums and that `install.sh` as its
     assets.
   - Before the upload, the build job unpacks the archive and checks every
     sum of `SHA256SUMS`.
   - Before the upload, the build job runs that `install.sh` with a `curl`
     in `PATH` that serves the packed files, and expects the refusal of
     the runner, which has no GNOME Shell. The refusal comes from
     `rappel install`, so the fetch, the sum, the unpacking and
     `rappel version` of the script all ran. It expects no drawing in
     that log, and one from a second run in a terminal. It then runs the
     script on a damaged archive and expects the refusal of the sum.
4. **`release/install.sh`**, a POSIX shell script, which the check lints
   with shellcheck. Its work is a function that its last line calls. The
   script of the repository names no release and stops; the workflow
   writes the tag into the copy that it publishes.
   It stops unless it runs on x86_64 Linux and as a user
   other than root, draws rappel's name when stderr is a terminal, so that
   a log stays plain, fetches the archive and the sums of its own release
   with `curl` or `wget`, checks the sum, and unpacks the archive into a
   temporary directory that it removes at the end, on Ctrl-C too. It
   passes over the `curl` of snap. Given
   `--verify-attestation`, it stops before it fetches anything when `gh`
   is missing, and after the sum it runs `gh attestation verify` on the
   archive with the repository, the release workflow and the tag of the
   release, and stops when that fails, as without a login of `gh`, which
   `gh` then names. It runs `rappel version` to see that the binary runs
   on this system, and else prints the error and that rappel needs a
   system as new as Ubuntu 26.04 and a temporary directory that is not
   mounted `noexec`. Then it runs
   `rappel install` with its other arguments, such as `--allow-downgrade`
   from `sh -s -- --allow-downgrade`, and exits with its status. The one
   step is either of:

   ```sh
   curl -fsSL https://github.com/r-bk/rappel/releases/latest/download/install.sh | sh
   wget -nv -O- https://github.com/r-bk/rappel/releases/latest/download/install.sh | sh
   ```

   `download/0.20.0` in place of `latest/download` installs that release.
   Running the line again installs the latest release over the old one.
5. **`README.md`**, which GitHub shows on the repository's page: what
   rappel is, where it runs, and the licenses. What rappel needs, the lines
   of step 4 and `rappel uninstall` were there too, until the Install page
   of the website (`docs/plans/website.md`) took their place.
6. **The first release** through the workflow, and the checks under To
   verify by hand.

Steps 1 to 5 are one pull request, as the maintainer asked, each change
in a commit of its own.

## Decisions and their reasons

| Decision                                                                | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| ----------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Install into the user's home                                            | Chosen by the maintainer: no root. `install-dev` installs there since M2 and M4, and the Register call of the hotkey, D-Bus activation, the icons and the completions work from there (vision 8.5, 16)                                                                                                                                                                                                                                                           |
| The binary installs itself                                              | One implementation for developers and users, tested in Rust, and a script short enough to read before running it                                                                                                                                                                                                                                                                                                                                                 |
| Build the data files into the binary                                    | The binary alone can install and uninstall, whatever directory it was unpacked in                                                                                                                                                                                                                                                                                                                                                                                |
| The binary copies the documents                                         | Only rappel then knows the data directory, `XDG_DATA_HOME` included, and `uninstall` removes what `install` put there                                                                                                                                                                                                                                                                                                                                            |
| Check the system before writing anything                                | Chosen by the maintainer. rappel supports GNOME 50, Plasma 6.6 and Budgie 10.10 and newer (vision 4), and elsewhere the installed unit would fail at every login. `gnome-shell --version`, `kwin_wayland --version` and `budgie-desktop --version` answer outside a session too, as over ssh, and `XDG_CURRENT_DESKTOP` names the desktop of the session on a system that has more than one                                                                      |
| Check for a Vulkan adapter and the libraries that rappel opens          | Running the binary proves only glibc and `libxkbcommon`, which it links. Without a Vulkan driver and its loader, `libwayland-client` or fontconfig, rappel would fail at its first start and the hotkey would do nothing. The search for an adapter takes about 2 s                                                                                                                                                                                              |
| Ask wayland-sys whether `libwayland-client` loads                       | It has the one safe check of the library, and the tree holds it already through wayland-backend                                                                                                                                                                                                                                                                                                                                                                  |
| Name the commands of apt and dnf, and do not run them                   | Chosen by the maintainer. Both need root, which this install avoids. On Ubuntu 26.04 GNOME Shell brings every library but the Vulkan driver, which `libvulkan1` only recommends, as `vulkan-loader` does on Fedora (Sources). `mesa-vulkan-drivers` holds a software driver too, so an install of it unasked could hide that the driver of the GPU is missing. With both commands named, rappel need not find out which distribution it runs on                  |
| Start the unit when it is not active                                    | The portal binds the hotkey only while rappel runs, so without the start the hotkey would wait for the next login                                                                                                                                                                                                                                                                                                                                                |
| Fail when the user manager fails, warn when only the start fails        | Without the enabled unit rappel never starts with the session. The unit asserts `WAYLAND_DISPLAY`, so over ssh or a tty, with `--unattended`, only the start fails, and the next graphical login starts rappel                                                                                                                                                                                                                                                   |
| Reload the user manager before the first file too                       | `--unattended` serves scripts, and one that runs from cron or `su -` may have no user manager. The reload fails there, so nothing is written                                                                                                                                                                                                                                                                                                                     |
| Check the session unless given `--unattended`                           | Chosen by the maintainer: a user usually runs the install in a terminal of the desktop that rappel serves, so the install can check more there, and an install over ssh or from a script says so with `--unattended`. The name follows the `--unattended` of the install script of oh-my-zsh ([install.sh](https://github.com/ohmyzsh/ohmyzsh/blob/master/tools/install.sh))                                                                                     |
| Install for the desktop of the session                                  | Chosen by the maintainer. A program such as `budgie-desktop` shows that a desktop is installed, not that the user runs it, and the install changes the settings of Budgie                                                                                                                                                                                                                                                                                        |
| Take `--desktop` with `--unattended` alone                              | Chosen by the maintainer. In a session the desktop is known. Over ssh nothing tells which one the user runs                                                                                                                                                                                                                                                                                                                                                      |
| Refuse several desktops without `--desktop`                             | A choice by rappel could be the wrong one. A system with one desktop that rappel supports needs no name                                                                                                                                                                                                                                                                                                                                                          |
| Connect to the socket of `WAYLAND_DISPLAY` with the standard library    | A set variable does not show that a compositor runs. The socket is found by the rule of wayland-client ([conn.rs](https://docs.rs/crate/wayland-client/0.31.15/source/src/conn.rs)), and a function of a path and a runtime directory can be tested without changing the environment                                                                                                                                                                             |
| Refuse an X11 session even with `--unattended`                          | rappel is a Wayland client only (vision 3), so the unit would fail at every login of that session. Over ssh `XDG_SESSION_TYPE` is `tty` or unset, and passes ([pam_systemd](https://www.freedesktop.org/software/systemd/man/latest/pam_systemd.html))                                                                                                                                                                                                           |
| Require `XDG_SESSION_TYPE` to be `wayland` unless given `--unattended`  | Chosen by the maintainer. GDM sets it for the session it starts ([gdm-session.c](https://gitlab.gnome.org/GNOME/gdm/-/blob/50.0/daemon/gdm-session.c#L2894-L2898)), and gnome-session hands it on to the user manager and so to rappel's tabs ([gsm-util.c](https://gitlab.gnome.org/GNOME/gnome-session/-/blob/50.0/gnome-session/gsm-util.c#L46-L52)). A session that logind does not know, such as a compositor started by hand from a tty, has none or `tty` |
| Leave a running rappel alone, on install and on uninstall               | A stop would end the shells of the band (`docs/plans/dropdown.md`), and the user may run the command in a tab of it. `rappel restart` and `systemctl --user stop` remain the user's to run                                                                                                                                                                                                                                                                       |
| The completions of the shell that runs the command                      | Chosen by the maintainer for `install-dev` (`docs/plans/completions.md`). `sh`, `dash` and `xtask` join `cargo` and `rustup` among the processes skipped, so that the shell above the script or above `cargo xtask` counts, and `$SHELL` serves when no shell is above                                                                                                                                                                                           |
| Rewrite a completion script that is already there                       | An update from another shell would leave it as the older release wrote it, without the new commands                                                                                                                                                                                                                                                                                                                                                              |
| Remove the scripts of both shells                                       | An install from the other shell would leave its script behind (`docs/plans/completions.md`)                                                                                                                                                                                                                                                                                                                                                                      |
| `uninstall-dev` runs `uninstall` of the build                           | A copy installed before `rappel uninstall` exists has no such command                                                                                                                                                                                                                                                                                                                                                                                            |
| No terminfo                                                             | `xterm-rappel` is used only where the system finds it, since root and other users do not read `~/.terminfo` (`docs/plans/terminfo.md`). `rappel terminfo install` stays the way to add it, through `sudo`                                                                                                                                                                                                                                                        |
| Bundle no library                                                       | Every library is on Ubuntu 26.04 with GNOME already (Sources), and the Vulkan driver must match the user's GPU and kernel                                                                                                                                                                                                                                                                                                                                        |
| Build on `ubuntu-26.04`                                                 | The binary runs where glibc is as new as the newest glibc symbol it uses. GNOME 50 is rappel's floor and Ubuntu 26.04 its first target (vision 4)                                                                                                                                                                                                                                                                                                                |
| x86_64 alone at first                                                   | No build for aarch64 has run anywhere yet, and the check does not run on an aarch64 runner                                                                                                                                                                                                                                                                                                                                                                       |
| Leave `SOURCE_DATE_EPOCH` unset in the build                            | `rappel info` and the About window show when the release was built, as they do for any other build                                                                                                                                                                                                                                                                                                                                                               |
| Build before cargo-about, and its output outside the checkout           | `rappel info` adds `-dirty` to the commit when the tree has changes                                                                                                                                                                                                                                                                                                                                                                                              |
| Fail on a tag that differs from `Cargo.toml` or is not on `main`        | The archive's name and `rappel version` must agree. The workflow runs no check of its own, and `main` has passed the check                                                                                                                                                                                                                                                                                                                                       |
| Ship the licenses of the crates                                         | The MIT license asks that its notice go with every copy, and Apache-2.0 that every recipient get a copy of it ([MIT](https://opensource.org/license/mit), section 4 of [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0)). Build dependencies count, since build scripts put generated code into the binary. taiki-e/install-action installs cargo-about as it installs cargo-deny                                                                       |
| Write permissions in the publish job alone                              | It runs only on a tag. The check, and the build job, which runs the code of a pull request, keep a read-only token                                                                                                                                                                                                                                                                                                                                               |
| Run the release workflow on pull requests that change it                | Otherwise its steps run only when a tag is pushed, where a broken one would hold the release up. `Cargo.lock` and `deny.toml` count, since cargo-about fails on a license that `about.toml` lacks, and nothing else compares the two lists                                                                                                                                                                                                                       |
| `SHA256SUMS` and a provenance attestation                               | The sum catches a broken download. The attestation lets a user check that this workflow built the archive from the tag, with `--signer-workflow` and `--source-ref` ([attestations](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations), [gh attestation verify](https://cli.github.com/manual/gh_attestation_verify))                                                                              |
| List each file of the archive in `SHA256SUMS`, and attest the list      | Chosen by the maintainer: a user can check the installed `~/.local/bin/rappel` without the archive, since `rappel install` copies the binary as it is. actions/attest takes the files to attest from the list ([subject-checksums](https://github.com/actions/attest#identify-subjects-with-checksums-file)). `install.sh` looks up the archive by its full name, so the other lines do not disturb it                                                           |
| Write the tag into the released `install.sh`                            | The script fetches the archive and the sums of its own release, even when a new release lands meanwhile, and `download/<version>/install.sh` installs that version                                                                                                                                                                                                                                                                                               |
| The work in a function called on the last line                          | A download cut short runs nothing                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `wget -nv` and `curl -fsSL` in the lines                                | Both print a failed download. With `wget -q` a failed download would look like success, since `sh` runs an empty script and exits with 0                                                                                                                                                                                                                                                                                                                         |
| `curl` first in the install of the website                              | Chosen by the maintainer. For each download `wget -nv` prints the URL that GitHub redirects to, which is signed and hundreds of characters long, and `curl -fsSL` prints nothing. Its later commands use `wget`, which the desktop of Ubuntu carries (Sources)                                                                                                                                                                                                   |
| `curl` or `wget`                                                        | Ubuntu's desktop depends on neither (Sources)                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Pass over the `curl` of snap                                            | It is confined, with a `/tmp` of its own, so it cannot write into the temporary directory of the script ([curl-snap](https://github.com/boukendesho/curl-snap/issues/1), [forum](https://forum.snapcraft.io/t/classic-confinement-request-for-curl/24611)). rustup-init passes over it too ([rustup-init.sh](https://github.com/rust-lang/rustup/blob/master/rustup-init.sh))                                                                                    |
| `install.sh` checks the system and the architecture first               | The archive holds a binary for x86_64 Linux alone                                                                                                                                                                                                                                                                                                                                                                                                                |
| The script of the repository names no release and stops                 | Chosen by the maintainer. The workflow writes the tag into the copy that it publishes, so that the script and the archive come from one tag: a script from `main` can expect an archive or arguments that the latest release lacks. The line fetches the copy of the latest release                                                                                                                                                                              |
| Verify the attestation in `install.sh` only with `--verify-attestation` | Chosen by the maintainer: the script removes the archive it fetched, so a user who wants the check cannot run it by hand, and `gh`, which must be logged in, is needed only with the option. The name follows GitHub's artifact attestations and `gh attestation verify`, as Homebrew's `HOMEBREW_VERIFY_ATTESTATIONS` does ([Manpage.md](https://github.com/Homebrew/brew/blob/master/docs/Manpage.md))                                                         |
| Refuse root                                                             | Root logs into no GNOME session ([gdm3.gdm-password.pam](https://salsa.debian.org/gnome-team/gdm/-/blob/debian/latest/debian/gdm3.gdm-password.pam)), so an install as root is a mistake. It would write into root's home, where rappel never starts, or leave files of root in the user's home, which the user's next install cannot replace                                                                                                                    |
| Write each file beside its place and rename it over the old one         | No reader, such as GNOME Shell, which watches the applications directory, sees half a file, and an interrupted install leaves the old file whole. A link in the place of a file is replaced, not followed. The part's name ends in `.install`, which no reader of the directories loads                                                                                                                                                                          |
| Refuse to replace a newer rappel without `--allow-downgrade`            | An older rappel leaves the stores of a newer one alone, so it starts with one tab and saves none. `install.sh` runs the install without a terminal, so it cannot ask. Chosen by the maintainer: the name says what it allows, after the `--allow-downgrades` of apt-get, which keeps downgrades apart from `--assume-yes` ([apt-get(8)](https://manpages.debian.org/trixie/apt/apt-get.8.en.html)), as `--unattended` stays apart here                           |
| `install-dev` passes `--allow-downgrade`                                | A developer installs the build of their branch, whatever version its `Cargo.toml` names                                                                                                                                                                                                                                                                                                                                                                          |
| shellcheck in the check                                                 | The script is the first thing of rappel that a user runs. Ubuntu packages shellcheck                                                                                                                                                                                                                                                                                                                                                                             |
| Updates by running the line again                                       | It needs no code in rappel. A `rappel update` would need an HTTP client in rappel                                                                                                                                                                                                                                                                                                                                                                                |

## Hidden behaviour changes

- `cargo xtask install-dev` starts the unit of rappel when it is not
  active. Until now it only enabled the unit.
- `install-dev` run without a shell above it, such as from `make` or an
  editor, installs the completion script of `$SHELL` when that is bash or
  fish, and the shell above `sh` or `dash` counts rather than them. Until
  now it installed no script then.
- `install-dev` refuses a system that has none of GNOME Shell 50 or newer,
  KDE Plasma 6.6 or newer, and Budgie 10.10 or newer, the session of another
  desktop, and a library that rappel opens and that does not load.
- `install-dev` only warns when the start of the unit fails.
- `install-dev` stops before it writes anything when no user manager
  runs. Until now it wrote the files and then failed.
- `install-dev` rewrites the completion script of the other shell when an
  earlier install left it.
- `cargo xtask uninstall-dev` builds rappel first. Until now it ran no
  build.
- `install-dev` refuses root.
- `install-dev` refuses to run outside a GNOME, Plasma or Budgie session on
  Wayland, such as over ssh, and refuses an X11 session.
- `install-dev` and `uninstall-dev` print what `rappel install` and
  `rappel uninstall` print: the files on stdout, each as it is done, and
  the notes on stderr after `rappel:`. Until now they printed the files
  and the notes on stderr after `xtask:`.
- `install-dev` creates the directory of `config.kdl`.
- `rappel --help` and the completion scripts list `install` and
  `uninstall`.
- `cargo xtask check` needs shellcheck (`CONTRIBUTING.md`).
- `rappel install --unattended` outside a session refuses a system with
  more than one desktop that rappel supports, unless given `--desktop`.
  Until now it installed there.
- The install runs the program of the desktop that it installs for, to learn
  its version, and no longer those of the others. Without a session and
  without `--desktop` it still runs all three.
- In the session of another desktop, such as Sway, the install no longer
  names the desktops that the system lacks too. With `--desktop` it installs
  there.

## Limits

- A system with a glibc older than Ubuntu 26.04's cannot run the binary.
- The install is checked on Ubuntu 26.04 with GNOME, on Kubuntu 26.04, on
  Ubuntu Budgie 26.04 and on Fedora 45 Workstation alone. Ubuntu 26.10 and
  the other editions and releases of Fedora, with GNOME 50, Plasma 6.6 or
  Budgie 10.10, pass the check of the system and are expected to carry the
  same libraries, unchecked. Other desktops are refused until they are
  supported.
- No archive for aarch64.
- The line needs `wget` or `curl`.
- A new release arrives only when the user runs the line again, and
  nothing tells them that one is out.
- An older release installed over a newer one with `--allow-downgrade`
  finds a store of a newer schema, leaves it alone and starts with one tab
  until a newer rappel runs again (`docs/plans/resume-after-restart.md`).
- A rappel started by hand, outside its unit, counts as none: the start of
  the unit then fails, and the install says that the next graphical login
  starts the unit again.
- A home path with a character other than letters, digits and `/._+-`
  cannot go into the installed files unquoted, and `rappel install` says
  so.
- `TERM` stays `xterm-256color` unless the user runs
  `rappel terminfo install`, which asks for `sudo`.
- The line trusts github.com and the repository. The attestation serves
  those who check, by hand or with `--verify-attestation`, which needs
  `gh` [2.68.0](https://github.com/cli/cli/releases/tag/v2.68.0) or newer
  with a login. The
  [package of Ubuntu 26.04](https://packages.ubuntu.com/resolute/gh) is
  older. Only a tag has an attestation, so no pull request tests the
  check, and only a run by hand does.

## To verify by hand

Done in December 2026: rappel is installed and in daily use on Ubuntu
26.04, and the maintainer takes that use in place of the steps below.
They stay for whoever looks for a regression.

On a fresh Ubuntu 26.04 with GNOME, in a new account without `sudo`:

- the line installs rappel, the hotkey shows the band without a new
  login, and the top bar and the dock show rappel's icons;
- the install names the full path of `rappel`, and after the next login
  `rappel` is in `PATH` and `rappel toggle` starts a rappel that was quit;
- the tabs take their names from the shell, and `rappel info` shows the
  version, the commit and the date of the release;
- the line run again in a tab of rappel installs over it, and
  `rappel restart` brings the new version;
- the line of an older release refuses to replace the newer one, and
  with `sh -s -- --allow-downgrade` it replaces it;
- the line run over ssh names what it found and `--unattended`, and
  writes nothing; with `sh -s -- --unattended` it installs, says that
  rappel starts with the next graphical login, and it does;
- the line ending in `sh -s -- --verify-attestation` verifies the
  archive with `gh` and installs it, and without `gh` it says so and
  fetches nothing; the commands under Check where a release comes from on
  the Install page verify the archive and `~/.local/bin/rappel` too;
- on Kubuntu 26.04 the line installs rappel too (`docs/plans/kde.md`), and
  in the session of another desktop, such as Sway, it names what is missing
  and writes nothing;
- on Fedora 45 Workstation both lines install rappel, the
  hotkey works after GNOME asks once to add it, and after a reboot rappel
  starts by itself with its tabs. Seen with 0.25.0 in a virtual machine
  without a GPU, where SELinux denied rappel nothing;
- on Ubuntu Budgie 26.04 `rappel install` in Xfce Terminal, the terminal of
  Budgie, starts rappel and adds F12, which works at once and after a
  restart, and `rappel uninstall` removes both. Seen in December 2026 in a
  virtual machine without a GPU, with a build from the source and not with
  the line;
- `rappel uninstall` removes every file that the install wrote, and
  nothing of rappel starts at the next login.

## Progress

- [x] Plan
- [x] `rappel install` and `rappel uninstall`
- [x] `install.sh`
- [x] The release workflow
- [x] `README.md`
- [x] The first release and the checks by hand
