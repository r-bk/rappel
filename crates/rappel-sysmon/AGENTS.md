# rappel-sysmon

The sampler of the system monitor and its history (vision 6.1, 13,
`docs/plans/sysmon.md`). The root `AGENTS.md` applies; these invariants
add to it.

- No workspace crate other than `rappel-config` (vision 6.2), no threads
  and no timers: the binary decides when to sample, and on which thread.
- `Options::read` reads the settings of the `system-monitor` group that
  the sampler and the history need. The settings of the panel's look and
  place are the binary's.
- The only IO is the reading of `/proc` and `/sys`. `LinuxSampler::new`
  takes both roots, so that tests lay out their own.
- The five files of `/proc` open at their first read, and one that does
  not open is tried again at the next sample. Then they stay open and are
  read again with `FileExt::read_at` into one buffer, which grows only
  when a read fills it. Parsing works on the bytes in place. A sample
  allocates only when the buffer grows, the count of cores changes, or
  the list of interfaces or disks changes.
- Busy time is the sum of the first eight fields of a `cpu` line less
  idle and iowait. guest and guest_nice stay out, since the kernel counts
  them in user and nice as well
  ([cputime.c](https://github.com/torvalds/linux/blob/v6.12/kernel/sched/cputime.c#L152-L159)).
- The load average comes from `/proc/loadavg`, read with the CPU share:
  the load over 1, 5 and 15 minutes, and the threads that run or wait to
  run now, of all threads
  ([proc_loadavg(5)](https://man7.org/linux/man-pages/man5/proc_loadavg.5.html)).
  `Load::cpus` counts the `cpu` lines of `/proc/stat` after the total,
  which are the online CPUs
  ([stat.c](https://github.com/torvalds/linux/blob/v6.12/fs/proc/stat.c#L139-L156)),
  so that a load can be read as a share of them. A load that cannot be
  read, or a `/proc/stat` that cannot, leaves the load out.
- Memory follows the columns of `free`: used is `MemTotal` less
  `MemAvailable`, free is `MemFree`, shared is `Shmem`, buff/cache is
  `Buffers` plus `Cached` plus `SReclaimable`, and used swap is
  `SwapTotal` less `SwapFree`
  ([free(1)](https://man7.org/linux/man-pages/man1/free.1.html),
  [proc_meminfo(5)](https://man7.org/linux/man-pages/man5/proc_meminfo.5.html)).
  A `MemAvailable` that is missing, 0 or above `MemTotal` gives way to
  `MemFree`, as in `free`
  ([meminfo.c](https://gitlab.com/procps-ng/procps/-/blob/v4.0.4/library/meminfo.c#L693-L705)).
- `History` keeps rings for the graphs only. Memory has none, since its
  card shows the current values; `History::latest` holds them.
- `History::push` empties the rings of a series that a reading lacks, so
  that a graph never joins samples across a gap.
- Network and disk count only devices that have a `device` link under
  `/sys/class/net/<if>` or `/sys/block/<name>`. The kernel makes the link
  only for a device with a parent, and never for a partition
  ([core.c](https://github.com/torvalds/linux/blob/v6.12/drivers/base/core.c#L3423-L3425)),
  and `/sys/block` holds whole disks only
  ([genhd.c](https://github.com/torvalds/linux/blob/v6.12/block/genhd.c#L465-L466)),
  so bridges, veth pairs, tunnels, partitions, loop, device-mapper, md
  and zram devices do not count the same bytes again. Sectors are 512
  bytes whatever the device
  ([stat](https://www.kernel.org/doc/html/latest/block/stat.html#read-sectors-write-sectors-discard-sectors)).
- Rates count each device on its own: a device seen for the first time,
  or a counter that went back, adds nothing to that sample, so that a
  device plugged in or added again shows no spike.
- `Reading::interfaces` lists the interfaces that network counts, each
  with its own rates, for the list of the network card. An interface
  seen for the first time has none.
- A metric that is not shown is not read, and its counters are dropped,
  so that it starts over when it shows again rather than averaging over
  the time it was off.
- The first sample, and the first after `Sampler::reset`, gives no share
  and no rates, only memory.
- A file that cannot be opened or read leaves its metric out, with one
  warning for the file. It is a value, not an error, so the crate has no
  error type.
- `Sampler::read_programs` scans the processes and groups them by
  program, and `Sampler::forget_programs` drops what an earlier scan
  left, so that a scan after a pause starts over. Its first scan, and the
  first after `forget_programs` or `reset`, gives no CPU and no disk.
- A scan reads `/proc/stat` from the file that the CPU card reads, lists
  `/proc`, and reads `stat` of every process, `io` of those whose `io`
  opened at their first scan, which are the user's own
  ([proc_pid_io(5)](https://man7.org/linux/man-pages/man5/proc_pid_io.5.html)).
  It never reads `cmdline`, which takes the lock of the memory map of
  the process (`get_mm_cmdline` in
  [base.c](https://github.com/torvalds/linux/blob/v6.12/fs/proc/base.c),
  `__access_remote_vm` in
  [memory.c](https://github.com/torvalds/linux/blob/v6.12/mm/memory.c)),
  so that a process stuck with that lock cannot stall a scan. The files of a process open at each scan, since processes come
  and go, and a process whose `stat` cannot be read is left out without
  a warning, since it may have ended.
- Kernel threads, with `PF_KTHREAD` in the flags of `stat`
  ([sched.h](https://github.com/torvalds/linux/blob/v6.12/include/linux/sched.h)),
  are left out, and their pids are remembered while `/proc` lists them,
  so that their `stat` is read only once.
- A process counts as new when its pid is new or its start time, field
  22 of `stat`, changed. A new process started after the last scan, so
  it adds all its CPU and disk to its first scan. CPU is the ticks of
  the process, fields 14 and 15, over those of all CPUs in the `cpu`
  line of `/proc/stat` since the last scan, and the sum of a program
  stops at 1, since the two counters are read at different times.
  Memory is field 24 of `stat`, in pages of the size that
  `AT_PAGESZ` gives in `/proc/self/auxv`
  ([proc_pid_stat(5)](https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html),
  [getauxval(3)](https://man7.org/linux/man-pages/man3/getauxval.3.html)).
  Disk is the rates of `read_bytes` and `write_bytes` of `io`.
- A program takes the name `comm`, cut at 15 bytes by the kernel, and a
  process that renames itself moves to its new name at the next scan.
- Names are `Arc<str>`, so that the binary may move the sampler to
  another thread.
- Tests lay out `/proc` and `/sys` under the temporary directory, one per
  test, and remove them; two tests read the files of the running system.
