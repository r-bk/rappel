use std::{
    collections::HashMap,
    ffi::OsStr,
    fs::{self, DirBuilder, OpenOptions},
    io::Write,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use rappel_store::Resume;
use rustix::{
    process::geteuid,
    rand::{GetRandomFlags, getrandom},
};
use sha2::{Digest, Sha256};

use crate::{claude, errors::CommandError};

const TOKEN_VARIABLE: &str = "OSC7577_TOKEN";
const RUNTIME_VARIABLE: &str = "XDG_RUNTIME_DIR";
const PWD_VARIABLE: &str = "PWD";
const FILES: &str = "rappel";
const FILE_PREFIX: &str = "resume-";
pub const SUBCOMMAND: &str = "resume-program";
const TOKEN_LENGTH: usize = 32;
const TOKEN_CHARACTERS: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const MAC: &[u8] = b":mac=";
const MAC_LENGTH: usize = 64;
const WINDOW: u64 = 60;
const LONGEST: usize = 4096;
const MOST_ELEMENTS: usize = 64;
const KEYS: [&str; 7] = ["pid", "time", "mac", "argv", "cwd", "clear", "need"];
const GROUP_FIELD: usize = 2;
const SESSION_FIELD: usize = 3;
const FOREGROUND_FIELD: usize = 5;
const START_FIELD: usize = 19;
const UID_LINE: &str = "Uid:";
const SHELLS: &str = "/etc/shells";
const DELETED: &[u8] = b" (deleted)";
const EFFECTIVE: usize = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub owner: u32,
    pub started: u64,
    pub group: u32,
    pub command: Vec<String>,
    pub directory: Option<PathBuf>,
    pub reported: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Checked {
    Ignored,
    Signed {
        pid: Option<u32>,
        time: u64,
        change: Option<Change>,
    },
}

#[derive(Debug, PartialEq, Eq)]
enum Change {
    Set {
        command: Vec<String>,
        directory: Option<String>,
    },
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watch {
    pub pid: u32,
    pub started: u64,
    pub group: u32,
}

pub struct Records {
    token: String,
    user: u32,
    shell: Option<Binary>,
    record: Option<Record>,
    times: HashMap<u32, u64>,
}

type Binary = (u64, u64);

impl Records {
    pub fn new() -> Option<Records> {
        let user = geteuid().as_raw();
        if user == 0 {
            tracing::info!("rappel runs as root, so programs cannot tell it how to resume them");
            return None;
        }
        let mut bytes = [0; TOKEN_LENGTH];
        if let Err(error) = getrandom(&mut bytes, GetRandomFlags::empty()) {
            tracing::warn!(%error, "the kernel gives no random bytes for a token, so programs in the pane cannot tell rappel how to resume them");
            return None;
        }
        Some(Records {
            token: token(bytes),
            user,
            shell: None,
            record: None,
            times: HashMap::new(),
        })
    }

    pub fn set_shell(&mut self, shell: u32) {
        self.shell = binary_of(shell);
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn user(&self) -> u32 {
        self.user
    }

    pub fn record(&self) -> Option<&Record> {
        self.record.as_ref()
    }

    pub fn owner(&self) -> Option<u32> {
        self.record.as_ref().map(|record| record.owner)
    }

    pub fn watched(&self) -> Option<Watch> {
        self.record.as_ref().map(|record| Watch {
            pid: record.owner,
            started: record.started,
            group: record.group,
        })
    }

    pub fn take_report(&mut self, body: &[u8], shell: u32) -> bool {
        let (before, user, binary) = (self.watched(), self.user, self.shell);
        self.apply(body, shell, now(), &|pid| {
            owner_of(pid, shell, user, binary, Path::new(SHELLS))
        });
        self.watched() != before
    }

    pub fn owner_gone(&mut self, pid: u32) {
        if self.owner() == Some(pid) {
            tracing::info!(
                pid,
                "the program that a pane would resume exited or left the foreground"
            );
        }
        self.drop_record_of(pid);
    }

    fn drop_record_of(&mut self, pid: u32) {
        if self.owner() == Some(pid) {
            self.record = None;
        }
    }

    fn apply(&mut self, body: &[u8], shell: u32, now: u64, owner: &dyn Fn(u32) -> Option<Owner>) {
        let Checked::Signed { pid, time, change } = check(body, &self.token, now) else {
            tracing::debug!(
                "a report of how to resume a program does not check out, so rappel ignores it"
            );
            return;
        };
        if let Some(pid) = pid
            && self.times.get(&pid).is_some_and(|&last| time < last)
        {
            tracing::debug!(
                pid,
                "a report of how to resume a program is older than the last one, so rappel ignores it"
            );
            return;
        }
        let Some(pid) = pid else {
            tracing::info!(
                "a report of how to resume a program names no process, so rappel rejects it"
            );
            return;
        };
        let set = match change {
            Some(Change::Clear) => {
                tracing::info!(pid, "a program asks not to be resumed");
                self.accept(pid, time, owner);
                self.drop_record_of(pid);
                return;
            }
            Some(Change::Set { command, directory }) => owner(pid)
                .filter(|found| found.in_front)
                .map(|found| (command, directory, found)),
            None => None,
        };
        let Some((command, directory, found)) = set else {
            tracing::info!(
                pid,
                shell,
                "rappel rejects a report of how to resume a program"
            );
            self.drop_record_of(pid);
            return;
        };
        self.accept(pid, time, owner);
        tracing::info!(pid, "a program in a pane tells rappel how to resume it");
        let reported = directory.is_some();
        self.record = Some(Record {
            owner: pid,
            started: found.started,
            group: found.group,
            command,
            directory: directory.map(PathBuf::from).or(found.directory),
            reported,
        });
    }

    fn accept(&mut self, pid: u32, time: u64, owner: &dyn Fn(u32) -> Option<Owner>) {
        self.times
            .retain(|&kept, _| kept == pid || owner(kept).is_some());
        self.times.insert(pid, time);
    }
}

struct Owner {
    started: u64,
    group: u32,
    in_front: bool,
    directory: Option<PathBuf>,
}

pub fn started(pid: u32) -> Option<u64> {
    stat_of(pid)?.get(START_FIELD)?.parse().ok()
}

fn owner_of(
    pid: u32,
    shell: u32,
    user: u32,
    binary: Option<Binary>,
    shells: &Path,
) -> Option<Owner> {
    let fields = stat_of(pid)?;
    let alive = fields
        .first()
        .is_some_and(|state| state != "Z" && state != "X");
    let group = fields.get(GROUP_FIELD)?.parse::<u32>().ok()?;
    let session = fields.get(SESSION_FIELD)?.parse::<u32>().ok()?;
    let foreground = fields.get(FOREGROUND_FIELD)?.parse::<i64>().ok()?;
    let started = fields.get(START_FIELD)?.parse().ok()?;
    let ours = user_of(pid)? == user;
    let replaced = || {
        pid == shell
            && binary.zip(binary_of(shell)).is_some_and(|(spawned, now)| {
                spawned != now && !is_a_shell(now, link_of(shell).as_deref(), shells)
            })
    };
    let in_front = i64::from(group) == foreground && (group != shell || replaced());
    (alive && ours && session == shell).then(|| Owner {
        started,
        group,
        in_front,
        directory: fs::read_link(format!("/proc/{pid}/cwd")).ok(),
    })
}

fn is_a_shell(binary: Binary, link: Option<&Path>, shells: &Path) -> bool {
    let path = link.map(|link| {
        let bytes = link.as_os_str().as_bytes();
        Path::new(OsStr::from_bytes(
            bytes.strip_suffix(DELETED).unwrap_or(bytes),
        ))
    });
    fs::read_to_string(shells).ok().is_none_or(|list| {
        list.lines()
            .map(str::trim)
            .filter(|line| line.starts_with('/'))
            .any(|entry| {
                fs::metadata(entry).is_ok_and(|found| (found.dev(), found.ino()) == binary)
                    || path.is_some_and(|path| {
                        fs::canonicalize(entry).is_ok_and(|found| found == path)
                    })
            })
    })
}

fn link_of(pid: u32) -> Option<PathBuf> {
    fs::read_link(format!("/proc/{pid}/exe")).ok()
}

fn binary_of(pid: u32) -> Option<Binary> {
    let binary = fs::metadata(format!("/proc/{pid}/exe")).ok()?;
    Some((binary.dev(), binary.ino()))
}

fn stat_of(pid: u32) -> Option<Vec<String>> {
    stat_fields(&fs::read(format!("/proc/{pid}/stat")).ok()?)
}

fn stat_fields(stat: &[u8]) -> Option<Vec<String>> {
    let stat = String::from_utf8_lossy(stat);
    let (_, fields) = stat.rsplit_once(')')?;
    Some(fields.split_whitespace().map(str::to_owned).collect())
}

fn user_of(pid: u32) -> Option<u32> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let ids = status
        .lines()
        .find_map(|line| line.strip_prefix(UID_LINE))?;
    ids.split_whitespace().nth(EFFECTIVE)?.parse().ok()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn token(bytes: [u8; TOKEN_LENGTH]) -> String {
    token_of(&bytes)
}

fn token_of(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&byte| char::from(TOKEN_CHARACTERS[usize::from(byte & 63)]))
        .collect()
}

fn check(body: &[u8], token: &str, now: u64) -> Checked {
    let Some(at) = body.windows(MAC.len()).rposition(|window| window == MAC) else {
        return Checked::Ignored;
    };
    let (signed, mac) = (&body[..at], &body[at + MAC.len()..]);
    let lowercase_hex = |byte: &u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    if mac.len() != MAC_LENGTH || !mac.iter().all(lowercase_hex) {
        return Checked::Ignored;
    }
    let digest = Sha256::new()
        .chain_update(signed)
        .chain_update(b":")
        .chain_update(token.as_bytes())
        .finalize();
    if !same(hex(&digest).as_bytes(), mac) {
        return Checked::Ignored;
    }
    let value = |key: &[u8]| {
        signed
            .split(|&byte| byte == b':')
            .find_map(|pair| pair.strip_prefix(key)?.strip_prefix(b"="))
    };
    let Some(time) = value(b"time").and_then(number) else {
        return Checked::Ignored;
    };
    if now.abs_diff(time) > WINDOW {
        return Checked::Ignored;
    }
    Checked::Signed {
        pid: value(b"pid").and_then(number).and_then(pid),
        time,
        change: if body.len() <= LONGEST {
            parse(signed)
        } else {
            None
        },
    }
}

fn parse(signed: &[u8]) -> Option<Change> {
    let signed = std::str::from_utf8(signed).ok()?;
    let mut pairs = HashMap::new();
    for pair in signed.split(':') {
        let (key, value) = pair.split_once('=')?;
        let key_fits = !key.is_empty() && key.bytes().all(|byte| byte.is_ascii_lowercase());
        let value_fits = value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.,+/=-".contains(&byte));
        if !key_fits || !value_fits || pairs.insert(key, value).is_some() {
            return None;
        }
    }
    if pairs.contains_key("mac") {
        return None;
    }
    pairs
        .get("pid")
        .copied()
        .map(str::as_bytes)
        .and_then(number)
        .and_then(pid)?;
    if let Some(need) = pairs.get("need") {
        let known = |name: &str| KEYS.contains(&name);
        if need.split(',').any(|name| !known(name)) {
            return None;
        }
    }
    match (pairs.get("argv"), pairs.get("clear")) {
        (Some(argv), None) => {
            let command = argv
                .split(',')
                .map(text)
                .collect::<Option<Vec<_>>>()
                .filter(|command| command.len() <= MOST_ELEMENTS)?;
            if !runnable(&command[0]) {
                return None;
            }
            let directory = match pairs.get("cwd") {
                Some(cwd) => Some(text(cwd).filter(|cwd| cwd.starts_with('/'))?),
                None => None,
            };
            Some(Change::Set { command, directory })
        }
        (None, Some(&"1")) => Some(Change::Clear),
        _ => None,
    }
}

fn runnable(program: &str) -> bool {
    program.starts_with('/')
        || !(program.is_empty() || program.starts_with('-') || program.contains(['/', '\\']))
}

fn text(encoded: &str) -> Option<String> {
    let text = String::from_utf8(decode(encoded.as_bytes())?).ok()?;
    printable(&text).then_some(text)
}

fn printable(text: &str) -> bool {
    let control = |character: char| matches!(character, '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}');
    !text.contains(control)
}

fn resumable(command: &[String]) -> bool {
    command.first().is_some_and(|program| runnable(program))
        && command.len() <= MOST_ELEMENTS
        && command.iter().all(|element| printable(element))
}

fn number(digits: &[u8]) -> Option<u64> {
    if digits.first().is_none_or(|&first| first == b'0') || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(digits).ok()?.parse().ok()
}

fn pid(number: u64) -> Option<u32> {
    u32::try_from(number)
        .ok()
        .filter(|&pid| i32::try_from(pid).is_ok())
}

fn same(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .fold(0, |differs, (left, right)| differs | (left ^ right))
            == 0
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn decode(text: &[u8]) -> Option<Vec<u8>> {
    if text.contains(&b'=') {
        return rappel_vt::base64(text);
    }
    let mut padded = text.to_vec();
    padded.resize(text.len().next_multiple_of(4), b'=');
    rappel_vt::base64(&padded)
}

pub fn remove_files() {
    let Some(dir) = files_dir() else {
        return;
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry
            .file_name()
            .as_bytes()
            .starts_with(FILE_PREFIX.as_bytes())
            && let Err(error) = fs::remove_file(entry.path())
        {
            tracing::warn!(path = %entry.path().display(), %error, "cannot remove the command of a resume that never ran");
        }
    }
}

pub fn prepare(resume: &Resume) -> Option<(String, PathBuf)> {
    let exe = std::env::current_exe()
        .inspect_err(|error| {
            tracing::warn!(%error, "rappel cannot find its own program, so it resumes no program");
        })
        .ok()?;
    prepare_in(resume, files_dir(), &exe, geteuid().as_raw())
}

fn prepare_in(
    resume: &Resume,
    dir: Option<PathBuf>,
    exe: &Path,
    user: u32,
) -> Option<(String, PathBuf)> {
    if resume.user != user || user == 0 {
        tracing::info!(
            "a restored pane holds the command of another user, so rappel does not resume it"
        );
        return None;
    }
    if !resumable(&resume.command) {
        tracing::info!(
            "a restored pane holds a command that rappel cannot run, so rappel does not resume it"
        );
        return None;
    }
    if resume.reported && !resume.directory.as_deref().is_some_and(Path::is_dir) {
        tracing::info!(
            "the directory of a program in a restored pane is gone, so rappel does not resume it"
        );
        return None;
    }
    let Some(dir) = dir else {
        tracing::info!("XDG_RUNTIME_DIR names no directory, so rappel resumes no program");
        return None;
    };
    let (Some(exe), Some(_)) = (exe.to_str(), dir.to_str()) else {
        tracing::info!(
            "the path of rappel or of XDG_RUNTIME_DIR is not UTF-8, so rappel resumes no program"
        );
        return None;
    };
    let file = write_file(&dir, resume)?;
    let typed = typed_command(exe, &file.to_string_lossy());
    tracing::info!("rappel resumes the program of a restored pane once its shell waits for input");
    Some((typed, file))
}

pub fn run(file: &Path) -> Result<(), CommandError<'_>> {
    let (directory, reported, command) = load(file)?;
    let mut program = Command::new(&command[0]);
    program.args(&command[1..]);
    if let Some(directory) = &directory {
        match std::env::set_current_dir(directory) {
            Ok(()) => {
                if let Ok(entered) = std::env::current_dir() {
                    program.env(PWD_VARIABLE, entered);
                }
            }
            Err(error) if reported => {
                return CommandError::ResumeNoDirectory {
                    dir: directory.clone(),
                    error,
                }
                .into();
            }
            Err(_) => {}
        }
    }
    if let Ok(token) = std::env::var(TOKEN_VARIABLE) {
        let cwd = directory.filter(|_| reported);
        let body = report(std::process::id(), now(), &command, cwd.as_deref(), &token);
        if let Ok(mut terminal) = OpenOptions::new().write(true).open("/dev/tty") {
            let _ = write!(terminal, "\x1b]7577;{body}\x1b\\");
        }
    }
    let error = program.exec();
    CommandError::ResumeFailed {
        program: command[0].clone(),
        error,
    }
    .into()
}

pub fn files_dir() -> Option<PathBuf> {
    let runtime = PathBuf::from(std::env::var_os(RUNTIME_VARIABLE)?);
    runtime.is_absolute().then(|| runtime.join(FILES))
}

fn write_file(dir: &Path, resume: &Resume) -> Option<PathBuf> {
    let mut bytes = [0; 12];
    getrandom(&mut bytes, GetRandomFlags::empty()).ok()?;
    let path = dir.join(format!("{FILE_PREFIX}{}", token_of(&bytes)));
    let written = DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .and_then(|()| {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
        })
        .and_then(|mut file| file.write_all(&file_bytes(resume)));
    match written {
        Ok(()) => Some(path),
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "rappel cannot write the command of a program to resume");
            None
        }
    }
}

fn file_bytes(resume: &Resume) -> Vec<u8> {
    let directory = resume
        .directory
        .as_deref()
        .map(|dir| dir.as_os_str().as_bytes());
    let reported: &[u8] = if resume.reported { b"1" } else { b"0" };
    [directory.unwrap_or_default(), reported]
        .into_iter()
        .chain(resume.command.iter().map(String::as_bytes))
        .collect::<Vec<_>>()
        .join(&0)
}

fn load(file: &Path) -> Result<(Option<PathBuf>, bool, Vec<String>), CommandError<'_>> {
    let bytes =
        fs::read(file).map_err(|error| CommandError::ResumeUnreadable { path: file, error })?;
    fs::remove_file(file).map_err(|error| CommandError::ResumeUnremoved { path: file, error })?;
    let mut parts = bytes.split(|&byte| byte == 0);
    let directory = parts.next().filter(|dir| !dir.is_empty());
    let reported = match parts.next() {
        Some(b"1") => true,
        Some(b"0") => false,
        _ => return CommandError::ResumeBroken { path: file }.into(),
    };
    let command = parts
        .map(|element| std::str::from_utf8(element).ok().map(str::to_owned))
        .collect::<Option<Vec<_>>>()
        .filter(|command| resumable(command))
        .ok_or(CommandError::ResumeBroken { path: file })?;
    let directory = directory.map(|dir| PathBuf::from(OsStr::from_bytes(dir)));
    Ok((directory, reported, command))
}

fn typed_command(exe: &str, file: &str) -> String {
    format!(
        " {} {SUBCOMMAND} {}\r",
        claude::quoted(exe),
        claude::quoted(file)
    )
}

fn report(pid: u32, time: u64, command: &[String], cwd: Option<&Path>, token: &str) -> String {
    let argv: Vec<String> = command
        .iter()
        .map(|element| encode(element.as_bytes()))
        .collect();
    let mut body = format!("pid={pid}:time={time}:argv={}", argv.join(","));
    if let Some(cwd) = cwd {
        body.push_str(&format!(":cwd={}", encode(cwd.as_os_str().as_bytes())));
    }
    let digest = Sha256::new()
        .chain_update(body.as_bytes())
        .chain_update(b":")
        .chain_update(token.as_bytes())
        .finalize();
    format!("{body}:mac={}", hex(&digest))
}

fn encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let bits = chunk.iter().enumerate().fold(0u32, |bits, (at, &byte)| {
            bits | u32::from(byte) << (16 - 8 * at)
        });
        for at in 0..4 {
            if at <= chunk.len() {
                let index = (bits >> (18 - 6 * at)) & 63;
                encoded.push(char::from(ALPHABET[index as usize]));
            } else {
                encoded.push('=');
            }
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::MetadataExt;

    use super::*;

    const TOKEN: &str = "dummy-token-replace-me";
    const TIME: u64 = 1_795_543_200;
    const NVIM: &[u8] = b"pid=74877:time=1795543200:argv=bnZpbQ==,LVM=,L2hvbWUvdXNlci8ubG9jYWwvc3RhdGUvbnZpbS9zZXNzaW9ucy84ZjJjMWQudmlt:mac=9dbb99bfb856749a87563839d7ce9062818d78cf25909db93f309e0cd3b1909b";
    const NVIM_CLEAR: &[u8] = b"pid=74877:time=1795543200:clear=1:mac=c30603369f98fef581a4098be889175b0c74f0641e49f8b25f4326cb38f97c93";
    const LAZYGIT: &[u8] = b"pid=74877:time=1795543200:argv=bGF6eWdpdA==:cwd=L2hvbWUvdXNlci9zcmMvcHJvamVjdA==:mac=35cb909805c380336efd3689a125acc774a9dec8422a1d21492ebec06ca758e1";
    const WRAPPED: &[u8] = b"pid=90412:time=1795543200:argv=cmVzdW1lLXdyYXA=,c3No,ZGV2Ym94:mac=e76149d0ba54a83570ffab0583867dacdfa23928ba9d18604f0badea88b62b65";

    fn signed(pairs: &str) -> Vec<u8> {
        let digest = Sha256::digest(format!("{pairs}:{TOKEN}"));
        format!("{pairs}:mac={}", hex(&digest)).into_bytes()
    }

    fn set(command: &[&str], directory: Option<&str>) -> Option<Change> {
        Some(Change::Set {
            command: command.iter().map(|&element| element.to_owned()).collect(),
            directory: directory.map(str::to_owned),
        })
    }

    fn records() -> Records {
        Records {
            token: TOKEN.to_owned(),
            user: 1000,
            shell: None,
            record: None,
            times: HashMap::new(),
        }
    }

    fn alive(pid: u32) -> Option<Owner> {
        (pid != 4).then(|| Owner {
            started: u64::from(pid) * 10,
            group: pid,
            in_front: true,
            directory: Some(PathBuf::from("/home/user")),
        })
    }

    // Exercises the valid reports of the spec, whose macs it computed with
    // its dummy token.
    // Simulates Neovim that reports its session and then clears it, lazygit
    // that reports its directory, and the wrapper of the spec around ssh.
    #[test]
    fn takes_the_valid_reports_of_the_spec() {
        let checked = |body| check(body, TOKEN, TIME);
        // Neovim's command, then its clear.
        assert_eq!(
            checked(NVIM),
            Checked::Signed {
                pid: Some(74877),
                time: TIME,
                change: set(
                    &[
                        "nvim",
                        "-S",
                        "/home/user/.local/state/nvim/sessions/8f2c1d.vim"
                    ],
                    None
                ),
            }
        );
        assert_eq!(
            checked(NVIM_CLEAR),
            Checked::Signed {
                pid: Some(74877),
                time: TIME,
                change: Some(Change::Clear),
            }
        );
        // lazygit with the directory it should be resumed in.
        assert_eq!(
            checked(LAZYGIT),
            Checked::Signed {
                pid: Some(74877),
                time: TIME,
                change: set(&["lazygit"], Some("/home/user/src/project")),
            }
        );
        // The wrapper, which names itself first.
        assert_eq!(
            checked(WRAPPED),
            Checked::Signed {
                pid: Some(90412),
                time: TIME,
                change: set(&["resume-wrap", "ssh", "devbox"], None),
            }
        );
    }

    // Exercises the reports that a terminal ignores: the mac and the time
    // are checked before anything else.
    // Simulates the invalid reports of the spec that it ignores, a report
    // made with another token, and a recording replayed a minute later.
    #[test]
    fn ignores_reports_whose_mac_or_time_does_not_check_out() {
        let zeros = format!("pid=74877:time={TIME}:argv=bnZpbQ==:mac={}", "0".repeat(64));
        let mac = String::from_utf8(signed(&format!("pid=74877:time={TIME}:argv=bnZpbQ==")))
            .unwrap()
            .rsplit_once(":mac=")
            .unwrap()
            .1
            .to_owned();
        for body in [
            // A mac that does not match, and none at all.
            zeros.into_bytes(),
            format!("pid=74877:time={TIME}:argv=bnZpbQ==").into_bytes(),
            // The mac first rather than last.
            format!("mac={mac}:pid=74877:time={TIME}:argv=bnZpbQ==").into_bytes(),
            // A time far from the clock, and no time at all.
            signed("pid=74877:time=1000000000:argv=bnZpbQ=="),
            signed("pid=74877:argv=bnZpbQ=="),
            // A mac in capitals.
            NVIM.to_ascii_uppercase(),
        ] {
            assert_eq!(check(&body, TOKEN, TIME), Checked::Ignored, "{body:?}");
        }
        // Another token, and the same report 61 s later.
        assert_eq!(
            check(NVIM, "another-token-of-22-chars", TIME),
            Checked::Ignored
        );
        assert_eq!(check(NVIM, TOKEN, TIME + 61), Checked::Ignored);
        assert_ne!(check(NVIM, TOKEN, TIME + 60), Checked::Ignored);
        assert_ne!(check(NVIM, TOKEN, TIME - 60), Checked::Ignored);
    }

    // Exercises the reports that a terminal rejects once they check out.
    // Simulates the invalid reports of the spec that it rejects, and others
    // that break the rules of the keys and the values.
    #[test]
    fn rejects_reports_that_break_the_rules() {
        let rejected = |pairs: &str| match check(&signed(pairs), TOKEN, TIME) {
            Checked::Signed { change, pid, .. } => change.is_none() && pid == Some(74877),
            Checked::Ignored => false,
        };
        for pairs in [
            // The invalid reports of the spec: a relative path, both argv
            // and clear, a relative directory, and a key the terminal does
            // not know in need.
            "pid=74877:time=1795543200:argv=Li9ydW4uc2g=",
            "pid=74877:time=1795543200:argv=bnZpbQ==:clear=1",
            "pid=74877:time=1795543200:argv=bnZpbQ==:cwd=cHJvamVjdA==",
            "pid=74877:time=1795543200:argv=bnZpbQ==:need=later",
            // Neither argv nor clear, clear of another value, and an empty
            // argv or first element.
            "pid=74877:time=1795543200",
            "pid=74877:time=1795543200:clear=2",
            "pid=74877:time=1795543200:argv=",
            "pid=74877:time=1795543200:argv=,bnZpbQ==",
            // A first element that starts with a dash, and a bare name with
            // a backslash.
            "pid=74877:time=1795543200:argv=LXg=",
            "pid=74877:time=1795543200:argv=YVxi",
            // A repeated key, an earlier mac, a pair without a value, a
            // key in capitals, and a byte outside the values.
            "pid=74877:time=1795543200:argv=bnZpbQ==:argv=bnZpbQ==",
            "pid=74877:time=1795543200:mac=00:argv=bnZpbQ==",
            "pid=74877:time=1795543200:argv=bnZpbQ==:cwd",
            "pid=74877:time=1795543200:argv=bnZpbQ==:Cwd=Lw==",
            "pid=74877:time=1795543200:argv=bnZpbQ==:x=a;b",
            // Base64 with a wrong padding, and one that is not base64.
            "pid=74877:time=1795543200:argv=bnZpbQ=",
            "pid=74877:time=1795543200:argv=bnZp*Q==",
            // Text that is not UTF-8, and text with a control: a newline
            // and a C1 control.
            "pid=74877:time=1795543200:argv=bnZpbf8=",
            "pid=74877:time=1795543200:argv=bnZpbQ==,YQpi",
            "pid=74877:time=1795543200:argv=bnZpbQ==,woU=",
        ] {
            assert!(rejected(pairs), "{pairs}");
        }
        // 65 elements, and a report past 4096 bytes.
        let many = vec!["YQ=="; 65].join(",");
        assert!(rejected(&format!("pid=74877:time={TIME}:argv={many}")));
        let long = "YWFh".repeat(1100);
        assert!(rejected(&format!(
            "pid=74877:time={TIME}:argv=bnZpbQ==,{long}"
        )));
        // A pid of 0, or one past what the kernel gives, is no pid at all.
        for pid in ["0", "2147483648", "x"] {
            let body = signed(&format!("pid={pid}:time={TIME}:argv=bnZpbQ=="));
            assert!(matches!(
                check(&body, TOKEN, TIME),
                Checked::Signed {
                    pid: None,
                    change: None,
                    ..
                }
            ));
        }
    }

    // Exercises what a report may hold besides the keys it needs.
    // Simulates a later version of the protocol with a key rappel does not
    // know, a need of keys rappel knows, base64 without padding, an empty
    // argument, and 64 elements.
    #[test]
    fn takes_what_the_rules_allow() {
        let taken = |pairs: &str| match check(&signed(pairs), TOKEN, TIME) {
            Checked::Signed { change, .. } => change,
            Checked::Ignored => None,
        };
        // An unknown key, and a need of known keys.
        assert_eq!(
            taken("pid=1:time=1795543200:argv=bnZpbQ==:later=x"),
            set(&["nvim"], None)
        );
        assert_eq!(
            taken("pid=1:time=1795543200:argv=bnZpbQ==:cwd=Lw==:need=cwd,argv"),
            set(&["nvim"], Some("/"))
        );
        // No padding, an empty argument, an absolute path, and an
        // argument that is shell text.
        assert_eq!(
            taken("pid=1:time=1795543200:argv=L2Jpbi9udmlt,,JChyZWJvb3Qp"),
            set(&["/bin/nvim", "", "$(reboot)"], None)
        );
        // 64 elements.
        let many = vec!["YQ"; 64].join(",");
        let command = vec!["a"; 64];
        assert_eq!(
            taken(&format!("pid=1:time={TIME}:argv={many}")),
            set(&command, None)
        );
    }

    // Exercises the records that reports leave in a tab.
    // Simulates a program that reports, reports again, is replaced by
    // another one, clears, sends a report older than its last one, sends a
    // broken one, and a report for a process outside the tab.
    #[test]
    fn keeps_the_last_report_that_it_accepts() {
        let mut records = records();
        let report =
            |pid: u32, time: u64, argv: &str| signed(&format!("pid={pid}:time={time}:argv={argv}"));
        let shell = 100;
        // A report of pid 7 leaves a record with its directory and start.
        records.apply(&report(7, TIME, "bnZpbQ=="), shell, TIME, &alive);
        let kept = Record {
            owner: 7,
            started: 70,
            group: 7,
            command: vec!["nvim".to_owned()],
            directory: Some(PathBuf::from("/home/user")),
            reported: false,
        };
        assert_eq!(records.record(), Some(&kept));
        // An older report of the same pid is ignored.
        records.apply(&report(7, TIME - 1, "bGF6eWdpdA=="), shell, TIME, &alive);
        assert_eq!(records.record(), Some(&kept));
        // Another pid replaces it, and the clear of pid 7 leaves it.
        records.apply(&report(8, TIME, "bGF6eWdpdA=="), shell, TIME, &alive);
        assert_eq!(records.owner(), Some(8));
        records.apply(
            &signed(&format!("pid=7:time={TIME}:clear=1")),
            shell,
            TIME,
            &alive,
        );
        assert_eq!(records.owner(), Some(8));
        // A broken report of pid 8 removes its record.
        records.apply(
            &signed(&format!("pid=8:time={TIME}:argv=Li94")),
            shell,
            TIME,
            &alive,
        );
        assert_eq!(records.record(), None);
        // pid 4 is not in the tab: its report leaves nothing.
        records.apply(&report(4, TIME, "bnZpbQ=="), shell, TIME, &alive);
        assert_eq!(records.record(), None);
        // A clear of the owner removes the record, and a report whose mac
        // does not check out changes nothing.
        records.apply(&report(9, TIME, "bnZpbQ=="), shell, TIME, &alive);
        let forged = format!("pid=9:time={TIME}:clear=1:mac={}", "0".repeat(64));
        records.apply(forged.as_bytes(), shell, TIME, &alive);
        assert_eq!(records.owner(), Some(9));
        records.apply(
            &signed(&format!("pid=9:time={TIME}:clear=1")),
            shell,
            TIME,
            &alive,
        );
        assert_eq!(records.record(), None);
        // The directory of the report wins over the one of the process.
        records.apply(
            &signed(&format!("pid=9:time={TIME}:argv=bnZpbQ==:cwd=L3RtcA==")),
            shell,
            TIME,
            &alive,
        );
        let record = records.record().unwrap();
        assert_eq!(record.directory.as_deref(), Some(Path::new("/tmp")));
        assert!(record.reported);
        // The exit of another process leaves the record; its owner's ends
        // it.
        records.owner_gone(8);
        assert_eq!(records.owner(), Some(9));
        records.owner_gone(9);
        assert_eq!(records.record(), None);
    }

    // Exercises the foreground rule of the records: a report whose owner
    // runs in the tab but out of its foreground is rejected, which removes
    // the record of that pid and leaves the record of another one.
    // Simulates a program that reports from the foreground and again from
    // the background, and a program in the background that reports while
    // another one owns the record.
    #[test]
    fn rejects_an_owner_out_of_the_foreground() {
        let mut records = records();
        let report = |pid: u32| signed(&format!("pid={pid}:time={TIME}:argv=bnZpbQ=="));
        let behind = |pid: u32| {
            alive(pid).map(|found| Owner {
                in_front: false,
                ..found
            })
        };
        let shell = 100;
        // From the foreground, pid 7 leaves a record.
        records.apply(&report(7), shell, TIME, &alive);
        assert_eq!(records.owner(), Some(7));
        // From the background, pid 8 leaves none, and the one of pid 7
        // stays.
        records.apply(&report(8), shell, TIME, &behind);
        assert_eq!(records.owner(), Some(7));
        // From the background, pid 7 loses its record.
        records.apply(&report(7), shell, TIME, &behind);
        assert_eq!(records.record(), None);
    }

    // Exercises the check of the owner against the processes of the
    // machine: it is in the session of the tab, of its user, and in the
    // foreground process group of the tab's terminal, and not in the shell's
    // own group unless the shell runs another program in its place, one
    // that the list of shells does not name.
    // Simulates the shell of a tab at its prompt, a job that it runs, the
    // shell that replaced itself through exec with a program, a list of
    // shells that names that program, and one that cannot be read, this
    // test process in a session of its own, and a pid that no process has.
    #[test]
    fn takes_an_owner_only_in_the_foreground_of_the_tab() {
        let env = [("SHELL", "/bin/sh"), ("PATH", "/usr/bin:/bin")];
        let size = rappel_pty::Size {
            cols: 80,
            rows: 24,
            width: 0,
            height: 0,
        };
        let shell = rappel_pty::Shell::spawn(
            env.map(|(name, value)| (name.into(), value.into())),
            size,
            None,
            "xterm-256color",
            None,
            &[],
        )
        .unwrap();
        let (pid, user, binary) = (shell.pid(), geteuid().as_raw(), binary_of(shell.pid()));
        // A list of shells that names none.
        let dir = scratch("shells");
        fs::create_dir_all(&dir).unwrap();
        let none = dir.join("none");
        fs::write(&none, "# no shell\n\n").unwrap();
        let owner = |found: u32| owner_of(found, pid, user, binary, &none);
        // The shell at its prompt holds the foreground in its own group, so
        // it owns no record.
        assert_eq!(shell.foreground_group(), Some(pid));
        assert!(!owner(pid).unwrap().in_front);
        // A job of the shell takes the foreground and owns a record, while
        // the shell then is out of the foreground.
        shell.write(b"sleep 30\n").unwrap();
        let job = eventually("the job in front", || {
            shell.foreground_group().filter(|&group| group != pid)
        });
        let found = owner(job).unwrap();
        assert!(found.in_front);
        assert_eq!(found.group, job);
        assert_eq!(found.directory, std::env::current_dir().ok());
        assert!(!owner(pid).unwrap().in_front);
        // In another session, or of another user, the job is no owner.
        assert!(owner_of(job, pid + 1, user, binary, &none).is_none());
        assert!(owner_of(job, pid, user + 1, binary, &none).is_none());
        // Interrupt the job, then replace the shell with a program, which
        // owns a record in the shell's place, but not when the binary of the
        // shell is unknown.
        shell.write(b"\x03").unwrap();
        eventually("the shell in front", || {
            (shell.foreground_group() == Some(pid)).then_some(())
        });
        shell.write(b"exec sleep 30\n").unwrap();
        eventually("the shell replaced", || {
            (binary_of(pid) != binary).then_some(())
        });
        assert!(owner(pid).unwrap().in_front);
        assert!(!owner_of(pid, pid, user, None, &none).unwrap().in_front);
        // The program owns none when the list of shells names it, after a
        // path that names no file, or when the list cannot be read.
        let program = fs::read_link(format!("/proc/{pid}/exe")).unwrap();
        let listed = dir.join("listed");
        let list = format!("# shells\n/nowhere/sh\n  {}\n", program.display());
        fs::write(&listed, list).unwrap();
        assert!(!owner_of(pid, pid, user, binary, &listed).unwrap().in_front);
        let missing = dir.join("missing");
        assert!(!owner_of(pid, pid, user, binary, &missing).unwrap().in_front);
        // This test process is in another session, and a pid past the
        // kernel's limit names no process.
        assert!(owner(std::process::id()).is_none());
        assert!(owner(u32::MAX).is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises the check of a program against the list of shells: by the
    // device and inode of its file, or by the path of its exe link, which
    // finds a shell whose file an update replaced.
    // Simulates a list that names a shell and one that names a link to it,
    // the shell with its file, the shell after an update, whose link the
    // kernel marks deleted, and a program that the list does not name.
    #[test]
    fn counts_a_shell_by_its_file_or_its_path() {
        let dir = scratch("listed-shells");
        fs::create_dir_all(&dir).unwrap();
        // A shell, a link to it, and a program that is no shell.
        fs::write(dir.join("sh"), "").unwrap();
        fs::write(dir.join("program"), "").unwrap();
        let shell = fs::canonicalize(dir.join("sh")).unwrap();
        let program = fs::canonicalize(dir.join("program")).unwrap();
        std::os::unix::fs::symlink(&shell, dir.join("link")).unwrap();
        let file = |path: &Path| {
            let found = fs::metadata(path).unwrap();
            (found.dev(), found.ino())
        };
        let deleted = PathBuf::from(format!("{} (deleted)", shell.display()));
        for named in [shell.clone(), dir.join("link")] {
            let list = dir.join("shells");
            fs::write(&list, format!("# shells\n{}\n", named.display())).unwrap();
            // The file of the shell matches.
            assert!(is_a_shell(file(&shell), None, &list));
            // So does the path of the shell after an update, whose file
            // no longer is the one of the list.
            assert!(is_a_shell((0, 0), Some(&deleted), &list));
            // The program matches neither way.
            assert!(!is_a_shell(file(&program), Some(&program), &list));
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    fn eventually<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            if let Some(value) = found() {
                return value;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for {what}"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    // Exercises the token that the shell of a tab gets.
    // Simulates random bytes at both ends of their range.
    #[test]
    fn makes_a_token_of_the_characters_of_the_spec() {
        for byte in [0, 63, 64, 255] {
            let token = token([byte; TOKEN_LENGTH]);
            assert_eq!(token.len(), TOKEN_LENGTH);
            assert!(token.bytes().all(|byte| TOKEN_CHARACTERS.contains(&byte)));
        }
        assert_eq!(&token([0; TOKEN_LENGTH])[..2], "AA");
        assert_eq!(&token([255; TOKEN_LENGTH])[..2], "__");
    }

    fn resume(command: &[&str], directory: Option<&Path>, reported: bool) -> Resume {
        Resume {
            command: command.iter().map(|&element| element.to_owned()).collect(),
            directory: directory.map(Path::to_owned),
            reported,
            user: 1000,
        }
    }

    fn scratch(case: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rappel-resume-{}-{case}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    // Exercises what a restored tab types and the file it leaves for
    // rappel resume-program.
    // Simulates a restored tab of Neovim with a directory that is not
    // UTF-8, which rappel resumes, and tabs that it does not resume: of
    // another user, of root, with a directory from the report that is gone,
    // with a command that is not runnable, without XDG_RUNTIME_DIR, and in
    // a rappel whose path is not UTF-8.
    #[test]
    fn writes_the_command_of_a_restored_tab_to_a_file_of_its_own() {
        let runtime = scratch("prepare");
        let dir = runtime.join(FILES);
        let exe = Path::new("/opt/rappel's/rappel");
        let odd = PathBuf::from(OsStr::from_bytes(b"/tmp/\xff"));
        let nvim = resume(&["nvim", "-S", ""], Some(&odd), false);
        // The tab types the command with a space first, and the file holds
        // the directory, whether it came from the report, and the command.
        let (typed, file) = prepare_in(&nvim, Some(dir.clone()), exe, 1000).unwrap();
        assert_eq!(file.parent(), Some(dir.as_path()));
        let wanted = format!(
            " '/opt/rappel'\\''s/rappel' resume-program '{}'\r",
            file.display()
        );
        assert_eq!(typed, wanted);
        let mode = |path: &Path| fs::metadata(path).unwrap().mode() & 0o777;
        assert_eq!((mode(&dir), mode(&file)), (0o700, 0o600));
        assert_eq!(
            fs::read(&file).unwrap(),
            b"/tmp/\xff\x000\x00nvim\x00-S\x00"
        );
        // rappel resume-program reads it back and removes it.
        assert_eq!(
            load(&file).unwrap(),
            (Some(odd), false, nvim.command.clone())
        );
        assert!(!file.exists());
        // Another user, root, a gone directory from the report, a command
        // that rappel cannot run, no runtime directory and a path of rappel
        // that is not UTF-8 give nothing, and leave no file behind.
        let gone = runtime.join("gone");
        let refused = [
            (nvim.clone(), Some(dir.clone()), 1001),
            (
                Resume {
                    user: 0,
                    ..nvim.clone()
                },
                Some(dir.clone()),
                0,
            ),
            (
                resume(&["nvim"], Some(&gone), true),
                Some(dir.clone()),
                1000,
            ),
            (resume(&["./nvim"], None, false), Some(dir.clone()), 1000),
            (resume(&["nvim"], None, false), None, 1000),
        ];
        for (resume, dir, user) in refused {
            assert_eq!(prepare_in(&resume, dir, exe, user), None, "{resume:?}");
        }
        let odd_exe = Path::new(OsStr::from_bytes(b"/opt/\xff/rappel"));
        assert_eq!(prepare_in(&nvim, Some(dir.clone()), odd_exe, 1000), None);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        // A gone directory that came from the process is no reason to skip
        // the resume.
        assert!(
            prepare_in(
                &resume(&["nvim"], Some(&gone), false),
                Some(dir.clone()),
                exe,
                1000
            )
            .is_some()
        );
        let _ = fs::remove_dir_all(runtime);
    }

    // Exercises the file that rappel resume-program reads.
    // Simulates a file that is gone, one cut before its command, and one
    // whose command rappel cannot run.
    #[test]
    fn reads_only_a_whole_file_with_a_runnable_command() {
        let dir = scratch("load");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("resume-x");
        // A file that is gone.
        assert!(matches!(
            load(&file),
            Err(CommandError::ResumeUnreadable { .. })
        ));
        // A file without the flag of the directory, and one whose program
        // is a relative path; both are removed all the same.
        for bytes in [&b"/tmp"[..], b"\x001\x00./run.sh", b"\x001"] {
            fs::write(&file, bytes).unwrap();
            assert!(
                matches!(load(&file), Err(CommandError::ResumeBroken { .. })),
                "{bytes:?}"
            );
            assert!(!file.exists());
        }
        // A directory from the report with a command.
        fs::write(&file, b"/srv\x001\x00lazygit").unwrap();
        let loaded = (
            Some(PathBuf::from("/srv")),
            true,
            vec!["lazygit".to_owned()],
        );
        assert_eq!(load(&file).unwrap(), loaded);
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises the report that rappel resume-program sends before it runs
    // the command, so that the resumed program owns the record.
    // Simulates a command with an empty argument and shell text, with and
    // without the directory of the report.
    #[test]
    fn reports_the_command_again_as_the_spec_says() {
        let command: Vec<String> = ["copilot", "", "$(reboot)"].map(str::to_owned).to_vec();
        // Without a directory, the report checks out with the same command.
        let body = report(4242, TIME, &command, None, TOKEN);
        assert_eq!(
            check(body.as_bytes(), TOKEN, TIME),
            Checked::Signed {
                pid: Some(4242),
                time: TIME,
                change: set(&["copilot", "", "$(reboot)"], None),
            }
        );
        // With one, the report carries it.
        let body = report(4242, TIME, &command, Some(Path::new("/home/user")), TOKEN);
        assert!(body.contains(":cwd=L2hvbWUvdXNlcg==:"));
        assert!(matches!(
            check(body.as_bytes(), TOKEN, TIME),
            Checked::Signed {
                change: Some(Change::Set {
                    directory: Some(_),
                    ..
                }),
                ..
            }
        ));
    }

    // Exercises base64 as rappel writes it.
    // Simulates texts of every length modulo 3, and every byte.
    #[test]
    fn encodes_base64_with_padding() {
        assert_eq!(encode(b""), "");
        assert_eq!(encode(b"a"), "YQ==");
        assert_eq!(encode(b"ab"), "YWI=");
        assert_eq!(encode(b"abc"), "YWJj");
        let bytes: Vec<u8> = (0..=255).collect();
        for length in 0..bytes.len() {
            let encoded = encode(&bytes[..length]);
            assert_eq!(
                decode(encoded.as_bytes()).as_deref(),
                Some(&bytes[..length])
            );
        }
    }

    // Exercises base64 as the spec reads it.
    // Simulates the lengths of every padding.
    #[test]
    fn decodes_base64_with_or_without_padding() {
        for (encoded, decoded) in [
            ("", ""),
            ("YQ==", "a"),
            ("YQ", "a"),
            ("YWI=", "ab"),
            ("YWI", "ab"),
            ("YWJj", "abc"),
        ] {
            assert_eq!(
                decode(encoded.as_bytes()).as_deref(),
                Some(decoded.as_bytes()),
                "{encoded}"
            );
        }
        for encoded in ["Y", "YQ=", "YQ===", "YWI==", "=", "YQ==YQ=="] {
            assert_eq!(decode(encoded.as_bytes()), None, "{encoded}");
        }
    }
}
