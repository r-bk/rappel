# GitHub CI

Status: done. Dependabot for the crates follows in a pull request of its
own (`docs/plans/dependabot.md`).

## Why

`cargo xtask check` ran only in a pre-push hook. Every push waited for a
full build and test run on the machine of whoever pushed, and the check
saw only what that machine had installed. The maintainer asked for a CI
on GitHub in its place, and for the hook to go so that a push returns at
once.

## What

1. **`app: test the zsh script without the compinit of Ubuntu`.** The test
   of the zsh script first ran in the CI, and stopped at the question
   about insecure directories that compinit asks there. Ubuntu's global
   zshrc runs compinit unless `skip_global_compinit` is set in
   `.zshenv`, as its comment says
   ([zshrc](https://sources.debian.org/src/zsh/5.9-8/debian/zshrc/#L106)).
2. **`pty: test the kill after a hangup once the sleep runs`.** The test of
   a shell that ignores the hangup hung it up once the shell had printed
   the line before its `exec sleep`. On the CI runner the hangup came
   before the exec, and a shell hung up there ends by itself with the
   status 2.
3. **`ui: test the monitor column in Ubuntu Sans`.** The test of the
   column of the system monitor laid its text out in the default sans of
   fontconfig, and the column fits its text with little room to spare.
   On the CI runner, a stock Ubuntu 26.04, the default sans is wider than
   on the maintainer's machine, and the column shortened a line. Ubuntu
   Sans, the font of Ubuntu's desktop, fits there too.
4. **`github: run the check in a workflow`.** `.github/workflows/check.yml`
   runs `cargo xtask check` on Ubuntu 26.04 for every pull request and
   every push to `main`.
5. **`xtask: remove the pre-push hook`.** `.githooks/pre-push`,
   `cargo xtask hooks` and the step of the check that compared the
   installed hook with the tracked one go.
6. **`linux: coding: merge the std::path imports of the opener`.**
   `opener.rs` imported `std::path::Path` and `std::path::PathBuf` apart
   inside one `use` item, which nightly rustfmt merges, so the check of
   step 7 would fail on it.
7. **`xtask: check that imports are merged by crate`.** `AGENTS.md` asks
   for the imports from each crate merged into one `use` item, and nothing
   checked it. The check runs nightly rustfmt with
   `imports_granularity=Crate` in check mode, on the workspace and on the
   fuzz crate, and the CI installs nightly rustfmt.
8. **`xtask: check the format of the TOML files`.** `AGENTS.md` asks for
   the TOML files in taplo's layout, and nothing checked it. The check runs
   `taplo fmt --check` on the TOML files that git knows, outside the
   fixtures of tests, and the CI installs taplo 0.10.0.
9. **`github: configure Dependabot for the pinned actions`.**
   `.github/dependabot.yml` has Dependabot open a weekly pull request that
   moves the pinned actions to their newest releases, all in one group.
   `check.yml` names the release of each pinned action in a comment, and
   `AGENTS.md` allows that comment.

The steps are one pull request, a commit each, after this plan.

## Decisions and their reasons

| Decision                                                               | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ---------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Run `cargo xtask check` as it is                                       | One gate for the CI and for a developer, so that a failure in the CI is reproduced by the same command                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Run on `ubuntu-26.04`                                                  | rappel targets Ubuntu 26.04 (vision 4), and GitHub hosts runners of it ([runner images](https://github.com/actions/runner-images#available-images))                                                                                                                                                                                                                                                                                                                                                                                    |
| Install the packages of `CONTRIBUTING.md`, setup step 6                | The build links PipeWire and xkbcommon, the `freetype` feature needs FreeType, the PipeWire bindings need libclang, and the GPU tests run on Mesa's software Vulkan driver                                                                                                                                                                                                                                                                                                                                                             |
| Install zsh, fontconfig and the fonts that tests look for              | The tests that need Ubuntu Mono, Ubuntu Sans, a font of CJK characters or the Powerline symbols skip without them, and so does the test of the zsh script. fontconfig is opened at run time as `libfontconfig.so.1`                                                                                                                                                                                                                                                                                                                    |
| Keep the disk of the runner as it is                                   | Chosen by the maintainer, until a run shows that the check needs the room. Removing the Android SDK, .NET and GHC first took 98 s of a check of 4.5 minutes. The one run that filled the disk built with full debug info, before line tables                                                                                                                                                                                                                                                                                           |
| Print the free disk before and after the check                         | Chosen by the maintainer, so that a run shows the size of the disk and how much of it the check takes                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Build with line tables alone as debug info                             | Panics still name their file and line ([profiles](https://doc.rust-lang.org/cargo/reference/profiles.html#debug)), while the build and its cache shrink                                                                                                                                                                                                                                                                                                                                                                                |
| Run on every pull request, drafts included, and on `main`              | A draft gets its result before review. The runs on `main` save the caches that pull requests restore                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Let every run of the check finish                                      | A push of a stack can start two runs on one commit, and a run that the other cancels blocks the merge until it is run again. In return the run of a tip that a later push replaced takes a runner for some minutes more, which costs nothing in a public repository ([billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions))                                                                                                                                                                            |
| Save caches from `main` alone                                          | A cache saved by a pull request is restored only by re-runs of that pull request, and every cache counts against the 10 GB of the repository ([caching](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching#restrictions-for-accessing-a-cache))                                                                                                                                                                                                                                                     |
| Cache with Swatinem/rust-cache                                         | It caches the registry and the built dependencies, keyed by the toolchain and the lockfiles, and drops the workspace's own crates ([cache details](https://github.com/Swatinem/rust-cache#cache-details))                                                                                                                                                                                                                                                                                                                              |
| Install the pinned toolchain before the cache step                     | The cache is keyed by the version of rustc, so the toolchain must be in place first ([example](https://github.com/Swatinem/rust-cache#example-usage)). `rustup toolchain install` with no arguments installs the one of `rust-toolchain.toml` ([changelog](https://github.com/rust-lang/rustup/blob/main/CHANGELOG.md#1280---2025-03-04))                                                                                                                                                                                              |
| Install cargo-deny 0.20.2 and taplo 0.10.0 with taiki-e/install-action | It downloads the release binaries and checks their SHA256 sums ([README](https://github.com/taiki-e/install-action#security)), where `cargo install` builds them for minutes on every cold cache. cargo-deny 0.20.2 is the version the maintainer runs, taplo 0.10.0 the latest release, and `CONTRIBUTING.md` names both, so that the CI and a developer agree; moving either is a commit of its own                                                                                                                                  |
| Check the merged imports with the latest nightly                       | Only nightly rustfmt applies `imports_granularity` (`AGENTS.md`, Code). With the default options rustfmt changes its formatting only in a new major version ([RFC 2437](https://rust-lang.github.io/rfcs/2437-rustfmt-stability.html#guide-level-explanation)), so the rest of what a newer nightly checks matches the pinned rustfmt                                                                                                                                                                                                  |
| Pass taplo the TOML files that git knows                               | `.taplo.toml` excludes only the `target` directory at the root, and the fuzz crate builds into a `target` directory of its own                                                                                                                                                                                                                                                                                                                                                                                                         |
| Pin every action to a full commit SHA                                  | A tag can be moved to other code; a commit cannot ([secure use](https://docs.github.com/en/actions/reference/security/secure-use#using-third-party-actions))                                                                                                                                                                                                                                                                                                                                                                           |
| Name the release of each pinned action in a comment                    | Chosen by the maintainer, since a SHA does not show which release it is. Dependabot rewrites a comment on the same line that ends with the release of the old SHA, so the comment does not go stale ([GitHub Actions](https://docs.github.com/en/code-security/reference/supply-chain-security/supported-ecosystems-and-repositories#github-actions), [version_commenter.rb](https://github.com/dependabot/dependabot-core/blob/main/github_actions/lib/dependabot/github_actions/file_updater/workflow_updater/version_commenter.rb)) |
| Let Dependabot move the pinned SHAs                                    | It replaces a SHA that a release tag points at with the SHA of the newest release tag ([GitHub Actions](https://docs.github.com/en/code-security/reference/supply-chain-security/supported-ecosystems-and-repositories#github-actions), `latest_commit_sha` in [update_checker.rb](https://github.com/dependabot/dependabot-core/blob/main/github_actions/lib/dependabot/github_actions/update_checker.rb)), and every pin of `check.yml` is the commit of a release tag                                                               |
| Check weekly and group all actions                                     | taiki-e/install-action published 18 releases in the 30 days before this plan, and one pull request a week is enough for three actions                                                                                                                                                                                                                                                                                                                                                                                                  |
| Prefix the commits and pull requests of Dependabot with `[dependabot]` | Chosen by the maintainer. The prefix starts the titles of the pull requests too, and Dependabot adds a colon after a prefix that ends with a bracket ([commit-message](https://docs.github.com/en/code-security/reference/supply-chain-security/dependabot-options-reference#commit-message--))                                                                                                                                                                                                                                        |
| Give the job only `contents: read`                                     | It reads the code and writes nothing to the repository. A pull request from a fork gets a read-only token and no secrets anyway ([pull_request](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#pull_request))                                                                                                                                                                                                                                                                        |
| Remove the hook rather than keep it optional                           | Chosen by the maintainer: the CI is the gate, and a push should not wait                                                                                                                                                                                                                                                                                                                                                                                                                                                               |

## Hidden behaviour changes

- Step 5: a push no longer runs the check, and no longer refuses a dirty
  tree or a branch that is not `HEAD` or below it.
- Step 5: a clone that ran `cargo xtask hooks` keeps its copy of the hook
  in `.git/hooks/pre-push`, which still runs the check on every push,
  until it is deleted by hand.
- Step 5: `cargo xtask check` no longer fails when the hook is missing or
  out of date.
- Step 7: `cargo xtask check` needs nightly rustfmt, and fails when the
  imports from one crate are not merged.
- Step 8: `cargo xtask check` needs taplo, and fails when `taplo fmt` would
  change a TOML file.
- After the steps: the runs on `main` no longer wait for each other. Until
  then a push replaced the run that waited, so a commit on `main` could go
  without a check.

## Limits

- A branch that fails the check can be pushed. Its pull request shows the
  failure minutes later.
- The tests of the harness and ucs-detect do not run in the CI, and
  neither does fuzzing.
- The CI builds for x86_64 alone.
- GitHub promises a runner 14 GB of disk
  ([runners](https://docs.github.com/en/actions/reference/runners/github-hosted-runners#standard-github-hosted-runners-for-public-repositories)).
  Of the runs that logged it, all but one had a disk of 145 GB with
  108 GB free after the cleanup, and one had 72 GB with 36 GB free. A
  runner with too little fails the check with `No space left on device`,
  and then the cleanup comes back.
- Dependabot moves the actions alone. cargo-deny and taplo, which
  `check.yml` names in an input of an action, move by hand, and so do the
  crates.
- The check of merged imports follows the latest nightly. RFC 2437 does
  not cover options other than the defaults, so a nightly that merges
  imports in a new way fails the check until they are merged again.

## Settings

A ruleset of `main` requires a pull request and a passing `check` job on
a branch that is up to date with `main`, and allows rebase merges alone.

## For later

- The harness and ucs-detect in the CI (vision 21). They need GNOME
  Shell, PipeWire, the desktop portals and python-dbusmock on the runner.

## Progress

| Step                                                        | State   |
| ----------------------------------------------------------- | ------- |
| 1. app: test the zsh script without the compinit of Ubuntu  | done    |
| 2. pty: test the kill after a hangup once the sleep runs    | done    |
| 3. ui: test the monitor column in Ubuntu Sans               | done    |
| 4. github: run the check in a workflow                      | done    |
| 5. xtask: remove the pre-push hook                          | done    |
| 6. linux: coding: merge the std::path imports of the opener | done    |
| 7. xtask: check that imports are merged by crate            | done    |
| 8. xtask: check the format of the TOML files                | done    |
| 9. github: configure Dependabot for the pinned actions      | done    |
