# Shell integration without a line in the startup files

Status: done.

## Why

The marks of commands, the notification at the end of a long command and
the TERM of ssh need a script in bash and zsh, which each user had to
load from `~/.bashrc` or `~/.zshrc`. Whoever does not know of the line
misses all of them, without a hint. The maintainer asked that rappel load
the script itself.

## What

1. **pty: accept arguments for the shell.**
2. **app: load the integration script only once.** Startup files that are
   read again, or that hold the line too, add no second hook.
3. **app: support set -u in the integration script of bash.** Until now
   bash printed an error at each prompt and sent neither the directory nor
   the start of a command.
4. **app: load the shell integration into bash and zsh.** rappel starts
   bash with `--rcfile` and zsh with `ZDOTDIR`, both of which lead to a
   file of rappel's that reads the user's own startup files and then the
   script. `shell-integration #false` turns it off. Vision 11 and 12
   follow.

## Decisions and their reasons

| Decision                                                                     | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| ---------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Load it when the shell starts, not from a line that `rappel install` writes  | Chosen by the maintainer. Startup files are the user's, often kept in a repository of their own, and a line there has to be found again to remove it. A script that rappel loads is always that of the running version. kitty ([shell integration](https://sw.kovidgoyal.net/kitty/shell-integration/#how-it-works)) and Ghostty ([README](https://github.com/ghostty-org/ghostty/blob/main/src/shell-integration/README.md)) load theirs so too |
| On by default, with `shell-integration #false` to turn it off                | Chosen by the maintainer                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `--rcfile` for bash                                                          | rappel starts no login shell, and only a login shell ignores the option ([startup files](https://www.gnu.org/software/bash/manual/html_node/Bash-Startup-Files.html)). The file reads `~/.bashrc` first, and bash reads the system's `bash.bashrc` on its own, where it was built to                                                                                                                                                             |
| `ZDOTDIR` for zsh, given back in `.zshenv`                                   | zsh has no option for another startup file. `.zshenv` is the first file that zsh reads there ([files](https://zsh.sourceforge.io/Doc/Release/Files.html)), so every later one, the system's included, sees the `ZDOTDIR` of the user                                                                                                                                                                                                             |
| Leave zsh as it is when `/etc/zshenv` or `/etc/zsh/zshenv` names `ZDOTDIR`   | zsh reads that file before any other ([files](https://zsh.sourceforge.io/Doc/Release/Files.html)). One that sets `ZDOTDIR` only when it is unset would keep that of rappel, and the startup files of the user would not be read. A `ZDOTDIR` that is in the environment of rappel already is given back, so the file does not matter then                                                                                                        |
| Load the script of zsh at the first prompt                                   | It then finds the prompt, the hooks and the functions that `~/.zshrc` set                                                                                                                                                                                                                                                                                                                                                                        |
| Nothing for fish                                                             | fish marks its commands and tells its directory on its own, so only the TERM of ssh is missing (`docs/plans/ssh-term.md`). fish runs a function in the foreground even after `ssh host &`, so a function named `ssh` would hold the prompt until ssh ends                                                                                                                                                                                        |
| Write the files to `$XDG_RUNTIME_DIR/rappel/shell`, at each start of a shell | Both shells take the path of a file. The directory is the user's alone and goes with the login ([basedir](https://specifications.freedesktop.org/basedir-spec/latest/)), and rappel keeps the commands of resumed programs beside it. An update needs no install step, and a file that is there already with the same text stays                                                                                                                 |
| Start the shell without the script when the files cannot be written          | A shell without marks is better than none                                                                                                                                                                                                                                                                                                                                                                                                        |

## Hidden behaviour changes

- Every bash and zsh in a new tab or pane now has the marks, and `ssh` as
  a function, with what follows from them: the bar at a failed command,
  the output of the last command to copy, `notify-on-command-done`, and
  the working directory as `$PWD` shows it.
- `ps` shows bash with `--rcfile` and a path.
- A bash or zsh that the user starts in the shell of a tab, such as with
  `exec bash`, does not load the script. The line in `~/.bashrc` or
  `~/.zshrc` still loads it there.
- zsh does not load it when the `zshenv` of the system names `ZDOTDIR`
  and the environment does not set it, or when a startup file assigns
  `precmd_functions` anew, without the hooks that are in it.
- In zsh the first prompt lacks its marks when a hook writes `PS1`, as
  some themes do, since the script loads among the hooks of that prompt.
  Every prompt lacks the marks of its start and end when the theme keeps
  its hook the last one, as powerlevel10k does
  ([p10k.zsh](https://github.com/romkatv/powerlevel10k/blob/master/internal/p10k.zsh)).
  The line in `~/.zshrc` does not change that.
- zsh no longer offers its setup to a user without startup files, since it
  finds a `.zshenv` in the directory of rappel
  ([newuser.c](https://github.com/zsh-users/zsh/blob/master/Src/Modules/newuser.c)).
- After `exec` of a shell that does not send its directory, such as
  `exec zsh` in bash, new tabs and panes open in the last directory that
  the first shell sent.

## Progress

- Steps 1 to 4: #394.
