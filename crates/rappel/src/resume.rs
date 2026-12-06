use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use rustix::{
    process::geteuid,
    rand::{GetRandomFlags, getrandom},
};
use sha2::{Digest, Sha256};

const TOKEN_LENGTH: usize = 32;
const TOKEN_CHARACTERS: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const MAC: &[u8] = b":mac=";
const MAC_LENGTH: usize = 64;
const WINDOW: u64 = 60;
const LONGEST: usize = 4096;
const MOST_ELEMENTS: usize = 64;
const KEYS: [&str; 7] = ["pid", "time", "mac", "argv", "cwd", "clear", "need"];
const SESSION_FIELD: usize = 3;
const START_FIELD: usize = 19;
const UID_LINE: &str = "Uid:";
const EFFECTIVE: usize = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub owner: u32,
    pub started: u64,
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

pub struct Records {
    token: String,
    user: u32,
    record: Option<Record>,
    times: HashMap<u32, u64>,
}

impl Records {
    pub fn new() -> Option<Records> {
        let user = geteuid().as_raw();
        if user == 0 {
            tracing::info!("rappel runs as root, so programs cannot tell it how to resume them");
            return None;
        }
        let mut bytes = [0; TOKEN_LENGTH];
        if let Err(error) = getrandom(&mut bytes, GetRandomFlags::empty()) {
            tracing::warn!(%error, "the kernel gives no random bytes for a token, so programs in the tab cannot tell rappel how to resume them");
            return None;
        }
        Some(Records {
            token: token(bytes),
            user,
            record: None,
            times: HashMap::new(),
        })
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

    pub fn watched(&self) -> Option<(u32, u64)> {
        self.record
            .as_ref()
            .map(|record| (record.owner, record.started))
    }

    pub fn take_report(&mut self, body: &[u8], shell: u32) -> bool {
        let (before, user) = (self.owner(), self.user);
        self.apply(body, shell, now(), &|pid| owner_of(pid, shell, user));
        self.owner() != before
    }

    pub fn owner_exited(&mut self, pid: u32) {
        if self.owner() == Some(pid) {
            tracing::info!(pid, "the program that a tab would resume exited");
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
            Some(Change::Set { command, directory }) => {
                owner(pid).map(|found| (command, directory, found))
            }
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
        tracing::info!(pid, "a program in a tab tells rappel how to resume it");
        let reported = directory.is_some();
        self.record = Some(Record {
            owner: pid,
            started: found.started,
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
    directory: Option<PathBuf>,
}

pub fn started(pid: u32) -> Option<u64> {
    stat_of(pid)?.get(START_FIELD)?.parse().ok()
}

fn owner_of(pid: u32, shell: u32, user: u32) -> Option<Owner> {
    let fields = stat_of(pid)?;
    let alive = fields
        .first()
        .is_some_and(|state| state != "Z" && state != "X");
    let session = fields.get(SESSION_FIELD)?.parse::<u32>().ok()?;
    let started = fields.get(START_FIELD)?.parse().ok()?;
    let ours = user_of(pid)? == user;
    (alive && ours && session == shell).then(|| Owner {
        started,
        directory: fs::read_link(format!("/proc/{pid}/cwd")).ok(),
    })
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
    let ids = status.lines().find_map(|line| line.strip_prefix(UID_LINE))?;
    ids.split_whitespace().nth(EFFECTIVE)?.parse().ok()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn token(bytes: [u8; TOKEN_LENGTH]) -> String {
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
    let control = |character: char| matches!(character, '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}');
    (!text.contains(control)).then_some(text)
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

#[cfg(test)]
mod tests {
    use std::path::Path;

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
            record: None,
            times: HashMap::new(),
        }
    }

    fn alive(pid: u32) -> Option<Owner> {
        (pid != 4).then(|| Owner {
            started: u64::from(pid) * 10,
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
        records.owner_exited(8);
        assert_eq!(records.owner(), Some(9));
        records.owner_exited(9);
        assert_eq!(records.record(), None);
    }

    // Exercises the check of the owner against the processes of the
    // machine.
    // Simulates the shell of a tab, which leads a session of its own, this
    // test process in its own session, and a pid that no process has.
    #[test]
    fn takes_an_owner_only_in_the_session_of_the_tab() {
        // The shell of a tab is in the session that its pid names.
        let env = [("SHELL", "/bin/sh"), ("PATH", "/usr/bin:/bin")];
        let size = rappel_pty::Size { cols: 80, rows: 24 };
        let shell = rappel_pty::Shell::spawn(
            env.map(|(name, value)| (name.into(), value.into())),
            size,
            None,
            "xterm-256color",
            None,
        )
        .unwrap();
        assert!(owner_of(shell.pid(), shell.pid(), geteuid().as_raw()).is_some());
        drop(shell);
        let me = std::process::id();
        let user = geteuid().as_raw();
        let stat = fs::read(format!("/proc/{me}/stat")).unwrap();
        let session: u32 = stat_fields(&stat).unwrap()[SESSION_FIELD].parse().unwrap();
        // In its own session and of its user, the process is an owner.
        let found = owner_of(me, session, user).unwrap();
        assert_eq!(found.directory, std::env::current_dir().ok());
        // In another session, or of another user, it is not.
        assert!(owner_of(me, session + 1, user).is_none());
        assert!(owner_of(me, session, user + 1).is_none());
        // A pid past the kernel's limit names no process.
        assert!(owner_of(u32::MAX, session, user).is_none());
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
