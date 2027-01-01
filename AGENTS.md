# Working in this repository

These rules apply to agents and humans alike. Where they cover a topic, they
take precedence over user-level or global agent instructions on that topic.
User-level rules about machine resources, file access and the location of
worktrees still apply.

## Project

rappel is a GPU-accelerated modern drop-down terminal written in Rust.
Read `docs/vision.md` before any change: it holds the vision, the
architecture and the roadmap.

| Path                            | What                                         |
| ------------------------------- | -------------------------------------------- |
| `docs/vision.md`                | vision, architecture, roadmap                |
| `docs/adr/`                     | architecture decision records                |
| `docs/plans/`                   | work plans                                   |
| `docs/img/`                     | the picture in the README                    |
| `docs/sequences.md`             | the escape sequences that rappel handles     |
| `docs/rendering.md`             | how rappel draws, for beginners              |
| `docs/keyboard.md`              | how rappel reads the keyboard, for beginners |
| `docs/claude.md`                | what rappel does with Claude Code            |
| `xtask/`                        | the check pipeline, run as `cargo xtask`     |
| `xtask/kubuntu/`                | the image and the setup of the Kubuntu VM    |
| `deny.toml`                     | dependency policy, checked by cargo-deny     |
| `.github/CODEOWNERS`            | the default owner of every file              |
| `.github/workflows/check.yml`   | the CI, which runs `cargo xtask check`       |
| `.github/workflows/harness.yml` | the harness, every week on `main`            |
| `.github/ISSUE_TEMPLATE/`       | the form of an issue about a problem         |
| `.github/ucs-detect.txt`        | the packages of ucs-detect with their hashes |
| `.github/workflows/release.yml` | the release, on a version tag                |
| `release/about.*`               | the licenses of the crates in a release      |
| `release/install.sh`            | the script that installs a release           |
| `site/`                         | the website, HTML without a build step       |
| `site/docs/`                    | the documentation for users                  |
| `.github/workflows/pages.yml`   | the deployment of the website                |
| `.github/dependabot.yml`        | weekly updates of the actions and the crates |
| `README.md`                     | what rappel is and where to read about it    |
| `CHANGELOG.md`                  | what each release changes, for users         |

The planned crates are listed in `docs/vision.md`, section 6. Each one lives
in `crates/<name>/`. A crate gets its own `AGENTS.md` with its invariants
when it is created.

From version 2.1.281 on, Claude Code reads these `AGENTS.md` files itself
([memory docs](https://code.claude.com/docs/en/memory#when-agents-md-support-is-unavailable)),
unless a `CLAUDE.md`, `.claude/CLAUDE.md` or `CLAUDE.local.md` is in the
working directory or above it
([memory docs](https://code.claude.com/docs/en/memory#when-claude-code-reads-agents-md)).
So add none of them, not even an untracked `CLAUDE.local.md`. Personal
instructions go to `~/.claude/CLAUDE.md`, which does not count.

## Commands

- `cargo xtask check` is the gate. The CI runs it on every pull request
  and on every push to `main`. Run it locally to reproduce a failure. It
  runs, in order:
  1. rustfmt check, of the fuzz crate too
  2. a check with nightly rustfmt that the imports from each crate are
     merged, of the fuzz crate too
  3. a check with taplo of the TOML files that git knows, outside the
     fixtures of tests
  4. a check with shellcheck of the `*.sh` files that git knows, outside
     the fixtures of tests
  5. ASCII scan
  6. lint inheritance check
  7. cargo-deny, on the fuzz crate too
  8. a check that the fuzz crate locks the dependencies of `rappel-vt` at
     the versions of `Cargo.lock`
  9. clippy, with warnings as errors, with the default features and with
     all of them, on the fuzz crate too, without libFuzzer
  10. tests, with the default features and with all of them

  Cargo runs with `--locked`, so a stale `Cargo.lock` fails the check rather
  than being rewritten.
- `cargo xtask harness [filter...]` runs the tests that start an isolated
  headless GNOME Shell, KWin or labwc through `rappel-harness`, in any
  crate, one test at a time. They are `#[ignore]`, so the check builds them
  but does not run them, and only they may be. Those of KWin and labwc skip
  where their compositor is not installed. Run it when a change touches what they test. It
  stops after the first test binary with a failure, unless
  `RAPPEL_HARNESS_NO_FAIL_FAST` is set, as the CI does to show every
  failure of a run.
- `cargo xtask install-dev` builds rappel in release and runs
  `rappel install --allow-downgrade` of the build, which replaces a
  newer release too. That checks that rappel supports the system and
  that it runs in a GNOME, KDE Plasma or Budgie session on Wayland, copies
  the build to `~/.local/bin`, and installs its desktop file, its D-Bus
  service file, its systemd user unit and its icons into the user's data
  directory, with the commands pointing at that copy, then creates the
  directory of `config.kdl`,
  reloads systemd, enables the unit and starts it when it is not active.
  In a session of Budgie it also writes an autostart entry that starts the
  unit there, and adds a shortcut on F12 (`docs/plans/budgie.md`).
  The portal Registry needs the desktop file for the hotkey (vision 8.5).
  It updates the modification time of the icon theme's directory, since
  GNOME Shell reads the files of a theme again only when that time changes
  ([st-icon-theme.c](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/src/st/st-icon-theme.c#L2107-L2136)).
  When the shell that runs it is bash or fish, it installs the completion
  script of that shell where the shell loads it on its own: for bash in
  `completions` of the first directory of `BASH_COMPLETION_USER_DIR`, or
  of `bash-completion` in the data directory, and for fish in
  `fish/vendor_completions.d` of the data directory. It rewrites the
  script of the other shell when an earlier install left it
  (`docs/plans/completions.md`, `docs/plans/install.md`).
- `cargo xtask uninstall-dev` builds rappel in release and runs
  `rappel uninstall` of the build. That disables the unit, removes the
  settings of Claude Code as `rappel claude uninstall` does, removes what
  `rappel install` installed, the scripts of both shells included, and
  reloads systemd. A failed removal of the settings only warns, since the
  hooks end in `|| true` and a missing rappel fails nothing. When it
  removes an icon, it updates the time of the icon theme's directory
  too. It leaves a running rappel and the directories alone.
- `cargo xtask fuzz [option...]` runs the fuzz target of `rappel-vt` with
  cargo-fuzz on the nightly toolchain, until it finds a crash or is
  stopped. The options go to libFuzzer, such as `-max_total_time=600`.
- `cargo xtask kubuntu <command>` runs Kubuntu 26.04 in a virtual machine
  (`CONTRIBUTING.md`, Kubuntu), for the checks on KDE Plasma that are done
  by hand (`docs/plans/kde.md`). It lives in `rappel-kubuntu` of the data
  directory, or where `RAPPEL_KUBUNTU_DIR` says.
  Its commands also take screenshots of its desktop and send keys and
  clicks to it. The maintainer may use the same desktop: when `clients`
  lists someone, ask before sending any.
- `cargo +nightly fmt -- --config imports_granularity=Crate` merges the
  imports from each crate. Run `cargo fmt` after it, because the check
  runs the pinned rustfmt.
- `taplo fmt` formats the TOML files with the settings in `.taplo.toml`.
- Run one build at a time. `.cargo/config.toml` caps builds at 8 jobs;
  `CARGO_BUILD_JOBS` overrides it.
- `.cargo/config.toml` aligns loops to 64 bytes in builds for x86_64
  (`docs/plans/parser.md`, decisions). A build with `RUSTFLAGS` or
  `CARGO_ENCODED_RUSTFLAGS` set does not, since either variable replaces
  the rustflags of the config. On x86_64 its flags in turn take the place
  of any `build.rustflags`, such as one in `~/.cargo/config.toml`, and of
  `CARGO_BUILD_RUSTFLAGS`
  ([config](https://doc.rust-lang.org/cargo/reference/config.html#buildrustflags)).
- The toolchain is pinned to an exact release in `rust-toolchain.toml`.
  Moving the pin is a commit of its own. Nightly is used only for fuzzing
  and for merging imports and checking that they are merged.

## Definition of done

- `cargo xtask check` passes in the CI.
- A behaviour change comes with tests.
- A change of direction or architecture updates `docs/vision.md` in the same
  pull request. A contested decision gets an ADR.
- A change to what a setting does or to the values it takes updates its
  comment in the printed defaults (`DEFAULTS` in
  `crates/rappel/src/settings.rs`) in the same pull request. The tests
  check that each comment is there and names the choices or the range of
  its setting, not what it says the setting does.
- The plan in `docs/plans/` matches what was done.

## Workflow

- Every change goes through a pull request. Nothing is pushed to `main`
  directly.
- Work on a branch named `<author>-<topic>`, for example `rbk-glyph-atlas`,
  in a worktree of its own. Leave the primary checkout alone.
- Open pull requests as drafts. One logical step per pull request, and every
  code change in a commit of its own.
- A step that needs an unmerged pull request is stacked on it with
  `gh stack`.
- Agents use `gh` for all work on GitHub, such as pull requests, the CI and
  releases, and no other GitHub integration, such as an MCP server.
- Review your own pull request when you open it, and fold the fixes into the
  commits before asking anyone else to review. An agent leaves the review to
  a sub-agent that gets only the pull request number or branch name and
  reviews the change against these rules.
- Only the maintainer decides when a pull request is merged. Agents never
  merge on their own.

## Linear history

- Pull requests land by rebase only: `gh pr merge -r`, or
  `gh stack merge --rebase` for a stack. Merge commits and squash merges are
  disabled.
- Before a merge, rebase the branch onto the current `main`, push, and
  wait for the CI to pass.
- A fix belongs in the commit that introduced the problem. Fold it in with
  `git commit --fixup=<commit>` and
  `GIT_SEQUENCE_EDITOR=: git rebase -i --autosquash <base>`, then bring that
  commit's message up to date. Never add a repair commit on top.

## Commit messages

### Title

The title is `topic: subject`.

- **topic** is the crate or area the commit is mainly about, lowercase:

  | Topic                                                                                                     | Covers                                                             |
  | --------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------ |
  | `vt`, `pty`, `text`, `unsafe`, `render`, `ui`, `sysmon`, `config`, `linux`, `store`, `textlab`, `harness` | the `rappel-<topic>` crate                                         |
  | `app`                                                                                                     | the `rappel` binary                                                |
  | `xtask`                                                                                                   | the check pipeline                                                 |
  | `cargo`                                                                                                   | workspace files: manifests, toolchain pin, editor and git settings |
  | `deps`                                                                                                    | dependency updates                                                 |
  | `docs`                                                                                                    | `docs/`, `AGENTS.md`, `CONTRIBUTING.md`                            |
  | `github`                                                                                                  | GitHub settings in `.github/`                                      |
  | `changelog`                                                                                               | `CHANGELOG.md`                                                     |
  | `install`                                                                                                 | `release/install.sh`, the script that installs a release           |
  | `site`                                                                                                    | `site/`, the website                                               |

- A commit that changes no behaviour adds `coding:` as a second topic:
  `render: coding: extract atlas allocator`. Use it for extracting functions,
  removing duplication, adding constants, reformatting, silencing a lint, and
  never for a commit that changes what the code does.
- A commit that only adds or changes tests starts its subject with `test`:
  `vt: test reflow of wide characters`. Never mark it `coding:`.
- The subject starts lowercase, is in the imperative mood, and is one plain
  phrase with no commas and no final period. A comma means a detail crept
  in; move it to the body.
- Say what the edit does, in plain concrete terms, with the ordinary verb
  for it: add, remove, rename, extract, replace, move, accept, reject. Avoid
  verbs that describe the code rather than the edit, such as improve,
  enhance, rework or refactor.
- A phrase that is already true says nothing about the edit. A commit that
  adds an enum for the hinting modes is `text: add an enum for hinting
  modes`, not `text: name the hinting modes`.
- Pick a verb a reader understands without the diff. `vt: accept OSC 52`
  leaves them asking what accepting means; `vt: support clipboard writes
  through OSC 52` tells them.
- The verb is the change's own, not that of whoever runs rappel later. Ask
  whether the change performs the action or only makes it possible:
  `cargo: cap builds at 8 jobs` performs it, because the repository holds
  that setting. In the crate that implements a setting, name what the change
  makes possible: accept, expose, offer, support.
- These verb rules apply to bodies, plans, PR titles and cover letters too.

### Body

- Keep the message minimal: write the shortest message that answers what
  the diff leaves unanswered. Minimal is not cryptic; never trade clarity
  for brevity.
- Explain why the change is made, in as few words as possible. One sentence
  usually does, and a one-sentence body is complete.
- Explain how only when a reader would question the chosen way, and name
  the constraint behind it, such as code that would be a commit of its own
  but cannot be split out. Usually there is nothing to say.
- Use the imperative mood for what the change does. A sentence that states a
  reason may be indicative.
- Do not repeat the title, and do not explain what the diff shows, such as
  the variants of a new enum.
- A comment left out of the code does not move into the message.
- Do not guess reasons. If unsure, ask the maintainer.
- Describe the earlier state in the past: "Until now the parser dropped
  ...", never in the present tense, which reads as the state after the
  commit.
- When a paragraph is about specific code, start it with the file and the
  function name.
- Justify every new dependency.
- Mention a commit hash only when it is on `main`. Branch hashes change on
  rebase.
- Put a command in backticks, as in `rappel config themes`, so that it reads
  as a command and not as a part of the sentence. This applies to cover
  letters, release tags, docs, comments and the text that rappel prints too.
- No volatile facts such as exact version floors.
- No trailers that credit tools or agents, such as Co-Authored-By.

### Checklist before every commit or amend

- [ ] imperative mood in the title and the body
- [ ] explains why, briefly
- [ ] explains how only when the title leaves it unclear
- [ ] minimal: no sentence the title or the diff already carries
- [ ] simple, unambiguous language
- [ ] subject is one phrase without commas or details
- [ ] tests-only commits start the subject with `test`
- [ ] ASCII only
- [ ] no volatile facts, no hashes of unmerged commits
- [ ] no attribution trailers
- [ ] commands in backticks

### Reverts

Create a revert with `git revert` and keep the lines it writes: they record
what was undone. Append the reason below a line holding `---` alone:

```text
Revert "vt: drop the C1 control fast path"

This reverts commit 0123456789abcdef0123456789abcdef01234567.

---

The fast path skipped C1 controls inside UTF-8 sequences.
```

### Release tags

The message of a release tag is the version alone, a blank line, and a
list that sums up the section of the version in `CHANGELOG.md`:

```text
0.8.0

- show the status of programs on their tabs
- mark the tabs that run Claude Code
```

- Give each main change that a user notices one bullet. Small changes that
  belong together share one.
- Keep it short, like an executive summary: a bullet names the change and
  leaves the details to `CHANGELOG.md`. It is one line of at most 72
  characters, never wrapped.
- Start a bullet with a lowercase verb in the imperative mood, and end it
  without a period.
- Markdown is allowed, such as backticks around a command.

### Dependabot

The pull requests of Dependabot keep the branch, the title, the
description and the commit message that Dependabot gives them, with the
`[dependabot]` prefix of `.github/dependabot.yml` and a `Signed-off-by`
trailer. Dependabot lets a repository set only the prefix of a title
([commit-message](https://docs.github.com/en/code-security/reference/supply-chain-security/dependabot-options-reference#commit-message--)),
and a rebase merge lands its commit as it is
([rebase and merge](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/about-merge-methods-on-github#rebasing-and-merging-your-commits)).
The rules above apply to every other commit.

A change that such a pull request needs goes in a commit of our own, by
the rules above, so that the commits of Dependabot stand out from ours.
A change that the commit of Dependabot needs to pass the check, such as
code for a breaking release, comes before it, so that every commit on
`main` passes. A change that describes the new version, such as a doc
that names it, comes after it. It is the one exception to fixing a
problem in the commit that introduced it (Linear history).

Dependabot rebases a pull request on its own only on its weekly run or
when the pull request conflicts with `main`
([rebase-strategy](https://docs.github.com/en/code-security/reference/supply-chain-security/dependabot-options-reference#rebase-strategy--)).
To bring one up to date before a merge, comment `@dependabot rebase` on
it
([commands](https://docs.github.com/en/code-security/reference/supply-chain-security/dependabot-pull-request-comment-commands)).
Once a commit of ours is on it, Dependabot no longer rebases it
([extra commits](https://docs.github.com/en/code-security/how-tos/secure-your-supply-chain/manage-your-dependency-security/manage-dependabot-prs#allowing-dependabot-to-rebase-and-force-push-over-extra-commits)),
so rebase it as any other branch, with the commit of Dependabot as it is.

## Pull requests

- A single-commit pull request takes its title and description from the
  commit: `gh pr create -f`.
- Any other pull request has a title like a commit subject, without a
  topic and starting with a capital letter, and a short cover letter: what
  the pull request does and why, in the voice of a commit message. Leave
  out how it was tested unless testing is its point.
- No generated-by footers.
- Reference a pull request in another repository as `owner/repo#N`.

## Code

- Rust edition 2024, the pinned toolchain, rustfmt defaults except for
  imports.
- Imports from the same crate are merged into one `use` item, as rustfmt
  merges them with `imports_granularity = "Crate"`
  ([option](https://github.com/rust-lang/rustfmt/blob/main/Configurations.md#imports_granularity)).
  The option is unstable, so only nightly rustfmt applies it.
- TOML files in taplo's layout, which wraps arrays at 80 columns
  ([options](https://taplo.tamasfe.dev/configuration/formatter-options.html)),
  with a 4-space indent.
- No comments and no doc comments, with three exceptions:
  - Tests: every test case says what it exercises and what it simulates,
    and the steps inside it say what each one does.
  - `// SAFETY:` on every unsafe block.
  - The release of an action after its pinned SHA in a workflow, such as
    `# v7.0.1`, which Dependabot updates together with the SHA.
- ASCII only, in code, docs and commit messages. Write non-ASCII test data
  as `\u{..}` escapes, or put it in files under a `fixtures/` directory.
  insta snapshots under `snapshots/` are exempt too, and so is
  `THIRD_PARTY_NOTICES.md`, which must quote copyright lines exactly.
- Unsafe code:
  - The workspace lints forbid it, and every crate inherits them with
    `[lints] workspace = true`. A crate with a workspace of its own, such as
    the fuzz crate of `rappel-vt`, forbids it under `[lints.rust]` instead.
    The check enforces that.
  - The only exception is `crates/rappel-unsafe`. It exports safe functions only,
    never a `pub unsafe fn`. Every item in it has a `// SAFETY:` comment and
    a test.
  - Before adding an item, look for a safe API in an existing crate, or
    upstream one. A new item needs the maintainer's approval.
- Errors: `tighterror`, in libraries and binaries alike. A crate lists its
  errors in `tighterror.kdl` and generates their code in its build script.
  Code imports the kinds with a glob, as in `use crate::errors::kind::*;`,
  and names them without a prefix, such as `NO_VALUE`. A kind that goes to
  `?`, such as the result of a closure given to `map_err`, stays bare, and
  `?` converts it. Elsewhere `NO_VALUE.into()` converts it, into an `Error`
  or straight into an `Err`, never `Error::from(NO_VALUE)` or
  `Err(NO_VALUE.into())`. A crate passes up the errors of another rappel
  crate by wrapping them in a category of its own, so that callers can
  still match their kinds. There are two exceptions. `xtask` keeps plain
  string errors, because their text is the report of the check.
  `rappel-ui` passes up the errors of `rappel-text` as they are, for the
  reason its `AGENTS.md` gives.
- Logs and spans: `tracing`. Per-byte, per-glyph and per-frame code logs at
  `trace` at most. Of the binary's commands only `rappel run` logs. The
  others print what fails to stderr, with its cause, through
  `CommandError`, and log nothing.
- A tighterror kind carries no data. Where code creates one, it logs the
  detail the kind drops, such as the inner error of another crate, a path
  or a size, at `info` or above, which release builds keep (vision 16.1).
  The cap on per-byte, per-glyph and per-frame code still applies.
- A category whose errors name, in the line that rappel prints, a value
  that the user gave, such as a path, or the error of another library,
  such as the D-Bus error of a refused command, gets a category type
  (`category-type`). Its variants carry the value as fields and show it
  in their text, so code that creates one, such as
  `<Category>Error::<Variant> { path }.into()`, logs nothing more. It is
  handled before `?` turns it into an `Error`, which drops the fields.
  Mistakes on the command line are clap's, and never reach an `Error`.
- An outcome that callers expect, such as no font covering a character, is
  a value, for example `None`, not an error. Errors then mean failures
  only, and their logs stay rare.
- Never log the text that passes through the terminal: what the user types
  or pastes, what programs print, and the clipboard.
- Async code only on the D-Bus threads in `rappel-linux`, and in the
  developer tool `rappel-harness`, which drives GNOME Shell over D-Bus. No
  tokio.
- Code that handles terminal input never panics, whatever bytes arrive.
- No GUI toolkit crates: no GTK, libadwaita, Qt, winit or tao. `deny.toml`
  bans them.

## Dependencies

- Licenses must be on the allowlist in `deny.toml`: permissive only, no GPL,
  LGPL, AGPL or MPL.
- Crates come from crates.io only.
- Prefer the standard library, then small and maintained crates.
- A crates.io dependency of more than one crate is declared once, under
  `[workspace.dependencies]` in the root `Cargo.toml`, with the features
  that every crate needs. A crate takes it with `workspace = true` and
  adds the features that only it needs. A dependency of one crate stays in
  that crate's manifest, and so does a path dependency on another rappel
  crate, which carries no version.

## Reading other code

- Specifications and documentation may always be read.
- The code of other terminal emulators may be read for reference only when
  it is MIT-licensed:
  - [WezTerm](https://github.com/wezterm/wezterm/blob/main/LICENSE.md),
    including termwiz
  - [Rio](https://github.com/raphamorim/rio/blob/main/LICENSE), including
    sugarloaf
  - [Ghostty](https://github.com/ghostty-org/ghostty/blob/main/LICENSE)
  - [foot](https://codeberg.org/dnkl/foot/src/branch/master/LICENSE)
  - Warp's `warpui` and `warpui_core` crates
    ([licensing](https://github.com/warpdotdev/warp#licensing))
  - [Windows Terminal](https://github.com/microsoft/terminal/blob/main/LICENSE)
- [Guake](https://github.com/Guake/guake/blob/master/COPYING), GPL-2.0,
  may be read only to find out how it behaves, because rappel's text is
  compared with Guake's. Never copy or adapt its code.
- Never read the code of
  [Ptyxis](https://gitlab.gnome.org/chergert/ptyxis/-/blob/main/COPYING),
  GPL-3.0, not even to find out how it behaves: run it, or read its
  documentation. Ask the maintainer before reading its other files, such as
  its GSettings schema.
- Never use the code of terminals under other licenses:
  - Alacritty and `alacritty_terminal`, Apache-2.0
    ([alacritty](https://github.com/alacritty/alacritty/blob/master/alacritty/Cargo.toml),
    [alacritty_terminal](https://github.com/alacritty/alacritty/blob/master/alacritty_terminal/Cargo.toml))
  - [Contour](https://github.com/contour-terminal/contour/blob/master/LICENSE.txt),
    Apache-2.0
  - Zed's [`gpui`](https://github.com/zed-industries/zed/blob/main/crates/gpui/Cargo.toml),
    Apache-2.0, and its
    [`terminal`](https://github.com/zed-industries/zed/blob/main/crates/terminal/Cargo.toml)
    crate, GPL-3.0
  - [COSMIC Term](https://github.com/pop-os/cosmic-term/blob/master/LICENSE),
    GPL-3.0
  - the rest of Warp, AGPL-3.0
    ([licensing](https://github.com/warpdotdev/warp#licensing))
  - [kitty](https://github.com/kovidgoyal/kitty/blob/master/LICENSE), GPL-3.0
  - [iTerm2](https://github.com/gnachman/iTerm2/blob/master/LICENSE), GPL-2.0
- The [`vte`](https://crates.io/crates/vte) crate is the exception on the
  Alacritty side: the project publishes it separately under MIT OR
  Apache-2.0, and rappel used it as its parser until ADR 0006. It may be
  used and read.
- Desktop components such as GTK, VTE, Mutter and GNOME Shell may be read to
  find out how they behave, never to copy or adapt their code.
- Code adapted from an MIT project is recorded in `THIRD_PARTY_NOTICES.md`:
  the project, the URL, the commit, the files, and the copyright and license
  text.

## Docs

- `docs/vision.md` is a living document.
- An ADR goes to `docs/adr/NNNN-short-title.md`, starting from
  `docs/adr/0000-template.md`. An accepted ADR is not edited, except for its
  status line when a new ADR supersedes it.
- A plan goes to `docs/plans/<topic>.md` and is committed with the work it
  plans. It says why and what, lists hidden behaviour changes, and is kept in
  sync with the work. A plan that an agent writes elsewhere is a draft of it.
- Docs follow the commit language rules: ASCII, simple words, and a link to
  the source of every external fact.
- Markdown tables are aligned in the source too: pad every cell so that the
  column separators line up, and fill the separator row with dashes to the
  column width.
- `docs/rendering.md` explains to beginners how rappel draws today. A change
  to what it describes, such as the passes, the atlas, the surfaces, the
  Wayland protocols or the threads, updates it in the same pull request.
- `docs/keyboard.md` explains to beginners how rappel reads the keyboard
  today. A change to what it describes, such as the keymap, compose, the
  repeats, the key events, their encoding or the hotkey, updates it in the
  same pull request.
- `site/docs/` explains to users how to use rappel. A change to what a page
  describes, such as a setting, a key, a command or the install, updates it
  in the same pull request. The tests check that the pages name every
  setting with its default, every shortcut and every theme, not what they
  say about them.
- `docs/claude.md` describes what rappel does with Claude Code: the
  settings and commands, the files of Claude Code that rappel reads and
  writes, and the database that `rappel claude report` keeps. A change to
  any of these updates it in the same pull request.

## Changelog

- `CHANGELOG.md` tells the users of rappel what each release changes, in
  the format of [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
- Write for whoever uses rappel, not for whoever builds it: name the
  setting they write and the behaviour they see, and leave out how the
  change is made. A new or changed setting comes with an example.
- An entry goes under `## [Unreleased]`, which the first entry after a
  release opens again. An entry never names a version.
- The commit that cuts a release seals its version: it renames
  `## [Unreleased]` to the version and the day the release lands, and sets
  the version in `Cargo.toml`. A sealed version is not changed afterwards.
- Recording entries and sealing a version are two commits, even when they
  land together: `changelog: record <what changed>` and
  `changelog: seal <version>`.
- A release is an annotated git tag named by its version, such as `0.1.0`,
  on the commit that seals it, with the message that the section Release
  tags describes. Pushing the tag runs `.github/workflows/release.yml`,
  which builds the archive that `install.sh` fetches and creates the
  GitHub release, with the section of the version as its notes.
