use std::{
    collections::HashMap,
    ffi::OsStr,
    fs::{self, File},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use tracing::warn;

use crate::{
    Io, Program,
    linux::{lines, number, read_all, words},
};

const KERNEL_THREAD: u64 = 0x0020_0000;
const AT_PAGESZ: usize = 6;
const FLAGS: usize = 6;
const UTIME: usize = 11;
const STIME: usize = 12;
const START: usize = 19;
const RSS: usize = 21;
const LIST: usize = 0;
const PAGE: usize = 1;

struct Process {
    start: u64,
    ticks: u64,
    io: Option<(u64, u64)>,
    name: Arc<str>,
    seen: u32,
}

struct Stat<'t> {
    comm: &'t [u8],
    flags: u64,
    ticks: u64,
    start: u64,
    pages: u64,
}

pub(crate) struct Programs {
    proc: PathBuf,
    page: Option<u64>,
    path: PathBuf,
    buffer: Vec<u8>,
    total: Option<u64>,
    last: Option<Instant>,
    processes: HashMap<u32, Process>,
    kernel: HashMap<u32, u32>,
    groups: HashMap<Arc<str>, usize>,
    scan: u32,
    warned: [bool; 2],
}

impl Programs {
    pub(crate) fn new(proc: &Path) -> Self {
        Programs {
            proc: proc.to_path_buf(),
            page: None,
            path: PathBuf::new(),
            buffer: Vec::new(),
            total: None,
            last: None,
            processes: HashMap::new(),
            kernel: HashMap::new(),
            groups: HashMap::new(),
            scan: 0,
            warned: [false; 2],
        }
    }

    pub(crate) fn forget(&mut self) {
        self.total = None;
        self.last = None;
        self.processes.clear();
        self.kernel.clear();
    }

    pub(crate) fn read(&mut self, now: Instant, total: Option<u64>, programs: &mut Vec<Program>) {
        programs.clear();
        self.groups.clear();
        if self.page.is_none() {
            self.page = self.page_size();
        }
        let span = total
            .zip(self.total)
            .map(|(new, old)| new.saturating_sub(old));
        let seconds = (self.last).map(|last| now.saturating_duration_since(last).as_secs_f64());
        let entries = match fs::read_dir(&self.proc) {
            Ok(entries) => entries,
            Err(err) => {
                self.warn(LIST, &self.proc.clone(), &err);
                self.forget();
                return;
            }
        };
        self.scan = self.scan.wrapping_add(1);
        for entry in entries.flatten() {
            let name = entry.file_name();
            if let Some(pid) = pid(&name) {
                self.read_process(pid, &name, (span, seconds), programs);
            }
        }
        for program in programs.iter_mut() {
            if let Some(cpu) = &mut program.cpu {
                *cpu = cpu.min(1.0);
            }
        }
        let scan = self.scan;
        self.processes.retain(|_, process| process.seen == scan);
        self.kernel.retain(|_, seen| *seen == scan);
        self.total = total;
        self.last = Some(now);
    }

    fn read_process(
        &mut self,
        pid: u32,
        dir: &OsStr,
        (span, seconds): (Option<u64>, Option<f64>),
        programs: &mut Vec<Program>,
    ) {
        if let Some(seen) = self.kernel.get_mut(&pid) {
            *seen = self.scan;
            return;
        }
        let Some(len) = self.read_file(dir, "stat") else {
            return;
        };
        let Some(stat) = stat(&self.buffer[..len]) else {
            return;
        };
        if stat.flags & KERNEL_THREAD != 0 {
            self.kernel.insert(pid, self.scan);
            return;
        }
        let (ticks, start) = (stat.ticks, stat.start);
        let memory = stat.pages.saturating_mul(self.page.unwrap_or(0));
        let old = (self.processes.remove(&pid)).filter(|process| process.start == start);
        let name = match &old {
            Some(old) if old.name.as_bytes() == stat.comm => old.name.clone(),
            _ => String::from_utf8_lossy(stat.comm).into(),
        };
        let readable = old.as_ref().is_none_or(|old| old.io.is_some());
        let io = if readable {
            (self.read_file(dir, "io")).and_then(|len| io(&self.buffer[..len]))
        } else {
            None
        };
        let cpu = span.map(|span| {
            let used = old
                .as_ref()
                .map_or(ticks, |old| ticks.saturating_sub(old.ticks));
            if span == 0 {
                0.0
            } else {
                (used as f64 / span as f64) as f32
            }
        });
        let disk = (old.as_ref())
            .map_or(Some((0, 0)), |old| old.io)
            .zip(io)
            .zip(seconds.filter(|&seconds| seconds > 0.0))
            .map(|(((read, written), (now_read, now_written)), seconds)| Io {
                read: now_read.saturating_sub(read) as f64 / seconds,
                written: now_written.saturating_sub(written) as f64 / seconds,
            });
        let index = *self.groups.entry(name.clone()).or_insert_with(|| {
            programs.push(Program {
                name: name.clone(),
                processes: 0,
                cpu: span.map(|_| 0.0),
                memory: 0,
                disk: None,
            });
            programs.len() - 1
        });
        let program = &mut programs[index];
        program.processes += 1;
        program.memory = program.memory.saturating_add(memory);
        if let (Some(sum), Some(cpu)) = (&mut program.cpu, cpu) {
            *sum += cpu;
        }
        if let Some(disk) = disk {
            let sum = program.disk.get_or_insert_default();
            sum.read += disk.read;
            sum.written += disk.written;
        }
        let process = Process {
            start,
            ticks,
            io,
            name,
            seen: self.scan,
        };
        self.processes.insert(pid, process);
    }

    fn read_file(&mut self, dir: &OsStr, file: &str) -> Option<usize> {
        self.path.clone_from(&self.proc);
        self.path.push(dir);
        self.path.push(file);
        let opened = File::open(&self.path).ok()?;
        read_all(&opened, &mut self.buffer).ok()
    }

    fn page_size(&mut self) -> Option<u64> {
        let path = self.proc.join("self/auxv");
        let text = match fs::read(&path) {
            Ok(text) => text,
            Err(err) => {
                self.warn(PAGE, &path, &err);
                return None;
            }
        };
        let size = size_of::<usize>();
        let word = |bytes: &[u8]| bytes.try_into().ok().map(usize::from_ne_bytes);
        text.chunks_exact(2 * size)
            .filter_map(|pair| Some((word(&pair[..size])?, word(&pair[size..])?)))
            .find(|&(key, _)| key == AT_PAGESZ)
            .map(|(_, value)| value as u64)
    }

    fn warn(&mut self, file: usize, path: &Path, err: &std::io::Error) {
        if !self.warned[file] {
            self.warned[file] = true;
            let path = path.display();
            warn!(%path, %err, "the system monitor cannot read a file, so it leaves out what it holds about programs");
        }
    }
}

fn pid(name: &OsStr) -> Option<u32> {
    u32::try_from(number(name.as_bytes())?).ok()
}

fn stat(text: &[u8]) -> Option<Stat<'_>> {
    let open = text.iter().position(|&byte| byte == b'(')?;
    let close = text.iter().rposition(|&byte| byte == b')')?;
    let comm = text.get(open + 1..close)?;
    let mut fields = [None; RSS + 1];
    for (field, word) in fields.iter_mut().zip(words(&text[close + 1..])) {
        *field = number(word);
    }
    let field = |index: usize| fields[index];
    Some(Stat {
        comm,
        flags: field(FLAGS)?,
        ticks: field(UTIME)?.saturating_add(field(STIME)?),
        start: field(START)?,
        pages: field(RSS)?,
    })
}

fn io(text: &[u8]) -> Option<(u64, u64)> {
    let (mut read, mut written) = (None, None);
    for line in lines(text) {
        let mut words = words(line);
        match words.next() {
            Some(b"read_bytes:") => read = words.next().and_then(number),
            Some(b"write_bytes:") => written = words.next().and_then(number),
            _ => {}
        }
    }
    read.zip(written)
}

#[cfg(test)]
mod tests {
    use std::{env, time::Duration};

    use super::*;
    use crate::{LinuxSampler, Sampler};

    const PAGE: u64 = 4096;
    const KERNEL: u64 = 0x0020_8040;

    struct Tree {
        root: PathBuf,
    }

    impl Tree {
        fn new(case: &str) -> Self {
            let name = format!("rappel-sysmon-programs-{}-{case}", std::process::id());
            let root = env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&root);
            let tree = Tree { root };
            let auxv: Vec<u8> = [AT_PAGESZ, PAGE as usize, 0, 0]
                .iter()
                .flat_map(|word| word.to_ne_bytes())
                .collect();
            tree.write("self/auxv", &auxv);
            tree
        }

        fn write(&self, path: &str, bytes: &[u8]) {
            let path = self.root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }

        fn process(
            &self,
            pid: u32,
            comm: &str,
            flags: u64,
            (ticks, start, pages): (u64, u64, u64),
        ) {
            let stat = format!(
                "{pid} ({comm}) S 1 1 1 0 -1 {flags} 0 0 0 0 {ticks} 0 0 0 20 0 1 0 {start} 1000 {pages} 0\n"
            );
            self.write(&format!("{pid}/stat"), stat.as_bytes());
        }

        fn io(&self, pid: u32, read: u64, written: u64) {
            let io = format!(
                "rchar: 1\nwchar: 1\nsyscr: 1\nsyscw: 1\nread_bytes: {read}\nwrite_bytes: {written}\ncancelled_write_bytes: 0\n"
            );
            self.write(&format!("{pid}/io"), io.as_bytes());
        }

        fn programs(&self) -> Programs {
            Programs::new(&self.root)
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn find<'p>(programs: &'p [Program], name: &str) -> Option<&'p Program> {
        programs.iter().find(|program| &*program.name == name)
    }

    // Exercises the grouping of processes by program and their shares.
    // Simulates two shell processes, one with readable I/O counters, a
    // program whose name holds a parenthesis, and a kernel thread, read
    // twice 2 s apart while the CPUs ran 1000 ticks.
    #[test]
    fn groups_the_processes_of_each_program() {
        let tree = Tree::new("groups");
        tree.process(10, "bash", 0, (100, 5, 10));
        tree.process(11, "bash", 0, (40, 6, 20));
        tree.process(12, "a) b", 0, (0, 7, 1));
        tree.process(2, "kthreadd", KERNEL, (900, 1, 0));
        tree.io(10, 1000, 0);
        let mut programs = tree.programs();
        let mut read = Vec::new();
        let start = Instant::now();
        // The first scan gives memory and processes, but no CPU or disk,
        // and leaves the kernel thread out.
        programs.read(start, Some(1000), &mut read);
        assert_eq!(read.len(), 2);
        let bash = find(&read, "bash").unwrap();
        assert_eq!((bash.processes, bash.memory), (2, 30 * PAGE));
        assert_eq!((bash.cpu, bash.disk), (None, None));
        assert_eq!(find(&read, "a) b").unwrap().memory, PAGE);
        // The second scan shares the ticks of each program among those of
        // all CPUs, and gives the disk rates of the readable counters.
        tree.process(10, "bash", 0, (200, 5, 10));
        tree.process(11, "bash", 0, (90, 6, 20));
        tree.io(10, 5096, 2048);
        programs.read(start + Duration::from_secs(2), Some(2000), &mut read);
        let bash = find(&read, "bash").unwrap();
        assert_eq!(bash.cpu, Some(0.15));
        let disk = bash.disk.unwrap();
        assert_eq!((disk.read, disk.written), (2048.0, 1024.0));
        let other = find(&read, "a) b").unwrap();
        assert_eq!((other.cpu, other.disk), (Some(0.0), None));
    }

    // Exercises the names of programs.
    // Simulates a daemon whose name the kernel cut at 15 bytes, and a
    // process that renames itself between two scans.
    #[test]
    fn names_a_program_after_its_command_name() {
        let tree = Tree::new("names");
        tree.process(10, "gnome-shell-cal", 0, (0, 1, 1));
        tree.process(11, "firefox", 0, (0, 1, 1));
        let mut programs = tree.programs();
        let mut read = Vec::new();
        let start = Instant::now();
        // A program takes the command name as the kernel keeps it.
        programs.read(start, Some(1000), &mut read);
        let mut names: Vec<_> = read.iter().map(|program| &*program.name).collect();
        names.sort_unstable();
        assert_eq!(names, ["firefox", "gnome-shell-cal"]);
        // A process that renamed itself moves to its new name.
        tree.process(11, "Isolated Web Co", 0, (0, 1, 1));
        programs.read(start + Duration::from_secs(1), Some(1000), &mut read);
        assert!(find(&read, "Isolated Web Co").is_some());
        assert!(find(&read, "firefox").is_none());
    }

    // Exercises the share of a program that the counters overstate.
    // Simulates the ticks of a process that grew more than those of all
    // CPUs between two scans, as when /proc/stat is read before it.
    #[test]
    fn keeps_the_share_of_a_program_at_most_one() {
        let tree = Tree::new("share");
        tree.process(10, "make", 0, (100, 5, 1));
        tree.process(11, "make", 0, (100, 6, 1));
        let mut programs = tree.programs();
        let mut read = Vec::new();
        let start = Instant::now();
        programs.read(start, Some(1000), &mut read);
        // The two processes sum to 1.2 of the 1000 ticks of all CPUs, and
        // the program keeps 1.
        tree.process(10, "make", 0, (700, 5, 1));
        tree.process(11, "make", 0, (700, 6, 1));
        programs.read(start + Duration::from_secs(1), Some(2000), &mut read);
        assert_eq!(find(&read, "make").unwrap().cpu, Some(1.0));
    }

    // Exercises the kernel threads that a scan leaves out.
    // Simulates a kernel thread kept over two scans, its pid gone, then
    // taken by a user process, and a pid whose stat cannot be read.
    #[test]
    fn skips_the_kernel_threads_while_they_run() {
        let tree = Tree::new("kernel");
        tree.process(2, "kthreadd", KERNEL, (900, 1, 0));
        tree.write("3/status", b"");
        let mut programs = tree.programs();
        let mut read = Vec::new();
        let start = Instant::now();
        // The kernel thread and the pid without stat are left out.
        programs.read(start, Some(1000), &mut read);
        assert!(read.is_empty());
        // While the pid stays listed, its stat is not read again, so a
        // user process written in its place stays out.
        tree.process(2, "bash", 0, (0, 9, 1));
        programs.read(start + Duration::from_secs(1), Some(1000), &mut read);
        assert!(read.is_empty());
        // Once the pid is gone for a scan, a process that takes it shows.
        fs::remove_dir_all(tree.root.join("2")).unwrap();
        programs.read(start + Duration::from_secs(2), Some(1000), &mut read);
        tree.process(2, "bash", 0, (0, 9, 1));
        programs.read(start + Duration::from_secs(3), Some(1000), &mut read);
        assert_eq!(find(&read, "bash").unwrap().processes, 1);
    }

    // Exercises processes that end, and pids that a new process takes.
    // Simulates a pid whose start time changes between two scans, a
    // process that ends, and a scan after the programs were forgotten.
    #[test]
    fn starts_over_a_process_with_a_new_start() {
        let tree = Tree::new("starts");
        tree.process(10, "bash", 0, (100, 5, 1));
        tree.process(11, "make", 0, (100, 5, 1));
        let mut programs = tree.programs();
        let mut read = Vec::new();
        let start = Instant::now();
        programs.read(start, Some(1000), &mut read);
        // A new process on pid 10 counts all its own ticks and none of
        // the old one, and the ended one is gone.
        tree.process(10, "bash", 0, (500, 9, 1));
        fs::remove_dir_all(tree.root.join("11")).unwrap();
        programs.read(start + Duration::from_secs(1), Some(2000), &mut read);
        assert_eq!(read.len(), 1);
        assert_eq!(find(&read, "bash").unwrap().cpu, Some(0.5));
        // After forgetting, the next scan has no share again.
        programs.forget();
        programs.read(start + Duration::from_secs(2), Some(2000), &mut read);
        assert_eq!(find(&read, "bash").unwrap().cpu, None);
    }

    // Exercises a process that starts between two scans, as a compiler
    // does in a build.
    // Simulates a shell, then a compiler that starts after the first scan
    // and has run 300 ticks and read 4 KiB by the second, 2 s later,
    // while the CPUs ran 1000 ticks.
    #[test]
    fn counts_a_new_process_from_its_start() {
        let tree = Tree::new("new");
        tree.process(10, "bash", 0, (100, 5, 1));
        let mut programs = tree.programs();
        let mut read = Vec::new();
        let start = Instant::now();
        programs.read(start, Some(1000), &mut read);
        // The compiler counts all its ticks and bytes, since it spent
        // them all after the first scan.
        tree.process(10, "bash", 0, (150, 5, 1));
        tree.process(20, "rustc", 0, (300, 50, 1));
        tree.io(20, 4096, 2048);
        programs.read(start + Duration::from_secs(2), Some(2000), &mut read);
        assert_eq!(find(&read, "bash").unwrap().cpu, Some(0.05));
        let rustc = find(&read, "rustc").unwrap();
        assert_eq!(rustc.cpu, Some(0.3));
        let disk = rustc.disk.unwrap();
        assert_eq!((disk.read, disk.written), (2048.0, 1024.0));
    }

    // Exercises the scan of the running system.
    // Simulates two scans of /proc, which hold at least this test.
    #[test]
    fn reads_the_programs_of_this_system() {
        // Scan twice, so that the second scan has shares.
        let mut sampler = LinuxSampler::system();
        let mut read = Vec::new();
        let start = Instant::now();
        sampler.read_programs(start, &mut read);
        sampler.read_programs(start + Duration::from_millis(10), &mut read);
        // Every program has a process and a share, and some use memory.
        assert!(!read.is_empty());
        assert!(
            read.iter()
                .all(|program| program.processes > 0 && program.cpu.is_some())
        );
        assert!(read.iter().any(|program| program.memory > 0));
    }
}
