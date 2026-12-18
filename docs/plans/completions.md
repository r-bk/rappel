# Shell completions

Status: done.

## Why

No shell completes the commands and options of rappel. The maintainer
asked for a command that prints the completion scripts, and for
`cargo xtask install-dev` to install them for the shells it finds.

## What

1. **`rappel completions <shell>`** prints the completion script of bash,
   zsh, fish, elvish or PowerShell, which clap_complete builds from the
   command line that clap parses.
2. **`cargo xtask install-dev`** installs the script of the shell that
   runs it, when that is bash or fish, and `cargo xtask uninstall-dev`
   removes both.

Both steps are one pull request, a commit each.

## Decisions and their reasons

| Decision                                                     | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| ------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Build the scripts with clap_complete                         | It comes from the clap project, under MIT or Apache-2.0 ([docs](https://docs.rs/clap_complete/4.6.12/clap_complete/)), and builds the scripts from `Cli`, so they cannot drift from what rappel parses                                                                                                                                                                                                                                                                                                                                                         |
| Print static scripts rather than dynamic completions         | The dynamic ones need the `unstable-dynamic` feature, whose interface the docs call unstable ([env](https://docs.rs/clap_complete/4.6.12/clap_complete/env/index.html)). rappel has no value that a static script cannot complete                                                                                                                                                                                                                                                                                                                              |
| Name the command `completions`                               | Chosen by the maintainer, as rustup names it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Offer every shell of clap_complete                           | They cost nothing more                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Install the scripts of bash and fish alone                   | Only they load the scripts of one user from a directory of their own, with no edit of the user's files: bash through the bash-completion package ([README](https://github.com/scop/bash-completion/blob/main/README.md), Q2), fish from `$fish_complete_path` ([docs](https://fishshell.com/docs/current/completions.html#where-to-put-completions)). The maintainer left zsh, elvish and PowerShell to `rappel completions`                                                                                                                                   |
| Install for the shell that runs install-dev alone            | Chosen by the maintainer. `$SHELL` names the login shell, which need not be the one that runs install-dev, so install-dev takes the first process above xtask that is neither `cargo` nor `rustup`, by the name in `/proc/<pid>/comm`, and its parent from `/proc/<pid>/stat` ([proc(5)](https://man7.org/linux/man-pages/man5/proc.5.html)). Since M14 `rappel install` does it, skips `xtask`, `sh` and `dash` too, takes `$SHELL` when the first process is no shell, and rewrites the script of the other shell when it is there (`docs/plans/install.md`) |
| Put the bash script in `<dir>/completions/rappel.bash`       | `<dir>` is the first directory of `BASH_COMPLETION_USER_DIR`, or `bash-completion` in the data directory, as the README gives them (Q2). Version 2.18 deprecates the name without `.bash` (Q4)                                                                                                                                                                                                                                                                                                                                                                 |
| Put the fish script in `fish/vendor_completions.d` of data   | The fish docs name it for the completions that software installs for one user, and `~/.config/fish/completions` for the user's own, which fish searches first, so that a script of the user's still wins                                                                                                                                                                                                                                                                                                                                                       |
| Take the scripts from the build that install-dev copies      | They match the copy, and xtask needs no clap_complete. Since M14 the binary writes its own                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Remove both scripts in uninstall-dev, whatever shell runs it | An install from the other shell would leave its script behind                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |

## Hidden behaviour changes

- Step 2: install-dev writes outside the directories it wrote until now:
  in the directory of bash-completion, which `BASH_COMPLETION_USER_DIR`
  can move, and in the data directory of fish.
- Step 2: install-dev runs the new build once when bash or fish runs
  it, and fails when that run fails.
- Step 2: uninstall-dev looks for the bash script where
  `BASH_COMPLETION_USER_DIR` points when it runs, so a script installed
  under another value stays.

## Limits

- A bash without the bash-completion package does not read the script.
- A shell that runs keeps a script that it loaded until it starts again.
- install-dev run by something other than a shell, such as `make` or an
  editor, installed no script until M14, whose `rappel install` takes
  the shell of `$SHELL` then (`docs/plans/install.md`).

## To verify by hand

- After `cargo xtask install-dev` from bash, Tab completes the commands
  and options of rappel in a new bash, and from fish in a new fish. fish
  is left to its first use, since the maintainer does not use it.

## Progress

- [x] Plan
- [x] The completions command
- [x] Install and uninstall in xtask
- [x] Checked by hand in bash, by the maintainer
