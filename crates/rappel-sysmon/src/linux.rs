use std::{
    ffi::OsStr,
    fs::File,
    io::ErrorKind,
    os::unix::{ffi::OsStrExt, fs::FileExt},
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use tracing::warn;

use crate::{
    Card, Interface, Io, Load, Memory, Options, Program, Reading, Sampler, Traffic,
    programs::Programs,
};

const SECTOR: u64 = 512;
const KIB: u64 = 1024;
const FIRST_READ: usize = 4096;
const CPU_FIELDS: usize = 8;
const IDLE: usize = 3;
const IOWAIT: usize = 4;

pub struct LinuxSampler {
    buffer: Vec<u8>,
    stat: Source,
    loadavg: Source,
    meminfo: Source,
    net: Source,
    diskstats: Source,
    cpu: Option<Ticks>,
    cores: Vec<Ticks>,
    interfaces: Devices,
    disks: Devices,
    programs: Programs,
}

impl LinuxSampler {
    pub fn system() -> Self {
        LinuxSampler::new(Path::new("/proc"), Path::new("/sys"))
    }

    pub fn new(proc: &Path, sys: &Path) -> Self {
        LinuxSampler {
            buffer: Vec::new(),
            stat: Source::new(proc.join("stat")),
            loadavg: Source::new(proc.join("loadavg")),
            meminfo: Source::new(proc.join("meminfo")),
            net: Source::new(proc.join("net/dev")),
            diskstats: Source::new(proc.join("diskstats")),
            cpu: None,
            cores: Vec::new(),
            interfaces: Devices::new(sys.join("class/net")),
            disks: Devices::new(sys.join("block")),
            programs: Programs::new(proc),
        }
    }

    fn read_cpu(&mut self, per_core: bool, reading: &mut Reading) -> usize {
        reading.cpu = None;
        reading.cores.clear();
        let Some(text) = self.stat.read(&mut self.buffer) else {
            self.cpu = None;
            self.cores.clear();
            return 0;
        };
        let cpus = (lines(text).skip(1))
            .take_while(|line| line.starts_with(b"cpu"))
            .count();
        let mut lines = cpu_lines(text);
        let total = lines
            .next()
            .and_then(|(name, ticks)| (name == b"cpu").then_some(ticks));
        if let (Some(old), Some(new)) = (self.cpu, total) {
            reading.cpu = Some(new.share_since(old));
        }
        self.cpu = total;
        if !per_core {
            self.cores.clear();
            return cpus;
        }
        if lines.clone().count() != self.cores.len() {
            self.cores.clear();
            self.cores.extend(lines.map(|(_, ticks)| ticks));
            return cpus;
        }
        for (old, (_, new)) in self.cores.iter_mut().zip(lines) {
            reading.cores.push(new.share_since(*old));
            *old = new;
        }
        cpus
    }

    fn read_load(&mut self, cpus: usize) -> Option<Load> {
        let cpus = u32::try_from(cpus).ok().filter(|&cpus| cpus > 0)?;
        load(self.loadavg.read(&mut self.buffer)?, cpus)
    }

    fn read_memory(&mut self) -> Option<Memory> {
        memory(self.meminfo.read(&mut self.buffer)?)
    }

    fn read_network(&mut self, now: Instant, each: &mut Vec<Interface>) -> Option<Traffic> {
        each.clear();
        let Some(text) = self.net.read(&mut self.buffer) else {
            self.interfaces.forget();
            return None;
        };
        let total = self.interfaces.update(interfaces(text), now);
        each.extend(self.interfaces.each().map(|(name, rates)| Interface {
            name: name.clone(),
            traffic: rates.map(|(received, sent)| Traffic { received, sent }),
        }));
        let (received, sent) = total?;
        Some(Traffic { received, sent })
    }

    fn read_disk(&mut self, now: Instant) -> Option<Io> {
        let Some(text) = self.diskstats.read(&mut self.buffer) else {
            self.disks.forget();
            return None;
        };
        let (read, written) = self.disks.update(disks(text), now)?;
        Some(Io {
            read: read * SECTOR as f64,
            written: written * SECTOR as f64,
        })
    }
}

impl Sampler for LinuxSampler {
    fn read(&mut self, options: &Options, now: Instant, reading: &mut Reading) {
        if options.shows(Card::Cpu) {
            let cpus = self.read_cpu(options.per_core, reading);
            reading.load = self.read_load(cpus);
        } else {
            reading.cpu = None;
            reading.cores.clear();
            reading.load = None;
            self.cpu = None;
            self.cores.clear();
        }
        reading.memory = if options.shows(Card::Memory) {
            self.read_memory()
        } else {
            None
        };
        reading.network = if options.shows(Card::Network) {
            self.read_network(now, &mut reading.interfaces)
        } else {
            self.interfaces.forget();
            reading.interfaces.clear();
            None
        };
        reading.disk = if options.shows(Card::Disk) {
            self.read_disk(now)
        } else {
            self.disks.forget();
            None
        };
    }

    fn reset(&mut self) {
        self.cpu = None;
        self.cores.clear();
        self.interfaces.forget();
        self.disks.forget();
        self.programs.forget();
    }

    fn read_programs(&mut self, now: Instant, programs: &mut Vec<Program>) {
        let total = (self.stat.read(&mut self.buffer))
            .and_then(|text| cpu_lines(text).next())
            .map(|(_, ticks)| ticks.total);
        self.programs.read(now, total, programs);
    }

    fn forget_programs(&mut self) {
        self.programs.forget();
    }
}

struct Source {
    path: PathBuf,
    file: Option<File>,
    warned: bool,
}

impl Source {
    fn new(path: PathBuf) -> Self {
        Source {
            path,
            file: None,
            warned: false,
        }
    }

    fn read<'b>(&mut self, buffer: &'b mut Vec<u8>) -> Option<&'b [u8]> {
        if self.file.is_none() {
            match File::open(&self.path) {
                Ok(file) => self.file = Some(file),
                Err(err) => {
                    self.warn("open", &err);
                    return None;
                }
            }
        }
        let file = self.file.as_ref()?;
        match read_all(file, buffer) {
            Ok(len) => Some(&buffer[..len]),
            Err(err) => {
                self.warn("read", &err);
                None
            }
        }
    }

    fn warn(&mut self, what: &str, err: &std::io::Error) {
        if !self.warned {
            self.warned = true;
            let path = self.path.display();
            warn!(%path, %err, "the system monitor cannot {what} a file, so it leaves its metric out");
        }
    }
}

pub(crate) fn read_all(file: &File, buffer: &mut Vec<u8>) -> std::io::Result<usize> {
    let mut len = 0;
    loop {
        if len == buffer.len() {
            let grown = (buffer.len() * 2).max(FIRST_READ);
            buffer.resize(grown, 0);
        }
        match file.read_at(&mut buffer[len..], len as u64) {
            Ok(0) => return Ok(len),
            Ok(read) => len += read,
            Err(err) if err.kind() == ErrorKind::Interrupted => {}
            Err(err) => return Err(err),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Ticks {
    busy: u64,
    total: u64,
}

impl Ticks {
    fn share_since(self, old: Ticks) -> f32 {
        let busy = self.busy.saturating_sub(old.busy);
        let total = self.total.saturating_sub(old.total);
        if total == 0 {
            return 0.0;
        }
        (busy as f64 / total as f64).min(1.0) as f32
    }
}

fn cpu_lines(text: &[u8]) -> impl Iterator<Item = (&[u8], Ticks)> + Clone {
    lines(text).map_while(|line| {
        let mut words = words(line);
        let name = words.next().filter(|name| name.starts_with(b"cpu"))?;
        let mut fields = [0u64; CPU_FIELDS];
        for (field, word) in fields.iter_mut().zip(words) {
            *field = number(word)?;
        }
        let idle = fields[IDLE].saturating_add(fields[IOWAIT]);
        let total = fields
            .iter()
            .fold(0, |sum: u64, &field| sum.saturating_add(field));
        Some((
            name,
            Ticks {
                busy: total.saturating_sub(idle),
                total,
            },
        ))
    })
}

fn load(text: &[u8], cpus: u32) -> Option<Load> {
    let mut words = words(text);
    let mut average = || -> Option<f32> {
        let value: f32 = std::str::from_utf8(words.next()?).ok()?.parse().ok()?;
        (value.is_finite() && value >= 0.0).then_some(value)
    };
    let (one, five, fifteen) = (average()?, average()?, average()?);
    let mut tasks = words.next()?.split(|&byte| byte == b'/');
    let running = u32::try_from(number(tasks.next()?)?).ok()?;
    let threads = u32::try_from(number(tasks.next()?)?).ok()?;
    Some(Load {
        one,
        five,
        fifteen,
        running,
        threads,
        cpus,
    })
}

fn memory(text: &[u8]) -> Option<Memory> {
    let (mut total, mut available) = (None, None);
    let mut read = Memory::default();
    let (mut buffers, mut cached, mut reclaimable, mut swap_free) = (0, 0, 0, 0);
    for line in lines(text) {
        let Some(colon) = line.iter().position(|&byte| byte == b':') else {
            continue;
        };
        let (key, rest) = (&line[..colon], &line[colon + 1..]);
        let mut words = words(rest);
        let Some(value) = words.next().and_then(number) else {
            continue;
        };
        let bytes = match words.next() {
            Some(b"kB") => value.saturating_mul(KIB),
            _ => value,
        };
        match key {
            b"MemTotal" => total = Some(bytes),
            b"MemAvailable" => available = Some(bytes),
            b"MemFree" => read.free = bytes,
            b"Shmem" => read.shared = bytes,
            b"Buffers" => buffers = bytes,
            b"Cached" => cached = bytes,
            b"SReclaimable" => reclaimable = bytes,
            b"SwapTotal" => read.swap_total = bytes,
            b"SwapFree" => swap_free = bytes,
            _ => {}
        }
    }
    read.total = total?;
    read.available = available
        .filter(|&available| available != 0 && available <= read.total)
        .unwrap_or(read.free);
    read.used = read.total.saturating_sub(read.available);
    read.buff_cache = buffers.saturating_add(cached).saturating_add(reclaimable);
    read.swap_used = read.swap_total.saturating_sub(swap_free);
    Some(read)
}

fn interfaces(text: &[u8]) -> impl Iterator<Item = (&[u8], u64, u64)> + Clone {
    lines(text).filter_map(|line| {
        let colon = line.iter().position(|&byte| byte == b':')?;
        let name = line[..colon].trim_ascii();
        let mut fields = words(&line[colon + 1..]);
        let received = number(fields.next()?)?;
        let sent = number(fields.nth(7)?)?;
        Some((name, received, sent))
    })
}

fn disks(text: &[u8]) -> impl Iterator<Item = (&[u8], u64, u64)> + Clone {
    lines(text).filter_map(|line| {
        let mut words = words(line).skip(2);
        let name = words.next()?;
        let read = number(words.nth(2)?)?;
        let written = number(words.nth(3)?)?;
        Some((name, read, written))
    })
}

pub(crate) fn lines(text: &[u8]) -> impl Iterator<Item = &[u8]> + Clone {
    text.split(|&byte| byte == b'\n')
        .filter(|line| !line.is_empty())
}

pub(crate) fn words(text: &[u8]) -> impl Iterator<Item = &[u8]> + Clone {
    text.split(u8::is_ascii_whitespace)
        .filter(|word| !word.is_empty())
}

pub(crate) fn number(word: &[u8]) -> Option<u64> {
    if word.is_empty() {
        return None;
    }
    word.iter().try_fold(0u64, |value, &byte| {
        let digit = byte.checked_sub(b'0').filter(|&digit| digit < 10)?;
        value.checked_mul(10)?.checked_add(u64::from(digit))
    })
}

struct Device {
    name: Box<[u8]>,
    label: Option<Arc<str>>,
    counted: bool,
    counters: Option<(u64, u64)>,
    moved: Option<(u64, u64)>,
}

struct Devices {
    dir: PathBuf,
    list: Vec<Device>,
    last: Option<Instant>,
    seconds: Option<f64>,
}

impl Devices {
    fn new(dir: PathBuf) -> Self {
        Devices {
            dir,
            list: Vec::new(),
            last: None,
            seconds: None,
        }
    }

    fn forget(&mut self) {
        self.last = None;
        self.seconds = None;
        for device in &mut self.list {
            device.counters = None;
            device.moved = None;
        }
    }

    fn each(&mut self) -> impl Iterator<Item = (&Arc<str>, Option<(f64, f64)>)> {
        let seconds = self.seconds;
        let counted = self.list.iter_mut().filter(|device| device.counted);
        counted.map(move |device| {
            let rates = (device.moved.zip(seconds))
                .map(|((a, b), seconds)| (a as f64 / seconds, b as f64 / seconds));
            let Device { name, label, .. } = device;
            let label = label.get_or_insert_with(|| String::from_utf8_lossy(name).into());
            (&*label, rates)
        })
    }

    fn update<'t>(
        &mut self,
        entries: impl Iterator<Item = (&'t [u8], u64, u64)> + Clone,
        now: Instant,
    ) -> Option<(f64, f64)> {
        let names = entries.clone().map(|(name, _, _)| name);
        if !names.eq(self.list.iter().map(|device| &*device.name)) {
            self.rebuild(entries.clone());
        }
        let (mut first, mut second) = (0u64, 0u64);
        for (device, (_, a, b)) in self.list.iter_mut().zip(entries) {
            device.moved = (device.counters)
                .map(|(old_a, old_b)| (a.saturating_sub(old_a), b.saturating_sub(old_b)));
            if device.counted
                && let Some((moved_a, moved_b)) = device.moved
            {
                first = first.saturating_add(moved_a);
                second = second.saturating_add(moved_b);
            }
            device.counters = Some((a, b));
        }
        let last = self.last.replace(now);
        self.seconds = (last.and_then(|last| now.checked_duration_since(last)))
            .map(|elapsed| elapsed.as_secs_f64())
            .filter(|&seconds| seconds > 0.0);
        let seconds = self.seconds?;
        Some((first as f64 / seconds, second as f64 / seconds))
    }

    fn rebuild<'t>(&mut self, entries: impl Iterator<Item = (&'t [u8], u64, u64)>) {
        let mut old = std::mem::take(&mut self.list);
        for (name, _, _) in entries {
            let kept = old.iter().position(|device| &*device.name == name);
            let device = match kept {
                Some(index) => old.swap_remove(index),
                None => Device {
                    name: name.into(),
                    label: None,
                    counted: self
                        .dir
                        .join(OsStr::from_bytes(name))
                        .join("device")
                        .exists(),
                    counters: None,
                    moved: None,
                },
            };
            self.list.push(device);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{env, fs, time::Duration};

    use super::*;

    const STAT: &str = "cpu  100 10 50 800 20 5 5 10 40 4
cpu0 50 5 25 400 10 3 2 5 20 2
cpu1 50 5 25 400 10 2 3 5 20 2
intr 12345 0 0
ctxt 6789
";
    const LOADAVG: &str = "0.52 1.17 1.15 3/1998 223219\n";
    const MEMINFO: &str = "MemTotal:       16384000 kB
MemFree:         1000000 kB
MemAvailable:    4096000 kB
Buffers:          200000 kB
Cached:          3000000 kB
SwapCached:        50000 kB
Shmem:            400000 kB
SReclaimable:     300000 kB
SUnreclaim:       100000 kB
SwapTotal:       2048000 kB
SwapFree:        1024000 kB
";
    const NET_DEV: &str = "Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo:  900000    100    0    0    0     0          0         0   900000    100    0    0    0     0       0          0
  eth0: 1000000   1000    0    0    0     0          0         0   200000    500    0    0    0     0       0          0
docker0:  500000    10    0    0    0     0          0         0   500000     10    0    0    0     0       0          0
";
    const DISKSTATS: &str = "   7       0 loop0 10 0 800 5 0 0 0 0 0 5 5 0 0 0 0 0 0
 259       0 nvme0n1 100 0 2000 50 200 0 4000 80 0 120 130 0 0 0 0 0 0
 259       1 nvme0n1p1 90 0 1800 40 190 0 3800 70 0 110 110 0 0 0 0 0 0
 253       0 dm-0 90 0 1800 40 190 0 3800 70 0 110 110 0 0 0 0 0 0
";

    struct Tree {
        root: PathBuf,
    }

    impl Tree {
        fn new(case: &str) -> Self {
            let root = env::temp_dir().join(format!("rappel-sysmon-{}-{case}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            let tree = Tree { root };
            tree.write("proc/stat", STAT);
            tree.write("proc/loadavg", LOADAVG);
            tree.write("proc/meminfo", MEMINFO);
            tree.write("proc/net/dev", NET_DEV);
            tree.write("proc/diskstats", DISKSTATS);
            tree.write("sys/class/net/eth0/device", "");
            tree.write("sys/class/net/lo/mtu", "65536");
            tree.write("sys/class/net/docker0/mtu", "1500");
            tree.write("sys/block/nvme0n1/device", "");
            tree.write("sys/block/loop0/size", "0");
            tree.write("sys/block/dm-0/size", "0");
            tree
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn sampler(&self) -> LinuxSampler {
            LinuxSampler::new(&self.root.join("proc"), &self.root.join("sys"))
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn letters(size: usize) -> Vec<u8> {
        b"abcdefghijklmnopqrstuvwxyz"
            .iter()
            .cycle()
            .take(size)
            .copied()
            .collect()
    }

    fn per_core() -> Options {
        Options {
            per_core: true,
            ..Options::default()
        }
    }

    // Exercises the lines of /proc/stat that the sampler reads.
    // Simulates a machine with two cores whose counters include guest
    // time, which the kernel counts in user time as well.
    #[test]
    fn reads_the_busy_time_of_each_cpu() {
        // The total line comes first, then each core, and the lines
        // after them end the list.
        let lines: Vec<_> = cpu_lines(STAT.as_bytes()).collect();
        let names: Vec<&[u8]> = lines.iter().map(|(name, _)| *name).collect();
        let wanted: [&[u8]; 3] = [b"cpu", b"cpu0", b"cpu1"];
        assert_eq!(names, wanted);
        // Busy time sums the first eight fields without idle and iowait,
        // and leaves guest and guest_nice out.
        assert_eq!(
            lines[0].1,
            Ticks {
                busy: 180,
                total: 1000
            }
        );
        // A line of an older kernel, with fewer fields, still reads.
        let old: Vec<_> = cpu_lines(b"cpu 1 2 3 4\n").collect();
        assert_eq!(old[0].1, Ticks { busy: 6, total: 10 });
        // The share is the busy part of the time between two readings.
        let later = Ticks {
            busy: 280,
            total: 1400,
        };
        assert_eq!(later.share_since(lines[0].1), 0.25);
        // Counters that went back or stood still give no busy time.
        assert_eq!(lines[0].1.share_since(later), 0.0);
        assert_eq!(later.share_since(later), 0.0);
    }

    // Exercises the fields of /proc/meminfo that free(1) shows.
    // Simulates a machine with 16 GiB and swap in use, one with only
    // MemTotal and MemAvailable, one without MemTotal, a kernel before
    // 3.14 without MemAvailable, one with a MemAvailable of 0, and a
    // container whose MemAvailable is above MemTotal.
    #[test]
    fn reads_the_columns_of_free() {
        // Used memory is the total less what is available, in bytes.
        let read = memory(MEMINFO.as_bytes()).unwrap();
        assert_eq!(read.total, 16_384_000 * 1024);
        assert_eq!(read.available, 4_096_000 * 1024);
        assert_eq!(read.used, (16_384_000 - 4_096_000) * 1024);
        // Free and shared are their own lines.
        assert_eq!(read.free, 1_000_000 * 1024);
        assert_eq!(read.shared, 400_000 * 1024);
        // Buff/cache adds Buffers, Cached and SReclaimable, and leaves
        // SwapCached and SUnreclaim out.
        assert_eq!(read.buff_cache, (200_000 + 3_000_000 + 300_000) * 1024);
        assert_eq!(read.swap_total, 2_048_000 * 1024);
        assert_eq!(read.swap_used, 1_024_000 * 1024);
        // Without MemTotal there is no reading.
        assert_eq!(memory(b"MemFree: 50 kB\nMemAvailable: 40 kB\n"), None);
        // The lines that are missing count as zero.
        let bare = memory(b"MemTotal: 100 kB\nMemAvailable: 40 kB\n").unwrap();
        assert_eq!((bare.used, bare.free, bare.buff_cache), (60 * 1024, 0, 0));
        assert_eq!((bare.swap_total, bare.swap_used), (0, 0));
        // A MemAvailable that is missing, 0 or above MemTotal gives way to
        // MemFree, as free takes it.
        for line in ["", "MemAvailable: 0 kB\n", "MemAvailable: 200 kB\n"] {
            let text = format!("MemTotal: 100 kB\nMemFree: 30 kB\n{line}");
            let read = memory(text.as_bytes()).unwrap();
            assert_eq!(
                (read.available, read.used),
                (30 * 1024, 70 * 1024),
                "{line}"
            );
        }
    }

    // Exercises the buffer that the files are read into.
    // Simulates files around the size of the first read and over twice
    // as long, such as a /proc/stat with many interrupts, then a shorter
    // file read into the grown buffer.
    #[test]
    fn reads_files_longer_than_the_first_read() {
        // Each size reads whole into an empty buffer, which grows as
        // needed.
        let tree = Tree::new("long");
        let path = tree.root.join("proc/stat");
        let mut source = Source::new(path.clone());
        let mut buffer = Vec::new();
        for size in [FIRST_READ - 1, FIRST_READ, FIRST_READ + 1, 9000] {
            fs::write(&path, letters(size)).unwrap();
            buffer.clear();
            assert_eq!(source.read(&mut buffer).unwrap(), letters(size), "{size}");
        }
        // A shorter file gives its own bytes alone, though the buffer
        // still holds the end of the longer one.
        fs::write(&path, STAT).unwrap();
        assert_eq!(source.read(&mut buffer).unwrap(), STAT.as_bytes());
        assert_eq!(buffer[STAT.len()], letters(9000)[STAT.len()]);
    }

    // Exercises the lines of /proc/net/dev and /proc/diskstats.
    // Simulates the headers of /proc/net/dev, a name that runs into its
    // first number as on older kernels, and the partitions and virtual
    // devices of /proc/diskstats.
    #[test]
    fn reads_the_counters_of_each_device() {
        // The headers are skipped, and bytes sent are the ninth number.
        let found: Vec<_> = interfaces(NET_DEV.as_bytes()).collect();
        assert_eq!(found.len(), 3);
        assert_eq!(found[1], (&b"eth0"[..], 1_000_000, 200_000));
        // A name joined to its first number still reads.
        let joined: Vec<_> = interfaces(b"eth1:123 0 0 0 0 0 0 0 456 0\n").collect();
        assert_eq!(joined, [(&b"eth1"[..], 123, 456)]);
        // Sectors read and written are the third and seventh fields.
        let found: Vec<_> = disks(DISKSTATS.as_bytes()).collect();
        assert_eq!(found.len(), 4);
        assert_eq!(found[1], (&b"nvme0n1"[..], 2000, 4000));
        // Lines that are not numbers are left out.
        assert_eq!(interfaces(b"eth0: x 0 0 0 0 0 0 0 1\n").count(), 0);
        assert_eq!(disks(b"8 0 sda 1 2\n").count(), 0);
        assert_eq!(number(b"18446744073709551616"), None);
    }

    // Exercises the sampler over files laid out as /proc and /sys.
    // Simulates two samples two seconds apart on a machine with a
    // physical interface next to loopback and a bridge, and a physical
    // disk next to its partition, a loop device and device-mapper.
    #[test]
    fn samples_rates_of_physical_devices() {
        // The first sample has memory, but no share and no rates yet.
        let tree = Tree::new("rates");
        let mut sampler = tree.sampler();
        let mut reading = Reading::default();
        let start = Instant::now();
        sampler.read(&per_core(), start, &mut reading);
        assert_eq!(reading.cpu, None);
        assert!(reading.cores.is_empty());
        assert_eq!(
            reading.memory.unwrap().used,
            (16_384_000 - 4_096_000) * 1024
        );
        assert_eq!((reading.network, reading.disk), (None, None));
        // Every counter moves, on every device.
        tree.write(
            "proc/stat",
            "cpu  200 10 50 1600 20 5 5 10 40 4\n\
             cpu0 150 5 25 400 10 3 2 5 20 2\n\
             cpu1 50 5 25 1200 10 2 3 5 20 2\n",
        );
        tree.write(
            "proc/net/dev",
            &NET_DEV
                .replace("900000", "999999")
                .replace("1000000", "3000000")
                .replace("200000", "1200000")
                .replace("500000", "900000"),
        );
        tree.write(
            "proc/diskstats",
            &DISKSTATS
                .replace("2000 50 200 0 4000", "6000 50 200 0 5000")
                .replace("1800", "1900")
                .replace("800", "900"),
        );
        // The second sample has shares and rates of the physical devices.
        sampler.read(&per_core(), start + Duration::from_secs(2), &mut reading);
        assert_eq!(reading.cpu, Some(100.0 / 900.0));
        assert_eq!(reading.cores, [1.0, 0.0]);
        let network = reading.network.unwrap();
        assert_eq!((network.received, network.sent), (1_000_000.0, 500_000.0));
        // Each physical interface has its own rates, and the others are
        // left out of the list too.
        let eth0 = Interface {
            name: "eth0".into(),
            traffic: Some(network),
        };
        assert_eq!(reading.interfaces, [eth0]);
        let disk = reading.disk.unwrap();
        assert_eq!((disk.read, disk.written), (2000.0 * 512.0, 500.0 * 512.0));
        // After a reset the next sample has no share and no rates again.
        sampler.reset();
        sampler.read(&per_core(), start + Duration::from_secs(3), &mut reading);
        assert_eq!(reading.cpu, None);
        assert_eq!((reading.network, reading.disk), (None, None));
        assert_eq!(reading.interfaces[0].traffic, None);
    }

    // Exercises the sampler when the devices change between samples.
    // Simulates a USB interface plugged in with a large counter, and a
    // counter that went back after an interface was removed and added.
    #[test]
    fn counts_only_what_moved_since_the_last_sample() {
        // Take a first sample.
        let tree = Tree::new("devices");
        let mut sampler = tree.sampler();
        let mut reading = Reading::default();
        let start = Instant::now();
        sampler.read(&Options::default(), start, &mut reading);
        // A new physical interface appears with traffic already counted,
        // and eth0 starts over from a smaller counter.
        tree.write("sys/class/net/usb0/device", "");
        tree.write(
            "proc/net/dev",
            &format!("{NET_DEV}  usb0: 77777777 1 0 0 0 0 0 0 88888888 1 0 0 0 0 0 0\n")
                .replace("1000000   1000", "10   1000"),
        );
        sampler.read(
            &Options::default(),
            start + Duration::from_secs(1),
            &mut reading,
        );
        // Neither the new counter nor the one that went back counts, and
        // the new interface has no rates of its own yet.
        let network = reading.network.unwrap();
        assert_eq!((network.received, network.sent), (0.0, 0.0));
        let usb0 = reading
            .interfaces
            .iter()
            .find(|found| &*found.name == "usb0");
        assert_eq!(usb0.unwrap().traffic, None);
        // The next sample counts what moved on both.
        tree.write(
            "proc/net/dev",
            &format!("{NET_DEV}  usb0: 77777787 1 0 0 0 0 0 0 88888898 1 0 0 0 0 0 0\n")
                .replace("1000000   1000", "30   1000"),
        );
        sampler.read(
            &Options::default(),
            start + Duration::from_secs(2),
            &mut reading,
        );
        let network = reading.network.unwrap();
        assert_eq!((network.received, network.sent), (30.0, 10.0));
        // The list gives each interface its own rates.
        let rates: Vec<_> = (reading.interfaces.iter())
            .map(|interface| (&*interface.name, interface.traffic))
            .collect();
        let traffic = |received, sent| Some(Traffic { received, sent });
        assert_eq!(
            rates,
            [("eth0", traffic(20.0, 0.0)), ("usb0", traffic(10.0, 10.0))]
        );
    }

    // Exercises the scan of programs through the sampler.
    // Simulates a process scanned twice, then the sampler reset, as when
    // sampling starts again after a pause, and the programs forgotten.
    #[test]
    fn scans_the_programs_until_a_reset() {
        let tree = Tree::new("programs");
        tree.write(
            "proc/10/stat",
            "10 (bash) S 1 1 1 0 -1 0 0 0 0 0 100 0 0 0 20 0 1 0 5 1000 1 0\n",
        );
        let mut sampler = tree.sampler();
        let mut programs = Vec::new();
        let start = Instant::now();
        let mut scan = |sampler: &mut LinuxSampler, second: u64| {
            sampler.read_programs(start + Duration::from_secs(second), &mut programs);
            programs
                .iter()
                .map(|program| program.cpu)
                .collect::<Vec<_>>()
        };
        // The second scan gives the share of the process.
        assert_eq!(scan(&mut sampler, 0), [None]);
        assert_eq!(scan(&mut sampler, 1), [Some(0.0)]);
        // A reset forgets the processes, so the next scan has no share.
        sampler.reset();
        assert_eq!(scan(&mut sampler, 2), [None]);
        assert_eq!(scan(&mut sampler, 3), [Some(0.0)]);
        // So does forgetting the programs alone.
        sampler.forget_programs();
        assert_eq!(scan(&mut sampler, 4), [None]);
    }

    // Exercises the metrics that the options leave out.
    // Simulates a panel that shows memory alone, and the cores turned off.
    #[test]
    fn reads_only_the_metrics_shown() {
        // Two samples of memory alone give no other metric.
        let tree = Tree::new("shown");
        let mut sampler = tree.sampler();
        let mut reading = Reading::default();
        let memory_only = Options {
            cards: vec![Card::Memory],
            ..Options::default()
        };
        let start = Instant::now();
        for second in 0..2 {
            let now = start + Duration::from_secs(second);
            sampler.read(&memory_only, now, &mut reading);
        }
        assert!(reading.memory.is_some());
        assert_eq!((reading.cpu, reading.load), (None, None));
        assert_eq!((reading.network, reading.disk), (None, None));
        assert!(reading.interfaces.is_empty());
        // Without the cores only the total share is read.
        let options = Options::default();
        sampler.read(&options, start + Duration::from_secs(2), &mut reading);
        sampler.read(&options, start + Duration::from_secs(3), &mut reading);
        assert_eq!(reading.cpu, Some(0.0));
        assert!(reading.cores.is_empty());
    }

    // Exercises the load average and the count of CPUs that it shares.
    // Simulates /proc/loadavg of a machine with two CPUs, then a file that
    // is cut short, and one that goes missing.
    #[test]
    fn reads_the_load_average() {
        // A sample reads the three loads, the threads and the CPUs, with
        // or without the cores.
        let tree = Tree::new("load");
        let mut sampler = tree.sampler();
        let mut reading = Reading::default();
        let start = Instant::now();
        let load = Load {
            one: 0.52,
            five: 1.17,
            fifteen: 1.15,
            running: 3,
            threads: 1998,
            cpus: 2,
        };
        sampler.read(&Options::default(), start, &mut reading);
        assert_eq!(reading.load, Some(load));
        sampler.read(&per_core(), start + Duration::from_secs(1), &mut reading);
        assert_eq!(reading.load, Some(load));
        // A file without the count of threads gives no load.
        tree.write("proc/loadavg", "0.52 1.17 1.15\n");
        sampler.read(&per_core(), start + Duration::from_secs(2), &mut reading);
        assert_eq!(reading.load, None);
        // A load that is not a number gives none either.
        tree.write("proc/loadavg", "0.52 nan 1.15 3/1998 223219\n");
        sampler.read(&per_core(), start + Duration::from_secs(3), &mut reading);
        assert_eq!(reading.load, None);
        // A CPU card without /proc/stat leaves the load out, since it has
        // no CPUs to share it.
        tree.write("proc/loadavg", LOADAVG);
        let mut sampler = tree.sampler();
        fs::remove_file(tree.root.join("proc/stat")).unwrap();
        sampler.read(&per_core(), start, &mut reading);
        assert_eq!(reading.load, None);
    }

    // Exercises a sampler whose files are missing.
    // Simulates a system without /proc/diskstats and without /proc/net,
    // whose files show up later.
    #[test]
    fn leaves_out_the_metrics_it_cannot_read() {
        // Remove two of the files before the first sample.
        let tree = Tree::new("missing");
        fs::remove_file(tree.root.join("proc/diskstats")).unwrap();
        fs::remove_dir_all(tree.root.join("proc/net")).unwrap();
        let mut sampler = tree.sampler();
        let mut reading = Reading::default();
        let start = Instant::now();
        // Two samples read the other metrics and leave these out.
        for second in 0..2 {
            let now = start + Duration::from_secs(second);
            sampler.read(&Options::default(), now, &mut reading);
        }
        assert!(reading.cpu.is_some());
        assert!(reading.memory.is_some());
        assert_eq!((reading.network, reading.disk), (None, None));
        // Once the files show up, two more samples read them too.
        tree.write("proc/diskstats", DISKSTATS);
        tree.write("proc/net/dev", NET_DEV);
        for second in 2..4 {
            let now = start + Duration::from_secs(second);
            sampler.read(&Options::default(), now, &mut reading);
        }
        assert!(reading.network.is_some());
        assert!(reading.disk.is_some());
    }

    // Exercises the sampler on the files of the running system.
    // Simulates rappel sampling the machine that runs the tests.
    #[test]
    fn reads_the_files_of_this_system() {
        // Two samples of the system give a share and memory.
        let mut sampler = LinuxSampler::system();
        let mut reading = Reading::default();
        let start = Instant::now();
        sampler.read(&per_core(), start, &mut reading);
        sampler.read(&per_core(), start + Duration::from_secs(1), &mut reading);
        let share = reading.cpu.unwrap();
        assert!((0.0..=1.0).contains(&share), "{share}");
        assert!(!reading.cores.is_empty());
        let load = reading.load.unwrap();
        assert_eq!(load.cpus as usize, reading.cores.len());
        assert!(load.running <= load.threads, "{load:?}");
        let memory = reading.memory.unwrap();
        assert!(memory.used <= memory.total, "{memory:?}");
        assert!(memory.swap_used <= memory.swap_total, "{memory:?}");
    }
}
