# The TERM of ssh

Status: done.

## Why

With rappel's terminfo entry installed, shells get `TERM=xterm-rappel`,
and ssh passes that on. Most hosts lack the entry, so programs there fail
with errors such as `unknown terminal "xterm-rappel"`. Until now the user
had to copy the entry to each host or to edit `~/.ssh/config`.

## What

1. **app: add an ssh function to the shell integration scripts.** The
   scripts that `rappel shell-integration` prints for bash and zsh define
   a function `ssh`, which runs ssh with `TERM=xterm-256color` while TERM
   is `xterm-rappel`. Vision 11 and 12 follow.

## Decisions and their reasons

| Decision                                                    | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ----------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Keep the name `xterm-rappel`                                | Chosen by the maintainer. Programs look for `xterm` in TERM, and Ghostty went back to `xterm-ghostty` because too many broke with `ghostty` ([terminfo](https://ghostty.org/docs/help/terminfo))                                                                                                                                                                                                                                                                       |
| Do not send the entry to ncurses                            | ncurses names the entries of other terminals without the prefix, as in `ghostty` and `kitty` ([terminfo.src](https://github.com/ThomasDickey/ncurses-snapshots/blob/v6_6_20260608/misc/terminfo.src)), so its entry would not be found under `xterm-rappel`                                                                                                                                                                                                            |
| Change TERM rather than install the entry on the host       | It works on every host, asks for no second login, and writes nothing there. Ghostty offers both, and its install had to learn about ports ([#14472](https://github.com/ghostty-org/ghostty/pull/14472)), IPv6 addresses ([#9251](https://github.com/ghostty-org/ghostty/issues/9251)), stale copies ([#13844](https://github.com/ghostty-org/ghostty/pull/13844)) and hidden login prompts ([#14916](https://github.com/ghostty-org/ghostty/pull/14916))               |
| `xterm-256color`                                            | The TERM that rappel gives where its entry is not installed, and Debian's default `~/.bashrc` colors the prompt for it (vision 11)                                                                                                                                                                                                                                                                                                                                     |
| Set it in the environment of ssh, not with `-o SetEnv`      | ssh takes only the first `SetEnv` that it reads ([readconf.c](https://github.com/openssh/openssh-portable/blob/fd66e88554168bc97b99762cce2ab0eaf2392cc2/readconf.c#L2014-L2041)), so one on the command line would drop those of `~/.ssh/config`. One there that names TERM wins over the environment ([ssh.c](https://github.com/openssh/openssh-portable/blob/fd66e88554168bc97b99762cce2ab0eaf2392cc2/ssh.c#L2235-L2237)), which lets the user choose for each host |
| Change it only while TERM is `xterm-rappel`                 | Any other TERM is the user's choice, or that of a program such as tmux                                                                                                                                                                                                                                                                                                                                                                                                 |
| Leave a function named `ssh` alone, and work under an alias | The user wrote them. `function ssh` rather than `ssh()` keeps the shell from expanding the alias in the definition                                                                                                                                                                                                                                                                                                                                                     |
| Do not send `COLORTERM`                                     | sshd takes only the variables that its `AcceptEnv` names ([sshd_config(5)](https://man.openbsd.org/sshd_config#AcceptEnv)), so on most hosts it would change nothing                                                                                                                                                                                                                                                                                                   |
| Nothing for fish and Nushell                                | rappel has no script for them, since they mark their commands on their own. The `Match` of vision 11 works there too. It runs its test in `sh`, since ssh passes the test to `$SHELL` ([readconf.c](https://github.com/openssh/openssh-portable/blob/fd66e88554168bc97b99762cce2ab0eaf2392cc2/readconf.c#L569-L599)), and Nushell expands no `$TERM` in quotes ([strings](https://www.nushell.sh/book/working_with_strings.html))                                      |

## Hidden behaviour changes

- A user who sources the script and has copied the entry to a host now
  gets `xterm-256color` there, until `~/.ssh/config` names the entry for
  that host as in vision 11. Until then programs on that host, such as
  tmux, no longer read `Tc` and the other extensions of the entry.
- In the shells that source the script, `ssh` is a function. `command ssh`
  runs ssh with the TERM of the shell. `jobs` lists a stopped ssh as the
  line of the function that runs it, so `%ssh` names no job.
- After `ssh host &` in zsh, and in bash before 5.3, `$!` is the shell
  that runs the function rather than ssh, so `kill $!` leaves ssh running.
  `kill %1` ends both.
- Programs that run ssh themselves, such as scripts, do not go through
  the function.

## Progress

- Step 1: #393.
