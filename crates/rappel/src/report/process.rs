use std::{
    collections::BTreeMap,
    fmt::Write,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use rustix::process::getuid;

const PROGRAM: &str = "rappel";
const COMMAND: &str = "run";
const REPLACED: &str = " (deleted)";
const SAMPLE: Duration = Duration::from_secs(1);
const STATE: usize = 0;
const USER_TIME: usize = 11;
const SYSTEM_TIME: usize = 12;
const STATUS: [&str; 5] = [
    "State",
    "VmRSS",
    "VmSwap",
    "Threads",
    "voluntary_ctxt_switches",
];
const MEMORY: [&str; 4] = ["MemTotal", "MemAvailable", "SwapTotal", "SwapFree"];
const LOAD: [&str; 5] = [
    "uptime",
    "loadavg",
    "pressure/cpu",
    "pressure/memory",
    "pressure/io",
];
const DEVICES: [&str; 2] = ["/dev/dri/", "/dev/nvidia"];
const VARIABLES: [&str; 29] = [
    "COLORTERM",
    "DESKTOP_SESSION",
    "DISPLAY",
    "DRI_PRIME",
    "GTK_IM_MODULE",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "MESA_VK_DEVICE_SELECT",
    "QT_IM_MODULE",
    "RAPPEL_LOG",
    "RAPPEL_RASTER",
    "RUST_BACKTRACE",
    "SHELL",
    "TERM",
    "VK_DRIVER_FILES",
    "VK_ICD_FILENAMES",
    "VK_INSTANCE_LAYERS",
    "VK_LOADER_DRIVERS_DISABLE",
    "VK_LOADER_DRIVERS_SELECT",
    "WAYLAND_DISPLAY",
    "XCURSOR_SIZE",
    "XCURSOR_THEME",
    "XDG_CURRENT_DESKTOP",
    "XDG_SESSION_DESKTOP",
    "XDG_SESSION_TYPE",
    "XMODIFIERS",
    "__GLX_VENDOR_LIBRARY_NAME",
    "__NV_PRIME_RENDER_OFFLOAD",
];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Running {
    pub count: usize,
    pub replaced: bool,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Thread {
    name: String,
    state: String,
    ticks: u64,
    wait: String,
}

pub fn running(samples: bool) -> Running {
    let proc = Path::new("/proc");
    let found = find(proc);
    let before: Vec<_> = found.iter().map(|dir| threads(dir)).collect();
    if samples && !found.is_empty() {
        thread::sleep(SAMPLE);
    }
    let mut running = Running {
        count: found.len(),
        ..Running::default()
    };
    for (dir, before) in found.iter().zip(&before) {
        running.replaced |= program(dir).ends_with(REPLACED);
        running.text += &describe(dir, before, &threads(dir));
    }
    if found.is_empty() {
        running.text += "no rappel runs\n";
    }
    running
}

pub fn load() -> String {
    load_of(Path::new("/proc"))
}

pub fn environment(variables: impl Iterator<Item = (String, String)>) -> String {
    let mut lines: Vec<String> = variables
        .filter(|(name, _)| VARIABLES.contains(&name.as_str()))
        .map(|(name, value)| format!("{name}={value}\n"))
        .collect();
    lines.sort();
    lines.concat()
}

pub fn heading(title: &str) -> String {
    format!("\n== {title}\n")
}

fn find(proc: &Path) -> Vec<PathBuf> {
    let user = getuid().as_raw();
    let mut found: Vec<PathBuf> = fs::read_dir(proc)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|dir| fs::metadata(dir).is_ok_and(|meta| meta.uid() == user))
        .filter(|dir| {
            let arguments = list(dir, "cmdline");
            let program = arguments.first().map(Path::new).and_then(Path::file_name);
            program.is_some_and(|name| name == PROGRAM)
                && arguments.get(1).is_some_and(|command| command == COMMAND)
        })
        .collect();
    found.sort();
    found
}

fn describe(dir: &Path, before: &BTreeMap<u32, Thread>, after: &BTreeMap<u32, Thread>) -> String {
    let pid = dir.file_name().unwrap_or_default().to_string_lossy();
    let mut text = format!("{}\n", list(dir, "cmdline").join(" "));
    let _ = writeln!(text, "pid: {pid}\nfile: {}", program(dir));
    text += &fields(&read(dir, "status"), &STATUS);
    for (device, count) in devices(dir) {
        let _ = writeln!(text, "open: {device}, {count} times");
    }
    text += &heading(&format!("environment of {pid}"));
    text += &environment(list(dir, "environ").iter().filter_map(|variable| {
        let (name, value) = variable.split_once('=')?;
        Some((name.to_owned(), value.to_owned()))
    }));
    text += &heading(&format!("threads of {pid}, with their CPU time in 1 s"));
    for (id, thread) in after {
        let ticks = before.get(id).map_or(0, |before| before.ticks);
        let used = thread.ticks.saturating_sub(ticks);
        let _ = writeln!(
            text,
            "{id:>8} {:<16} {} {used:>4} % {}",
            thread.name, thread.state, thread.wait
        );
    }
    text
}

fn load_of(proc: &Path) -> String {
    let mut text = heading("load of the computer");
    for name in LOAD {
        for line in read(proc, name).lines() {
            let _ = writeln!(text, "{name}: {line}");
        }
    }
    text + &fields(&read(proc, "meminfo"), &MEMORY)
}

fn threads(dir: &Path) -> BTreeMap<u32, Thread> {
    fs::read_dir(dir.join("task"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let id = entry.file_name().to_str()?.parse().ok()?;
            let task = entry.path();
            let (state, ticks) = stat(&read(&task, "stat"))?;
            let thread = Thread {
                name: read(&task, "comm").trim_end().to_owned(),
                state,
                ticks,
                wait: read(&task, "wchan"),
            };
            Some((id, thread))
        })
        .collect()
}

fn stat(text: &str) -> Option<(String, u64)> {
    let (_, fields) = text.rsplit_once(')')?;
    let fields: Vec<&str> = fields.split_whitespace().collect();
    let ticks = |at: usize| fields.get(at)?.parse::<u64>().ok();
    let state = (*fields.get(STATE)?).to_owned();
    Some((state, ticks(USER_TIME)? + ticks(SYSTEM_TIME)?))
}

fn devices(dir: &Path) -> BTreeMap<String, usize> {
    let mut devices = BTreeMap::new();
    for entry in fs::read_dir(dir.join("fd")).into_iter().flatten().flatten() {
        let Ok(file) = fs::read_link(entry.path()) else {
            continue;
        };
        let file = file.to_string_lossy();
        if DEVICES.iter().any(|device| file.starts_with(device)) {
            *devices.entry(file.into_owned()).or_default() += 1;
        }
    }
    devices
}

fn program(dir: &Path) -> String {
    fs::read_link(dir.join("exe"))
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn fields(text: &str, names: &[&str]) -> String {
    text.lines()
        .filter(|line| {
            line.split_once(':')
                .is_some_and(|(name, _)| names.contains(&name))
        })
        .map(|line| format!("{line}\n"))
        .collect()
}

fn list(dir: &Path, name: &str) -> Vec<String> {
    read(dir, name)
        .split_terminator('\0')
        .map(str::to_owned)
        .collect()
}

fn read(dir: &Path, name: &str) -> String {
    let bytes = fs::read(dir.join(name)).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    // Exercises what rappel report says about the rappel that runs.
    // Simulates a /proc with a rappel whose file was replaced, which draws
    // on a GPU and has a secret in its environment, beside a command of
    // rappel and a program of another name.
    #[test]
    fn describes_the_running_rappel() {
        // Write the files of the three processes.
        let proc = std::env::temp_dir().join(format!("rappel-proc-{}", std::process::id()));
        let _ = fs::remove_dir_all(&proc);
        let process = |pid: &str, arguments: &str| {
            let dir = proc.join(pid);
            fs::create_dir_all(dir.join("task/42")).unwrap();
            fs::create_dir_all(dir.join("fd")).unwrap();
            fs::write(dir.join("cmdline"), arguments).unwrap();
            dir
        };
        process("41", "/usr/bin/rappel\0info\0");
        process("43", "/usr/bin/other\0run\0");
        let dir = process("42", "/home/ann/.local/bin/rappel\0run\0");
        symlink("/home/ann/.local/bin/rappel (deleted)", dir.join("exe")).unwrap();
        symlink("/dev/dri/renderD128", dir.join("fd/7")).unwrap();
        symlink("/dev/dri/renderD128", dir.join("fd/8")).unwrap();
        symlink("/home/ann/secret.txt", dir.join("fd/9")).unwrap();
        fs::write(
            dir.join("environ"),
            "TOKEN=hunter2\0XDG_SESSION_TYPE=wayland\0",
        )
        .unwrap();
        fs::write(dir.join("status"), "Name:\trappel\nState:\tS (sleeping)\n").unwrap();
        let task = dir.join("task/42");
        fs::write(task.join("comm"), "images\n").unwrap();
        fs::write(task.join("wchan"), "futex_wait").unwrap();
        let stat = "42 (a) b) D 1 42 42 0 -1 0 0 0 0 0 30 12 0 0 20\n";
        fs::write(task.join("stat"), stat).unwrap();
        // Only the rappel that stays is found.
        assert_eq!(find(&proc), [dir.as_path()]);
        assert!(program(&dir).ends_with(REPLACED));
        // Its text has the devices that it holds open and the time that its
        // thread used since the first look, but neither its other files nor
        // a variable that rappel does not know.
        let after = threads(&dir);
        let mut before = after.clone();
        before.get_mut(&42).unwrap().ticks = 2;
        let text = describe(&dir, &before, &after);
        assert!(
            text.contains("open: /dev/dri/renderD128, 2 times\n"),
            "{text}"
        );
        assert!(text.contains("State:\tS (sleeping)\n"), "{text}");
        assert!(text.contains("XDG_SESSION_TYPE=wayland\n"), "{text}");
        assert!(
            text.contains("      42 images           D   40 % futex_wait\n"),
            "{text}"
        );
        assert!(
            !text.contains("secret") && !text.contains("hunter2"),
            "{text}"
        );
        fs::remove_dir_all(&proc).unwrap();
    }
}
