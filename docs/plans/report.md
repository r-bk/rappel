# Problem reports

Status: done.

## Why

rappel runs on more and more systems, and its developers see none of them.
To find why rappel was slow on one laptop took several rounds of commands
that its user ran by hand. The maintainer asked for one command that
collects what helps into a file, which the user gives to the developers.

## What

1. **linux: list the protocols and the monitors of the compositor.**
2. **render: list the GPU adapters.**
3. **app: add a command that writes a problem report.**
4. **app: add a short problem report for issues.**
5. **site: add a page about problems.**
6. **github: add an issue form for problems.**

`rappel report` works from any terminal, also while rappel hangs or does
not start, since it asks the running rappel nothing:

1. It checks that the place for the file is free and can be written.
2. It collects the parts at the same time, each with 20 s at most, and
   names the problems that it knows an answer to.
3. It asks three questions, or takes the description from `-m`.
4. It lists the files, shows each one that the user picks, and leaves out
   the ones that the user does not want to give.
5. It writes the file and says where it is.

Without a terminal it asks nothing and writes every part.

`rappel report --short` prints text to paste into an issue. It asks
nothing and writes no file. It holds only what anyone may read:

- the distribution, the version of rappel, the state of its unit and the
  problems found
- the desktop of the session, the kernel, the desktops and the packages that
  are installed, and SELinux on Fedora
- the GPUs, and the monitors without the protocols
- when rappel crashed last, and by which signal

An issue starts with it, and the developers ask for the file when they need
more.

## The parts

| File              | What it holds                                                                                                                                                                                                                    |
| ----------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `description.txt` | what the user wrote                                                                                                                                                                                                              |
| `rappel.txt`      | the id and the time of the report, the distribution, what `rappel info` prints, the state of the unit and the problems found                                                                                                     |
| `config.kdl`      | the settings                                                                                                                                                                                                                     |
| `system.txt`      | os-release, the kernel, the desktops, the packages that rappel works with, the portals, the fonts and a few variables of the environment                                                                                         |
| `screen.txt`      | the monitors and the Wayland protocols of the compositor                                                                                                                                                                         |
| `gpu.txt`         | the adapters, with the one that a rappel started in this terminal picks                                                                                                                                                          |
| `process.txt`     | of each running rappel its memory, the GPUs that it holds open, and its threads with what they wait for and the CPU time that they take in a second, then the load and the pressure of the computer, read before the other parts |
| `log.txt`         | the journal of the unit, of 7 days at most                                                                                                                                                                                       |
| `crashes.txt`     | the crashes of the user's rappel that the system recorded, never a core dump, which holds the memory of the process                                                                                                              |
| `kernel.txt`      | the lines of the kernel since the boot about the GPU, memory and rappel                                                                                                                                                          |

A part keeps its last 1 MiB. One that fails says why in its file.

A text that another program printed has the command above it, behind a `$`,
so that anyone can run it again. rappel hides names in the text, sorts the
packages and leaves out the lines that do not help.

## The systems

The commands follow the system, not the desktop alone:

| What             | Ubuntu, Kubuntu, Ubuntu Budgie                          | Fedora              |
| ---------------- | ------------------------------------------------------- | ------------------- |
| packages         | `dpkg-query`                                            | `rpm`               |
| a missing driver | names `apt install`                                     | names `dnf install` |
| SELinux          | left out                                                | `getenforce`        |
| crashes          | `apport` on Ubuntu and Budgie, `coredumpctl` on Kubuntu | `coredumpctl`       |

- `ID` and `ID_LIKE` of
  [os-release](https://www.freedesktop.org/software/systemd/man/latest/os-release.html)
  tell the family, so a distribution made from one of these works too. On
  any other the report says that it cannot list the packages.
- `/proc/sys/kernel/core_pattern` names the program that gets the crashes
  ([core(5)](https://man7.org/linux/man-pages/man5/core.5.html)), so that
  Kubuntu and Ubuntu with systemd-coredump work alike.

## Decisions

| Decision                                                      | Why                                                                                                                                                                                                                                                                                                                                                                                         |
| ------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| No upload                                                     | rappel sends nothing. Anyone can read a file attached to an issue of a public repository ([docs](https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/attaching-files)), so the user reads the report first, leaves out what is private, and attaches it only when the developers need it                                                              |
| `--short` leaves out the logs, the settings and the processes | An issue is public. A mistake in `config.kdl` still shows, since rappel names it as a problem found, with the setting and its place                                                                                                                                                                                                                                                         |
| `--short` leaves out the commands too                         | The one that lists the packages names about 20 of them, and an issue should be easy to read                                                                                                                                                                                                                                                                                                 |
| The issue form takes the short report as plain text           | GitHub puts it in a code block ([render](https://docs.github.com/en/communities/using-templates-to-encourage-useful-issues-and-pull-requests/syntax-for-githubs-form-schema#attributes-for-textarea)), so that it keeps its lines and `<user>` stays visible. The form takes the error of the command too, for when the command itself fails, as in an older rappel, which does not have it |
| The file goes to the current directory or to the path given   | The maintainer wants rappel to choose no place. When the place cannot be written, or the name is taken, the command fails before it asks anything                                                                                                                                                                                                                                           |
| The name ends in four random characters                       | They tell the reports of a day apart, and the report holds them too, for a file that the user renamed                                                                                                                                                                                                                                                                                       |
| It runs as the user                                           | The settings, the journal and the session are the user's. It refuses root, and only the log of the kernel may need it: members of `adm`, `systemd-journal` and `wheel` read it without ([journalctl(1)](https://www.freedesktop.org/software/systemd/man/latest/journalctl.html))                                                                                                           |
| It shows the `sudo` command and asks first                    | The user sees what runs as root. rappel itself never does                                                                                                                                                                                                                                                                                                                                   |
| The settings go in                                            | They explain many problems. The user reads them first, and can leave them out                                                                                                                                                                                                                                                                                                               |
| It writes the archive with `tar` and `flate2`                 | The image protocol brings `flate2` already, and both are MIT or Apache-2.0. The `tar` program would need the parts in files on the disk first                                                                                                                                                                                                                                               |
| It uses `signal-hook` while the pager or `sudo` runs          | The terminal sends the signal of Ctrl-C to rappel too, which would end it and lose the answers. The standard library handles no signals, and `signal-hook` is small and MIT or Apache-2.0                                                                                                                                                                                                   |
| `-m` leaves out the questions, not the list                   | The user sees what the file holds however the description came                                                                                                                                                                                                                                                                                                                              |

## What stays private

- The report never holds the text of the terminal, the clipboard, the
  history of the shell, the saved tabs or the files of Claude Code. The log
  may name a session of Claude Code by its id, and at `info` by its name.
- The home reads as `~`, and the names of the user and the computer as
  `<user>` and `<host>`. What the user wrote stays as it is.
- Of the journal it takes the lines of rappel, systemd and systemd-coredump
  alone. The shell of a tab that gets no scope of its own stays in the
  cgroup of the unit, so what its programs log counts as the unit's too.
- Of the environment it takes the variables on a short list alone.
- Of the log of apport, which has the crashes of every program and user with
  their command lines, it takes the signal and the program of each crash of
  the user's rappel alone.
- It leaves out the ids of the computer, the serial numbers of the monitors
  and the command line of the kernel, which names disks.
- Only the user can read the file (mode 0600).

## Hidden behaviour changes

None. No other command changes.

## Limits

- A log from before the last 7 days is gone from the report, and so is what
  rappel logs below its level (`log-level`).
- A name of the user or the computer inside a longer word stays.
- The report of a computer without a session on Wayland has no monitors.
