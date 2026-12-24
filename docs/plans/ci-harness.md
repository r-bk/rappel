# The harness in the GitHub CI

Status: done.

## Why

The tests that start GNOME Shell and the run of ucs-detect ran only when a
developer started them, on the GNOME Shell of that developer. rappel
targets Ubuntu 26.04 (vision 4), which has GNOME Shell 50, and the
maintainer develops on GNOME Shell 51, so no test ran on the version that
users have. ucs-detect is skipped where it is not installed, and its
recorded failures went out of date without anyone seeing it.

## What

1. **`harness: accept a frame rate limit in screen casts`.** Mutter 50
   refuses a screen cast without a limit
   ([meta-screen-cast-stream-src.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/50.1/src/backends/meta-screen-cast-stream-src.c#L1481-L1496)),
   so no frame reached the harness. It asks for no limit first and takes a
   limit where it must.
2. **`harness: keep the animations on without a GPU`.** GNOME Shell turns
   animations off where it renders in software, as on a runner, whatever
   the setting says
   ([main.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/50.1/js/ui/main.js#L1027-L1043)).
3. **`harness: skip the tests that need a newer GNOME Shell`.** GNOME Shell
   50 cannot blur what shows through a window, and its recordings leave
   frames out.
4. **`app: test the widths of the clusters of Unicode 18`.** Record the
   failures of ucs-detect again.
5. **`xtask: support running every harness test after a failure`.**
   `RAPPEL_HARNESS_NO_FAIL_FAST` makes a run go on after a test binary
   with a failure.
6. **`linux: take back the fullscreen request on a named monitor`.** The
   first runs in the CI showed that GNOME Shell 50 kept the band
   fullscreen when `placement` named a monitor (vision 8.4). A commit of
   its own records the fix in the changelog.
7. **`github: run the harness every week`.** `.github/workflows/harness.yml`
   runs `cargo xtask harness` on `main` every week and when someone starts
   it by hand, and keeps the logs of the sessions whose tests failed.

## Decisions and their reasons

| Decision                                                  | Reason                                                                                                                                                                                                                                                                                     |
| --------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Run every week on `main`, not on pull requests            | Chosen by the maintainer, who wants no run of more than 10 minutes on a pull request. Four runs took from 9 min 43 s to 10 min 14 s. A developer still runs the harness when a change touches what it tests (`AGENTS.md`)                                                                  |
| Offer a run by hand                                       | A weekly run comes too late for a release or for a fix of the harness itself. `gh workflow run harness.yml --ref <branch>` runs it on any branch ([workflow_dispatch](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#workflow_dispatch)) |
| Start on Sunday at 03:17 UTC                              | The result is there when the week starts, and GitHub delays runs at busy times, such as the start of an hour ([schedule](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#schedule))                                                       |
| Stop at the first failure by default, and go on in the CI | Chosen by the maintainer. A developer wants the first failure soon, while a run of the CI has to show them all                                                                                                                                                                             |
| Skip on GNOME Shell 50 what it cannot do                  | The tests stay strict on GNOME Shell 51, and a failure in the CI then always means something                                                                                                                                                                                               |
| Install ucs-detect from a list of hashes                  | It comes from PyPI only (`CONTRIBUTING.md`), and pip then refuses a file that is not the one recorded ([hash-checking mode](https://pip.pypa.io/en/stable/topics/secure-installs/#hash-checking-mode))                                                                                     |
| Build without a cache                                     | GitHub drops a cache that nobody read for 7 days ([caching](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching#usage-limits-and-eviction-policy)), and the build takes under two minutes                                                                |

## Hidden behaviour changes

- Step 1: on GNOME Shell 50 a recording holds at most the frames that the
  limit lets through, so a measurement of frame pacing there says nothing
  about rappel, and a test that no frame shows something, such as
  `shows_no_text_of_the_hide_on_the_next_show`, can miss the frame that
  does.
- Step 2: `enable-animations` now has an effect in a session on a machine
  without a GPU. A session still starts with it off.
- Step 6: on GNOME Shell 50, a band on a named monitor is no longer
  fullscreen: the desktop shows around it instead of black, and takes the
  clicks there.
