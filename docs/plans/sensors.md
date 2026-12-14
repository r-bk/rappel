# Sensors: the temperatures of the CPU and the memory

Status: planned, not scheduled. The roadmap keeps it in Later (vision
21).

## Why

The maintainer wants the system monitor to show sensor readings of the
machine, starting with the temperature of the CPU. Only readings that
are cheap to take and well documented, from open drivers, count: none
that runs a method of the firmware, reads the embedded controller of a
laptop or sends a command to a device, such as an NVMe drive.

Which sensors pass, and how to read them, takes knowledge of each
driver. That knowledge goes into a library crate of its own,
`rappel-sensors`, which may be published on crates.io later.

The plan is done when a `sensors` card, shown only when `cards` names
it, shows live the temperature of the CPU, of each of its cores where
the CPU reports them, and of each memory module where the kernel
exposes one, every new setting applies live, and rappel reads no other
sensor.

## Sources

Linux 7.0, the kernel of Ubuntu 26.04 ([launchpad]): its documentation
and the drivers named below, read to find out how they behave.

## What Linux offers

### hwmon

- Each sensor chip has a directory `/sys/class/hwmon/hwmonX`, with the
  name of its driver in `name` ([abi-name]). A temperature is
  `tempY_input`, in millidegrees Celsius ([abi-input]), with an optional
  `tempY_label` ([abi-label]) and the limits `tempY_max` and
  `tempY_crit` ([abi-max], [abi-crit]).
- X comes from the order in which the chips register ([hwmon-id]), so
  it may change from one boot to the next. A sensor is known by the
  name of its chip, its label and the device of the chip.
- A file of `/sys` can stay open and be read again from offset 0: the
  kernel then builds its text again ([seq-traverse], [seq-pos]). So
  sensors can be read the way `rappel-sysmon` reads `/proc` (vision 13).
- libsensors, the library behind `sensors`, is LGPL-2.1-or-later
  ([libsensors]), which `deny.toml` does not allow (`AGENTS.md`).

### What a read costs

hwmon does not say what a read costs, so each driver was read:

| Chip (`name`)     | What one read does                                                                                    | Read            |
| ----------------- | ----------------------------------------------------------------------------------------------------- | --------------- |
| `coretemp`        | a register of the CPU, on the core of the sensor, at most once a second                               | yes             |
| `k10temp`         | registers of the CPU, through PCI, with no firmware in between                                        | yes             |
| `spd5118`         | the temperature register of a DDR5 module, over SMBus, never cached                                   | yes, can be off |
| `jc42`            | the same for a DDR4 module                                                                            | yes, can be off |
| `nct6775`, `it87` | the chip of a desktop board, at most every 1.5 s; on some ASUS boards through methods of the firmware | later           |
| `acpitz`          | runs the method `_TMP` of the firmware                                                                | no              |
| `thinkpad`        | reads the embedded controller of the laptop                                                           | no              |
| `iwlwifi`         | sends a command to the Wi-Fi firmware and waits for its answer                                        | no              |
| `nvme`            | sends a command to the drive for its SMART log                                                        | no              |
| `drivetemp`       | sends a command to the drive, which may keep it from spinning down                                    | no              |
| `BAT0`            | runs the method `_BST` of the firmware, at most once a second                                         | no              |
| `amdgpu`          | not read yet                                                                                          | later           |

The sources, in the order of the table: [coretemp-read],
[k10temp-read], [spd5118-volatile], [jc42-volatile], [nct6775-cache],
[it87-cache], [nct6775-wmi], [thermal-hwmon] with [acpi-tmp],
[thinkpad-ec], [iwl-mvm] and [iwl-mld], [nvme-read], [drivetemp-doc],
[battery-bst].

Two more readings stay out. The power of the CPU comes from an energy
counter that only root may read ([rapl-root]). An integrated Intel GPU
has no chip of its own ([i915-dgfx]), and the temperature of the
package covers it.

### The CPU

- `coretemp`, on Intel, has a sensor for the package, labeled
  `Package id N`, and one for each physical core, labeled `Core N` by
  its core id ([coretemp-label]). Its documentation still names the
  first `Physical id` ([coretemp-files]). Each value is TjMax, the
  hottest the CPU may run, less the distance below it that the CPU
  reports, and TjMax is also its `crit` ([coretemp-doc],
  [coretemp-files]).
- It reads each sensor on its own core ([coretemp-read]), through a call
  to that core ([msr-ipi]), so reading every core wakes every core that
  sleeps, once per sample. Linux counts these calls on the line `CAL` of
  `/proc/interrupts` ([ipi-count], [ipi-show]).
- When the last thread of a core goes offline, outside a suspend,
  `coretemp` removes the files of that core ([coretemp-offline]). An
  open file that the kernel removed reads as ENODEV ([kernfs-gone]).
- On the maintainer's Core Ultra 7 155H, `sensors` shows the package
  and 16 cores, with the ids 0 to 8, 12, 16, 20, 24, 28, 32 and 33, and
  `high` and `crit` at 110 C. Its CPU card counts 22 CPUs, so the cores
  of the two cards do not match one to one.
- `k10temp`, on AMD: on some CPUs `Tctl` is a value for fan control on
  a scale of its own, not a temperature. `Tdie`, where the CPU has it,
  is the measured one, and `Tccd1` to `Tccd8` give one value per
  chiplet where the CPU supports them ([k10temp-doc],
  [k10temp-labels]). It has no value per core.

### The memory

- The SMBus drivers of Intel and AMD ([i801-spd], [piix4-spd]) create
  an `spd5118` sensor for each DDR5 or LPDDR5 module that the firmware
  lists, when all the modules are of one type ([smbus-dmi],
  [smbus-types], [smbus-new]).
- For DDR4 they create only the EEPROM of each module, `ee1004`. Its
  sensor, which `jc42` drives, as it drives the TSE2004GB2 and the
  STTS2004 ([jc42-idt], [jc42-st]), shows once that driver is loaded,
  which then scans the addresses 0x18 to 0x1f ([jc42-scan]).
- The limits of a module can be written ([spd5118-doc]).
- The maintainer's laptop exposes no memory sensor.

## What

The steps follow those of the cards of Claude Code (5e15ef7b3d,
cadfca4b9c), so that each commit passes the check: `Card` is matched
without a wildcard, so its new variant comes with its drawing, and a
test wants every name of `cards` in the printed comment of the setting
(`names_every_choice_above_its_setting`), so the name comes with the
printed defaults.

1. **sensors: add the crate rappel-sensors.**
   - The standard library alone: no unsafe code, no other workspace
     crate, no thread and no timer, since its caller decides when to
     read. It logs nothing and has no error type: a sensor that cannot
     be read has no value, as in `rappel-sysmon`.
   - `Sensors::new` takes the root of `/sys`, so that tests lay out
     their own. A scan lists `class/hwmon`, reads `name` of each chip,
     and keeps the chips named `coretemp`, `k10temp`, `spd5118` and
     `jc42`, and of them the sensors it knows: the package and the cores
     of `coretemp`; `Tdie`, else `Tctl`, and `Tccd1` to `Tccd8` of
     `k10temp`; the one sensor of a memory module.
   - Each sensor has a kind, which is package, core, chiplet or memory
     module, a label, and its `max` and `crit` when they lie between 1
     and 200 C.
   - A read names the kinds to read. The scan reads the labels of a
     chip that holds a kind asked for, and the limits and values of
     those kinds only, so that a memory module not asked for opens no
     file but `name`. A change of the kinds scans again. Files open at
     their first read and are read again from offset 0 into one buffer,
     which grows only when a read fills it.
   - A read that fails leaves its sensor out of that reading, and the
     others stay. A file that reads as ENODEV makes the next read scan
     again, so that a core taken offline drops alone
     ([coretemp-offline], [kernfs-gone]). A scan also runs at the first
     read and after `Sensors::reset`.
   - The crate gets an `AGENTS.md` with these rules, `sensors` joins
     the topics of `AGENTS.md`, and the row of vision 6.1 stops saying
     planned.
   - Tests lay out `class/hwmon` under a temporary directory, with the
     chips of the maintainer's laptop and of an AMD desktop with DDR5,
     a core removed between two reads, and a kind not asked for. One
     test reads the running system: each sensor it finds reads between
     -40 and 200 C or has no value, and finding no chip passes, as in a
     virtual machine or a container.
2. **sysmon: sample the temperatures.**
   - `LinuxSampler` holds a `Sensors` on its root of `/sys`. `Options`
     gains what to read: the package, the cores and the memory modules,
     each off by default, which only tests turn on until step 4.
   - `Reading` gains the temperatures, each with its kind, label and
     limits: the hottest package, each core or chiplet, and each memory
     module. Labels are `Arc<str>`, as the names of programs are.
     `History` keeps a ring for the package.
   - `rappel-sysmon` depends on `rappel-sensors`, and vision 6.2 says
     so.
3. **ui: add the sensors card.**
   - `Card::Sensors` comes with its drawing, as the cards of Claude
     Code did (5e15ef7b3d), and the binary opens its list as it opens
     that of CPU.
   - The card is as wide as the CPU card. It shows the hottest package
     as a graph and a value, the hottest memory module as text, and,
     with `per-core #true`, a strip of one bar per core or chiplet, as
     the CPU card does.
   - The graph runs from 0 to the `crit` of the package, else its
     `max`, else 100 C. It turns amber above `warning` and red above
     `critical`, by the height in the graph, as CPU does.
   - Values show in Celsius or Fahrenheit, as the binary asks. Code
     writes the degree sign as `\u{b0}`, since the source is ASCII
     (`AGENTS.md`).
   - The list holds every sensor read, grouped into the package, the
     cores and the memory modules, each with its value and limits.
   - A card that finds no sensor says so, rather than staying empty.
   - It follows `compact` and each value of `theme` as the CPU card
     does. Its color is picked with the maintainer from mockups.
4. **app: offer the sensors card in the cards setting**, as cadfca4b9c
   did for the cards of Claude Code.
   - `sensors` joins the names of `cards`. The printed defaults name
     it, `memory-sensors` and `temperature-unit`, `"celsius"` by
     default or `"fahrenheit"`, and say what `per-core`, `warning` and
     `critical` now also cover.
   - `SystemMonitor::ask` reads the package while the card is in
     `cards` and the panel samples, so while rappel is hidden too under
     `sample-while-hidden`. It reads the cores while the panel shows
     and `per-core` is on or the list of the card is open, and the
     memory modules while the panel shows, unless `memory-sensors
     #false`. `wanted` turns these into the fields of step 2.
   - `Schedule::change` samples at once when one of those fields
     changes, as the system monitor does for a change of what to read
     (`docs/plans/sysmon.md`).
   - Vision 13 lists the card and its source.
5. **changelog: record the sensors card.**

Not in this plan:

- Fans, voltages, the chips of desktop boards, GPUs, drives and the
  battery.
- Publishing `rappel-sensors` on crates.io. It would want doc comments,
  which rappel's rules leave out (`AGENTS.md`), and the maintainer
  decides when.

## Decisions and their reasons

| Decision                                                              | Reason                                                                                                                                                                                |
| --------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Only the chips that the table reads                                   | The maintainer's choice (2026-12-14): cheap, documented reads from open drivers. The others run firmware, read the embedded controller or send commands to a device                   |
| No commands to NVMe drives                                            | The maintainer's choice (2026-12-14)                                                                                                                                                  |
| Memory modules read, with a setting to stop them                      | The maintainer's choice (2026-12-14): an SMBus read counts as cheap                                                                                                                   |
| The CPU and the memory first                                          | The maintainer's choice (2026-12-14)                                                                                                                                                  |
| A value per core where the CPU has one                                | The maintainer's choice (2026-12-14)                                                                                                                                                  |
| The card shown only when `cards` names it                             | The maintainer's choice (2026-12-14). On a laptop such as the maintainer's it would show the CPU alone                                                                                |
| A crate of its own                                                    | The maintainer's choice (2026-12-14): the knowledge of drivers may serve other programs, from crates.io                                                                               |
| rappel reads the files, not libsensors                                | libsensors is LGPL-2.1-or-later ([libsensors])                                                                                                                                        |
| No new dependency                                                     | `rappel-sysmon` reads `/sys` with the standard library already, and `AGENTS.md` prefers it                                                                                            |
| Cores read only with `per-core` or the list                           | Each core is read on its own core, which wakes it ([coretemp-read])                                                                                                                   |
| `per-core` shared with the CPU card                                   | One setting turns on the values per core of both cards                                                                                                                                |
| `Tdie` before `Tctl`                                                  | `Tctl` is not a temperature on some CPUs ([k10temp-doc])                                                                                                                              |
| A graph up to `crit`                                                  | The CPU does not run past it, so `warning` and `critical` keep their meaning as shares of the graph, as for CPU, which cannot pass 100%                                               |
| Limits outside 1 to 200 C left out                                    | The limits of memory modules can be written ([spd5118-doc]), and the maintainer's NVMe drive reports -273.1 and 65261.8 C                                                             |
| A sensor known by chip, label and device                              | `hwmonX` follows the order of registration ([hwmon-id])                                                                                                                               |
| Celsius by default                                                    | The unit of the kernel; `temperature-unit` gives Fahrenheit                                                                                                                           |
| The package read while hidden, the cores and modules only while shown | The graph of the package keeps its history under `sample-while-hidden`. The strip and the modules show current values only, so reading them while hidden would wake cores for nothing |
| As wide as the CPU card                                               | It holds a graph and a strip, as the CPU card does                                                                                                                                    |
| A failed sensor left out alone                                        | `coretemp` removes the files of a core that goes offline ([coretemp-offline]); leaving out the chip would blank the package and the other cores                                       |
| The steps of the cards of Claude Code                                 | Each commit passes the check, which a variant of `Card` without its drawing, or a name of `cards` without its printed comment, would fail                                             |

## Hidden behaviour changes

- `per-core #true` with the sensors card shown also reads the
  temperature of each core, which wakes each core once per sample.
- With `sample-while-hidden #true`, the package is read while rappel is
  hidden, once per sample. The cores and the memory modules are not.
- Shown next to the five default cards, the sensors card halves the
  Disk card, as any card past their width does (`CROWDED` in
  `rappel-ui`).
- `warning` and `critical` also color the temperature graph.
- With the card shown, each sample reads `/sys/class/hwmon`, and the
  SMBus once per memory module unless `memory-sensors #false`.
- Without `sensors` in `cards`, rappel reads no sensor.

## Limits

- Linux only, as vision 13 says.
- On AMD, a CPU with `Tctl` alone may show no real temperature, and its
  values are per chiplet, not per core.
- The sensor of a DDR4 module needs `jc42` loaded by hand, and modules
  of mixed types get no sensor ([smbus-dmi]).
- A laptop may expose no memory sensor, as the maintainer's does.
- A chip that registers while the card shows, such as one whose driver
  is loaded later, and a core brought back online, show at the next
  scan: after a read that fails with ENODEV, or after the panel hides
  and shows again.
- `coretemp` takes a new value at most once a second
  ([coretemp-read]), so an `interval` below 1 repeats its values.

## To verify by hand

- On the maintainer's laptop: the package and the 16 cores match
  `sensors`, and no memory module shows. A core taken offline with
  `chcpu -d` drops alone, and shows again after the panel hides and
  shows again once the core is back online.
- On desktops with DDR5, Intel and AMD: the modules match `sensors`,
  and with `memory-sensors #false` rappel opens no file of a memory
  module but `name`.
- On an AMD CPU with `Tdie` and `Tccd`: the labels and values match
  `sensors`.
- The calls to other cores on the line `CAL` of `/proc/interrupts`
  ([ipi-show]) with the card shown, with `per-core` on and off.

## Progress

| Step                                                | State       |
| --------------------------------------------------- | ----------- |
| 1. sensors: add the crate rappel-sensors            | not started |
| 2. sysmon: sample the temperatures                  | not started |
| 3. ui: add the sensors card                         | not started |
| 4. app: offer the sensors card in the cards setting | not started |
| 5. changelog: record the sensors card               | not started |

[launchpad]: https://launchpad.net/ubuntu/resolute/+source/linux
[abi-name]: https://github.com/torvalds/linux/blob/v7.0/Documentation/ABI/testing/sysfs-class-hwmon#L1
[abi-input]: https://github.com/torvalds/linux/blob/v7.0/Documentation/ABI/testing/sysfs-class-hwmon#L440-L446
[abi-crit]: https://github.com/torvalds/linux/blob/v7.0/Documentation/ABI/testing/sysfs-class-hwmon#L448-L455
[abi-max]: https://github.com/torvalds/linux/blob/v7.0/Documentation/ABI/testing/sysfs-class-hwmon#L385
[abi-label]: https://github.com/torvalds/linux/blob/v7.0/Documentation/ABI/testing/sysfs-class-hwmon#L536
[hwmon-id]: https://github.com/torvalds/linux/blob/v7.0/drivers/hwmon/hwmon.c#L916
[seq-traverse]: https://github.com/torvalds/linux/blob/v7.0/fs/seq_file.c#L91-L97
[seq-pos]: https://github.com/torvalds/linux/blob/v7.0/fs/seq_file.c#L194-L202
[libsensors]: https://github.com/lm-sensors/lm-sensors/blob/V3-6-2/lib/sensors.h#L7
[coretemp-read]: https://github.com/torvalds/linux/blob/v7.0/drivers/hwmon/coretemp.c#L409-L418
[coretemp-label]: https://github.com/torvalds/linux/blob/v7.0/drivers/hwmon/coretemp.c#L351-L353
[coretemp-doc]: https://github.com/torvalds/linux/blob/v7.0/Documentation/hwmon/coretemp.rst#L34-L47
[coretemp-files]: https://github.com/torvalds/linux/blob/v7.0/Documentation/hwmon/coretemp.rst#L50-L61
[k10temp-read]: https://github.com/torvalds/linux/blob/v7.0/drivers/hwmon/k10temp.c#L130-L171
[k10temp-labels]: https://github.com/torvalds/linux/blob/v7.0/drivers/hwmon/k10temp.c#L193-L197
[k10temp-doc]: https://github.com/torvalds/linux/blob/v7.0/Documentation/hwmon/k10temp.rst#L105-L133
[spd5118-volatile]: https://github.com/torvalds/linux/blob/v7.0/drivers/hwmon/spd5118.c#L438-L446
[spd5118-doc]: https://github.com/torvalds/linux/blob/v7.0/Documentation/hwmon/spd5118.rst#L34-L46
[jc42-volatile]: https://github.com/torvalds/linux/blob/v7.0/drivers/hwmon/jc42.c#L458-L471
[jc42-idt]: https://github.com/torvalds/linux/blob/v7.0/Documentation/hwmon/jc42.rst#L24
[jc42-st]: https://github.com/torvalds/linux/blob/v7.0/Documentation/hwmon/jc42.rst#L74
[jc42-scan]: https://github.com/torvalds/linux/blob/v7.0/Documentation/hwmon/jc42.rst#L99-L114
[smbus-dmi]: https://github.com/torvalds/linux/blob/v7.0/drivers/i2c/i2c-smbus.c#L383-L413
[smbus-types]: https://github.com/torvalds/linux/blob/v7.0/drivers/i2c/i2c-smbus.c#L425-L442
[smbus-new]: https://github.com/torvalds/linux/blob/v7.0/drivers/i2c/i2c-smbus.c#L456-L470
[i801-spd]: https://github.com/torvalds/linux/blob/v7.0/drivers/i2c/busses/i2c-i801.c#L1192-L1196
[piix4-spd]: https://github.com/torvalds/linux/blob/v7.0/drivers/i2c/busses/i2c-piix4.c#L974
[nct6775-cache]: https://github.com/torvalds/linux/blob/v7.0/drivers/hwmon/nct6775-core.c#L1577
[it87-cache]: https://github.com/torvalds/linux/blob/v7.0/drivers/hwmon/it87.c#L874
[nct6775-wmi]: https://github.com/torvalds/linux/blob/v7.0/drivers/hwmon/nct6775-platform.c#L129
[thermal-hwmon]: https://github.com/torvalds/linux/blob/v7.0/drivers/thermal/thermal_hwmon.c#L50-L61
[acpi-tmp]: https://github.com/torvalds/linux/blob/v7.0/drivers/acpi/thermal.c#L129-L139
[thinkpad-ec]: https://github.com/torvalds/linux/blob/v7.0/drivers/platform/x86/lenovo/thinkpad_acpi.c#L693-L702
[iwl-mvm]: https://github.com/torvalds/linux/blob/v7.0/drivers/net/wireless/intel/iwlwifi/mvm/tt.c#L238-L269
[iwl-mld]: https://github.com/torvalds/linux/blob/v7.0/drivers/net/wireless/intel/iwlwifi/mld/thermal.c#L82-L96
[nvme-read]: https://github.com/torvalds/linux/blob/v7.0/drivers/nvme/host/hwmon.c#L60-L91
[drivetemp-doc]: https://github.com/torvalds/linux/blob/v7.0/Documentation/hwmon/drivetemp.rst#L36-L48
[battery-bst]: https://github.com/torvalds/linux/blob/v7.0/drivers/acpi/battery.c#L570-L584
[rapl-root]: https://github.com/torvalds/linux/blob/v7.0/drivers/powercap/powercap_sys.c#L367-L371
[i915-dgfx]: https://github.com/torvalds/linux/blob/v7.0/drivers/gpu/drm/i915/i915_hwmon.c#L915-L916
[coretemp-offline]: https://github.com/torvalds/linux/blob/v7.0/drivers/hwmon/coretemp.c#L726-L766
[kernfs-gone]: https://github.com/torvalds/linux/blob/v7.0/fs/kernfs/file.c#L173-L174
[msr-ipi]: https://github.com/torvalds/linux/blob/v7.0/arch/x86/lib/msr-smp.c#L34-L42
[ipi-count]: https://github.com/torvalds/linux/blob/v7.0/arch/x86/kernel/smp.c#L266-L270
[ipi-show]: https://github.com/torvalds/linux/blob/v7.0/arch/x86/kernel/irq.c#L111-L114
