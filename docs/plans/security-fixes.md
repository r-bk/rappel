# Security fixes

Status: in progress.

## Why

A security review of `main` found no way for the output of a program to
run a command, to read or delete a local file, or to corrupt memory. It
found three faults that are worth a fix.

1. **REP freezes rappel.** `CSI Ps b` repeats the last character up to
   once per cell of the screen, through `put_char` one character at a
   time. In insert mode each of them also moves the rest of its row. The
   IO thread parses each read of the PTY under the lock of its pane, and
   the main thread waits for that lock to draw (vision 7), so all of
   rappel stops while it parses a read. 64 KiB of `a CSI 65535 b`
   repeated, in a release build without LTO, took:

   | Screen  | Insert mode off | Insert mode on |
   | ------- | --------------- | -------------- |
   | 200x50  | 0.86 s          | 3.0 s          |
   | 400x100 | 2.7 s           | 18 s           |

   A read holds at most 4 KiB while the IO thread falls behind, as it
   does here, and up to about 40 KiB while it keeps up
   ([Measurements](#measurements)). In insert mode on a screen of
   400x100, each read of 4 KiB thus held the lock for 1.1 s, and a first
   read of 40 KiB for about 11 s. A crafted file printed with `cat`, or a
   hostile host behind ssh, stalls the band or the window this way for as
   long as it keeps sending.

2. **A resume record outlives the program that reported it.** Every
   program in a pane gets `OSC7577_TOKEN` with
   `resume-programs-on-start #true`, and may name any live process of
   the user in the session of the pane's shell as the owner of a
   record. The shell leads that session, so a program can name it, or a
   child of its own that it leaves running, and exit. The record then
   stays until the pane closes, and the next start of rappel runs its
   command without asking. A short-lived program, such as the install
   script of a package or a tool in a sandbox, thus gets its command run
   after it is gone. The spec trusts the programs of the user
   ("Programs running as the same user or root are trusted"), and says
   that the pid "isn't a security mechanism" ([spec][spec]), so no check
   of the pid closes this for every program. It can tie the record to
   the program that the pane shows, as the spec ties a resume to the one
   foreground job of a terminal.

3. **Image data in transfer is outside the quota.** The images of each
   screen take at most 128 MiB, but the data of a kitty transmission in
   chunks, of an iTerm2 file and of an iTerm2 file in parts takes up to
   128 MiB each besides, and a file in parts that never ends keeps its
   data until RIS. One pane can thus hold about 640 MiB, and each other
   pane as much.

[spec]: https://www.superlogical.com/rex/docs/build/program-resume

## What

1. **docs: plan the security fixes.** This file.
2. **vt: write a repeated character a row at a time.** REP fills the
   cells of each row that the run reaches at once, as the fast path of
   ASCII text does, and in insert mode moves the rest of the row once
   for the whole part of the run in it. The characters at the edge, a
   wide one in the last column and a row that ends without autowrap, keep
   going through `put_char`. The result stays the same as printing the
   characters one by one.
3. **app: yield the lock of a pane between slices of a read.** After
   step 2, a read of 4 KiB of REP in insert mode still holds the lock for
   62 ms on a screen of 400x100, one of ED 2 for 26 ms, and a read of
   40 KiB ten times as long ([Measurements](#measurements)). The IO
   thread parses a read in slices of 1 KiB, and once the read has held
   the fair lock for 4 ms, hands it between two slices to the main loop
   when it waits for it ([FairMutexGuard::bump][bump]), so that no
   sequence that changes the whole screen in a few bytes keeps the main
   loop from drawing for longer than 4 ms and one slice. A read of
   ordinary output, which takes less, is still drawn whole.
4. **pty: expose the foreground process group of the PTY.** `Shell`
   gives the process group that `tcgetpgrp` names for its PTY
   ([tcgetpgrp(3)][tcgetpgrp]).
5. **app: resume a program only while it runs in the foreground.** With
   `resume-programs-on-start #true`:
   - A report is accepted only when its owner is in the foreground
     process group of the pane's terminal, which `/proc/<pid>/stat`
     names in `tpgid` ([proc_pid_stat(5)][stat]), and is rejected
     otherwise, which removes the record of its pid.
   - An owner in the shell's own process group is rejected, unless it is
     the shell's pid and that process no longer runs the program that
     rappel started, compared by the device and inode of
     `/proc/<pid>/exe`, as after `exec copilot`, nor one of the shells
     that `/etc/shells` names ([shells(5)][shells]), compared the same
     way or by the path of the link.
   - The IO thread compares the process group of the owner with the
     foreground one of the PTY at each pass of its loop, and drops the
     record 2 s after the owner leaves the foreground, as it does 2 s
     after the owner exits. An owner that comes back within the 2 s
     keeps its record.
6. **vt: share the quota of the images in transfer.** The data of the
   kitty transmission, the iTerm2 file and the iTerm2 file in parts
   takes at most 128 MiB together. A transfer that would pass it fails,
   as one past 128 MiB alone did before, and a kitty transmission gets
   `ENOSPC`.
7. **changelog: record the security fixes.**

Vision 7, `docs/rendering.md` and the `AGENTS.md` of the binary change
with step 3, `docs/sequences.md` and the `AGENTS.md` of the binary with
step 5, and `docs/sequences.md`, vision 18 and the `AGENTS.md` of
`rappel-vt` with step 6.

[bump]: https://docs.rs/lock_api/0.4/lock_api/struct.MutexGuard.html#method.bump
[tcgetpgrp]: https://man7.org/linux/man-pages/man3/tcgetpgrp.3.html
[stat]: https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html
[shells]: https://man7.org/linux/man-pages/man5/shells.5.html

## Decisions and their reasons

| Decision                                                   | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| ---------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Plan and fixes in one pull request                         | The maintainer asked for it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| REP writes rows at once rather than repeating less         | REP prints the character again, across rows ([ECMA-48][ecma-48] 8.3.103), and ncurses sends it for a run of one character when its screen is not in Unicode mode (`EmitRange` in [tty_update.c][ncurses-rep]). Written row by row, a screenful of REP costs about what a screenful of text costs                                                                                                                                                                                                                                                                                               |
| The IO thread yields the lock between slices of a read     | REP and ED 2 still cost a screenful each after step 2, so only a bound on the bytes parsed under one hold of the lock bounds the wait of the main loop                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Slices of 1 KiB                                            | 64 KiB of text took 260 to 300 us to parse in slices of 64 KiB, 4 KiB, 1 KiB and 256 B alike, so a smaller slice costs nothing measurable, while it caps each hold of the lock at the cost of 1 KiB                                                                                                                                                                                                                                                                                                                                                                                            |
| A yield only to a waiting thread                           | `bump` gives the lock away only when another thread waits for it, so a read that nobody waits on runs as before                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| A yield only after 4 ms under the lock                     | Text and LF parse the largest read measured, of 43 KiB, in about 3 ms ([Measurements](#measurements)), so a read of ordinary output is still drawn whole, as before step 3, while the main loop waits at most 4 ms and one slice                                                                                                                                                                                                                                                                                                                                                               |
| The owner must be in the foreground, not only alive        | The spec says that a program reports again "when it gets the terminal back, for example after it is continued from a stop", and that a terminal "resumes at most one record in the foreground"                                                                                                                                                                                                                                                                                                                                                                                                 |
| The foreground at a report from `/proc/<pid>/stat`         | The report reaches the main thread, which does not hold the PTY. The owner is in the session of the shell, so its controlling terminal is the pane's                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| The foreground later from `tcgetpgrp` in the IO thread     | The IO thread holds the PTY and already watches the owner. One `ioctl` a pass costs less than reading `/proc`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| No owner in the shell's own process group                  | The shell's group is the foreground one whenever the shell waits for input, and a process of the same session may join it ([setpgid(2)][setpgid]), so such an owner would keep its record while the user sits at the prompt                                                                                                                                                                                                                                                                                                                                                                    |
| The shell itself may own a record once it ran `exec`       | `docs/plans/program-resume.md` keeps a program that took the place of the shell. The device and inode of `/proc/<pid>/exe` stay the same when the package of the shell is updated, where its path gets ` (deleted)`                                                                                                                                                                                                                                                                                                                                                                            |
| Not after an `exec` of a shell                             | A shell that takes the place of the one that rappel started sits at the prompt again in the shell's group: `exec fish` in `~/.bashrc`, a wrapper named in `SHELL` that runs the real shell through `exec`, or `exec bash` after an update of bash. `/etc/shells` lists the shells of the system ([shells(5)][shells]), and the device and inode of an entry are those of the file that it links to, such as `dash` for `/bin/sh`. A shell whose file an update replaced since matches by the path of its `exe` link, without the ` (deleted)` that the kernel appends ([proc_pid_exe(5)][exe]) |
| A list of shells that cannot be read names every program   | Losing the record of a program that took the place of the shell costs less than keeping one that outlives its program                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| The same 2 s after leaving the foreground as after an exit | A short job that the program runs in the foreground of its own should not drop the record of a program that does not stop                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| No question before a resume                                | The maintainer chose the foreground rule, and `docs/plans/program-resume.md` decided against a question                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| One quota for the transfers of a pane, not for the process | A quota for the process would let one pane refuse the images of the others. A quota for each screen bounds a pane as the images of a screen are bounded                                                                                                                                                                                                                                                                                                                                                                                                                                        |

[ecma-48]: https://ecma-international.org/wp-content/uploads/ECMA-48_5th_edition_june_1991.pdf
[ncurses-rep]: https://github.com/ThomasDickey/ncurses-snapshots/blob/master/ncurses/tty/tty_update.c
[setpgid]: https://man7.org/linux/man-pages/man2/setpgid.2.html
[exe]: https://man7.org/linux/man-pages/man5/proc_pid_exe.5.html

## Limits

- Any program of the pane, also one in the background, can still name
  the program in the foreground, such as a shell started from the
  prompt, or join its process group ([setpgid(2)][setpgid]) and name
  itself, and its record then lives as long as that program stays in the
  foreground. A shell that `/etc/shells` does not name counts as a
  program when it takes the place of the pane's shell. A program that
  ignores `SIGTTOU` may also take the foreground with `tcsetpgrp`
  ([tcsetpgrp(3)][tcgetpgrp]), which stops the shell from reading the
  keyboard while it holds it.
- The IO thread sees an owner leave the foreground only when it wakes,
  for output, a key or a resize. An owner that hands the foreground over
  in silence keeps its record until then.
- The main loop may still wait for the lock for 4 ms and one slice, and
  a slice of 1 KiB of REP holds it for up to about 15 ms on a screen of
  400x100 ([Measurements](#measurements)).
- Each pane may still hold 128 MiB of images on each screen and 128 MiB
  in transfer, so many hostile panes still take much memory.
- The review's low findings are left for later: settings for OSC 52
  writes and for OSC 9 and OSC 777 notifications, OSC 7 from a remote
  host with an empty host or `localhost`, controls in the text of an
  input method, clipboard pipes without a timeout, variables of systemd
  and D-Bus in the shell's environment, the temporary file of
  `rappel claude install`, the bytes of clusters in the scrollback
  limit, and overflow checks in release builds.

## Hidden behaviour changes

- Step 2: none meant. Tests compare REP with the characters printed one
  by one, in insert mode, without autowrap and with wide characters.
- Step 3: the main loop may draw a frame in the middle of a read that
  takes longer than 4 ms to parse, as it could before between two reads,
  so a frame may show part of what one write of a program brings. A
  program that sets synchronized output (mode 2026) does not see it,
  since the main loop holds frames back while the mode is set.
- Step 5, with `resume-programs-on-start #true` only:
  - A report whose owner is not in the foreground of the pane, such as
    one of a program in the background or one that names the shell at
    its prompt, is rejected, which removes the record of that pid.
  - A record goes 2 s after its owner leaves the foreground, such as
    after `Ctrl+Z`, until the program reports again.
  - A program that runs in the shell's own process group, as with job
    control off (`set +m`), cannot own a record.
  - A program that runs through `exec` in the shell's place owns no
    record when `/etc/shells` names it, as the interpreter of a shell
    script is named, or when the list cannot be read.
- Step 6: a transfer fails when the data of the other transfers leaves
  no room for it. A file in parts that never ends keeps its room until
  it ends, until another `MultipartFile` replaces it, or until RIS.

## Measurements

Reads of the PTY through `Shell::read` with a buffer of 64 KiB, while the
shell printed 1 to 8 MiB of `a` with `head` and `tr`: a reader that
waited 20 ms after each read, as one that falls behind, got at most
4 KiB, the buffer of the line discipline (`docs/plans/parser.md`), and
one that read again at once got up to 36 to 43 KiB in three runs.

64 KiB, parsed in a release build without LTO, after step 2. Each run
repeats one piece: `a CSI 65535 b` for REP, `a` for text, `CSI 2 J` for
ED 2 and LF for LF:

| Screen  | REP    | REP in insert mode | Text    | Text in insert mode | ED 2   | LF     |
| ------- | ------ | ------------------ | ------- | ------------------- | ------ | ------ |
| 200x50  | 206 ms | 253 ms             | 0.43 ms | 2.7 ms              | 106 ms | 3.9 ms |
| 400x100 | 816 ms | 988 ms             | 0.24 ms | 3.6 ms              | 413 ms | 4.5 ms |

REP thus costs 3 to 18 times less than before step 2, about twice what
ED 2 costs. The cost is the same for each byte, so a read of 4 KiB
holds the lock for a sixteenth of it, one of 40 KiB for five eighths,
and a slice of 1 KiB of step 3 for a sixty-fourth: at most about 15 ms,
for REP in insert mode on a screen of 400x100. Text and LF take about
3 ms at most for the largest read measured, of 43 KiB.

## Progress

- [x] Plan
- [x] REP a row at a time
- [x] The lock yielded between slices of a read
- [x] The foreground group of the PTY
- [x] Foreground owner
- [x] One quota for the transfers
- [x] Changelog
