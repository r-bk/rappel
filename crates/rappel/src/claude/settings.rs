use std::{
    env,
    ffi::OsString,
    fs::{self, DirBuilder, OpenOptions, Permissions},
    io::{self, ErrorKind, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

use rustix::fs::{Access, access};
use serde_json::{Map, Value, json};

use rappel_store::ClaudeStore;

use crate::{
    claude::{
        CONFIG_VARIABLE, config_dir, quoted,
        report::{RUNTIME_VARIABLE, store_path},
    },
    errors::CommandError,
};

const SETTINGS: &str = "settings.json";
const PROGRAM: &str = "claude";
const REPORT: &str = " claude report || true";
const STATUS_LINE: &str = "statusLine";
const HOOKS: &str = "hooks";
const EVENTS: [&str; 5] = [
    "SubagentStart",
    "SubagentStop",
    "TeammateIdle",
    "SessionStart",
    "SessionEnd",
];
const NEW_MODE: u32 = 0o600;
const DIR_MODE: u32 = 0o700;

#[derive(Debug, PartialEq)]
enum Problem {
    StatusLine,
    Shape(String),
}

pub struct Found {
    pub settings: Option<PathBuf>,
    pub store: Option<PathBuf>,
}

struct Edited {
    path: PathBuf,
    text: String,
    mode: u32,
}

pub fn print() -> Result<(), CommandError<'static>> {
    let settings = fresh(&command(&own_path()?)?);
    crate::print(&format!("{:#}\n", Value::Object(settings)))
}

pub fn install() -> Result<(), CommandError<'static>> {
    if !installed(env::var_os("PATH")) {
        return CommandError::ClaudeAbsent.into();
    }
    let command = command(&own_path()?)?;
    rewrite(&settings_path()?, |settings| add(settings, &command))
}

pub fn found() -> Result<Found, CommandError<'static>> {
    let edited = edit(&settings_path()?, without_ours)?;
    Ok(Found {
        settings: edited.map(|edited| edited.path),
        store: store_path(env::var_os(RUNTIME_VARIABLE)).filter(|path| path.exists()),
    })
}

pub fn uninstall() -> Result<(), CommandError<'static>> {
    rewrite(&settings_path()?, without_ours)?;
    match store_path(env::var_os(RUNTIME_VARIABLE)) {
        Some(path) => ClaudeStore::remove(&path)
            .map_err(|error| CommandError::ClaudeStoreUnremoved { path, error }),
        None => Ok(()),
    }
}

fn without_ours(settings: &mut Map<String, Value>) -> Result<(), Problem> {
    remove(settings);
    Ok(())
}

fn settings_path() -> Result<PathBuf, CommandError<'static>> {
    match config_dir(env::var_os(CONFIG_VARIABLE), env::var_os("HOME")) {
        Some(dir) => Ok(dir.join(SETTINGS)),
        None => CommandError::ClaudeNoHome.into(),
    }
}

fn own_path() -> Result<PathBuf, CommandError<'static>> {
    env::current_exe().map_err(|error| CommandError::ClaudeUnplaced { error })
}

fn command(rappel: &Path) -> Result<String, CommandError<'static>> {
    match rappel.to_str() {
        Some(path) => Ok(format!("{}{REPORT}", quoted(path))),
        None => CommandError::ClaudeUnnamed {
            path: rappel.to_path_buf(),
        }
        .into(),
    }
}

fn installed(path: Option<OsString>) -> bool {
    path.is_some_and(|path| {
        env::split_paths(&path).any(|dir| {
            let file = dir.join(PROGRAM);
            fs::metadata(&file).is_ok_and(|meta| meta.is_file())
                && access(&file, Access::EXEC_OK).is_ok()
        })
    })
}

fn rewrite(
    path: &Path,
    change: impl FnOnce(&mut Map<String, Value>) -> Result<(), Problem>,
) -> Result<(), CommandError<'static>> {
    match edit(path, change)? {
        Some(edited) => write(&edited.path, &edited.text, edited.mode),
        None => Ok(()),
    }
}

fn edit(
    path: &Path,
    change: impl FnOnce(&mut Map<String, Value>) -> Result<(), Problem>,
) -> Result<Option<Edited>, CommandError<'static>> {
    let unreadable = |error| CommandError::ClaudeSettingsUnreadable {
        path: path.to_path_buf(),
        error,
    };
    let (target, old) = match read(path).map_err(unreadable)? {
        Some((target, bytes, mode)) => (target, Some((bytes, mode))),
        None => (path.to_path_buf(), None),
    };
    let broken = |problem| CommandError::ClaudeSettingsBroken {
        path: target.clone(),
        problem,
    };
    let mut settings = match &old {
        Some((bytes, _)) => match serde_json::from_slice(bytes) {
            Ok(Value::Object(settings)) => settings,
            Ok(_) => return Err(broken("it is not a JSON object".to_owned())),
            Err(error) => return Err(broken(error.to_string())),
        },
        None => Map::new(),
    };
    let before = settings.clone();
    change(&mut settings).map_err(|problem| match problem {
        Problem::StatusLine => CommandError::ClaudeStatusLineTaken {
            path: target.clone(),
        },
        Problem::Shape(problem) => broken(problem),
    })?;
    Ok((settings != before).then(|| Edited {
        path: target,
        text: format!("{:#}\n", Value::Object(settings)),
        mode: old.map_or(NEW_MODE, |(_, mode)| mode),
    }))
}

fn read(path: &Path) -> io::Result<Option<(PathBuf, Vec<u8>, u32)>> {
    let target = match fs::canonicalize(path) {
        Ok(target) => target,
        Err(error)
            if error.kind() == ErrorKind::NotFound && fs::symlink_metadata(path).is_err() =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let bytes = fs::read(&target)?;
    let mode = fs::metadata(&target)?.permissions().mode() & 0o7777;
    Ok(Some((target, bytes, mode)))
}

fn write(path: &Path, text: &str, mode: u32) -> Result<(), CommandError<'static>> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temporary = path.with_file_name(format!(".{name}.{}", std::process::id()));
    let written = path
        .parent()
        .map_or(Ok(()), |dir| {
            DirBuilder::new().recursive(true).mode(DIR_MODE).create(dir)
        })
        .and_then(|()| {
            OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(mode)
                .open(&temporary)
        })
        .and_then(|mut file| {
            file.set_permissions(Permissions::from_mode(mode))?;
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    written.map_err(|error| {
        let _ = fs::remove_file(&temporary);
        CommandError::ClaudeSettingsUnwritten {
            path: path.to_path_buf(),
            error,
        }
    })
}

fn handler(command: &str) -> Value {
    json!({"type": "command", "command": command})
}

fn group(command: &str) -> Value {
    json!({"hooks": [handler(command)]})
}

fn fresh(command: &str) -> Map<String, Value> {
    let hooks = EVENTS.map(|event| (event.to_owned(), Value::Array(vec![group(command)])));
    let mut settings = Map::new();
    settings.insert(STATUS_LINE.to_owned(), handler(command));
    settings.insert(HOOKS.to_owned(), Value::Object(hooks.into_iter().collect()));
    settings
}

fn add(settings: &mut Map<String, Value>, command: &str) -> Result<(), Problem> {
    match settings.get_mut(STATUS_LINE) {
        None => {
            settings.insert(STATUS_LINE.to_owned(), handler(command));
        }
        Some(Value::Object(line)) if is_ours(line) => {
            line.insert("command".to_owned(), Value::from(command));
        }
        Some(_) => return Err(Problem::StatusLine),
    }
    let hooks = settings
        .entry(HOOKS)
        .or_insert_with(|| Value::Object(Map::new()));
    let Value::Object(hooks) = hooks else {
        return Err(Problem::Shape("its hooks are not a JSON object".to_owned()));
    };
    for event in EVENTS {
        let groups = hooks
            .entry(event)
            .or_insert_with(|| Value::Array(Vec::new()));
        let Value::Array(groups) = groups else {
            return Err(Problem::Shape(format!("its {event} hooks are not a list")));
        };
        strip(groups);
        groups.push(group(command));
    }
    Ok(())
}

fn remove(settings: &mut Map<String, Value>) {
    let line = settings.get(STATUS_LINE).and_then(Value::as_object);
    if line.is_some_and(is_ours) {
        settings.shift_remove(STATUS_LINE);
    }
    let Some(Value::Object(hooks)) = settings.get_mut(HOOKS) else {
        return;
    };
    let mut emptied = false;
    for event in EVENTS {
        if let Some(Value::Array(groups)) = hooks.get_mut(event)
            && strip(groups)
            && groups.is_empty()
        {
            hooks.shift_remove(event);
            emptied = true;
        }
    }
    if emptied && hooks.is_empty() {
        settings.shift_remove(HOOKS);
    }
}

fn strip(groups: &mut Vec<Value>) -> bool {
    let mut stripped = false;
    groups.retain_mut(|group| {
        let Some(Value::Array(handlers)) = group.get_mut(HOOKS) else {
            return true;
        };
        let count = handlers.len();
        handlers.retain(|handler| !handler.as_object().is_some_and(is_ours));
        let ours = handlers.len() < count;
        stripped |= ours;
        !(ours && handlers.is_empty())
    });
    stripped
}

fn is_ours(handler: &Map<String, Value>) -> bool {
    handler.get("type").and_then(Value::as_str) == Some("command")
        && handler
            .get("command")
            .and_then(Value::as_str)
            .is_some_and(is_report)
}

fn is_report(command: &str) -> bool {
    command
        .strip_suffix(REPORT)
        .and_then(unquoted)
        .is_some_and(|path| Path::new(&path).is_absolute())
}

fn unquoted(text: &str) -> Option<String> {
    let mut plain = String::new();
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        match character {
            '\'' => loop {
                match characters.next()? {
                    '\'' => break,
                    quoted => plain.push(quoted),
                }
            },
            '\\' => plain.push(characters.next()?),
            _ => return None,
        }
    }
    Some(plain)
}

#[cfg(test)]
mod tests {
    use std::{
        ffi::OsStr,
        os::unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, symlink},
        },
    };

    use super::*;

    const RAPPEL: &str = "'/home/me/.local/bin/rappel' claude report || true";
    const MOVED: &str = "'/opt/rappel/rappel' claude report || true";

    fn scratch(case: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rappel-claude-settings-{}-{case}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn parsed(text: &str) -> Map<String, Value> {
        match serde_json::from_str(text).unwrap() {
            Value::Object(settings) => settings,
            other => panic!("{other} is not an object"),
        }
    }

    fn added(text: &str, command: &str) -> Result<String, Problem> {
        let mut settings = parsed(text);
        add(&mut settings, command).map(|()| format!("{:#}", Value::Object(settings)))
    }

    fn removed(text: &str) -> String {
        let mut settings = parsed(text);
        remove(&mut settings);
        format!("{:#}", Value::Object(settings))
    }

    fn pretty(text: &str) -> String {
        format!("{:#}", serde_json::from_str::<Value>(text).unwrap())
    }

    fn ours(command: &str) -> String {
        let hooks = format!(r#"[{{"hooks":[{{"type":"command","command":"{command}"}}]}}]"#);
        format!(
            r#""statusLine":{{"type":"command","command":"{command}"}},"hooks":{{"SubagentStart":{hooks},"SubagentStop":{hooks},"TeammateIdle":{hooks},"SessionStart":{hooks},"SessionEnd":{hooks}}}"#
        )
    }

    // Exercises the command of the hooks and of the status line.
    // Simulates rappel in a plain path, in one with a quote and spaces,
    // and in one that is not UTF-8, which JSON cannot hold.
    #[test]
    fn names_rappel_by_its_path_in_single_quotes() {
        assert_eq!(
            command(Path::new("/home/me/.local/bin/rappel")).unwrap(),
            RAPPEL
        );
        // A quote goes outside the single quotes, and the command is still
        // one of rappel.
        let odd = command(Path::new("/home/me/it's mine/rappel")).unwrap();
        assert_eq!(odd, r"'/home/me/it'\''s mine/rappel' claude report || true");
        assert!(is_report(&odd));
        // A path that is not UTF-8 has no command.
        let bytes = OsStr::from_bytes(b"/home/\xff/rappel");
        assert!(matches!(
            command(Path::new(bytes)),
            Err(CommandError::ClaudeUnnamed { .. })
        ));
    }

    // Exercises which commands count as rappel's, the only ones that
    // install replaces and uninstall removes.
    // Simulates the commands of rappel at two paths, and commands of
    // other programs: one without quotes, one with a relative path, one
    // with text outside the quotes, one with another subcommand, one
    // without || true, and one with more after it.
    #[test]
    fn takes_only_the_commands_of_rappel_as_its_own() {
        assert!(is_report(RAPPEL));
        assert!(is_report(MOVED));
        for command in [
            "/home/me/.local/bin/rappel claude report || true",
            "'rappel' claude report || true",
            "'/bin/sh' -c x; '/x/rappel' claude report || true",
            "'/x/rappel' claude install || true",
            "'/x/rappel' claude report",
            "'/x/rappel' claude report || true; rm -rf ~",
            "'/x/rappel claude report || true",
            "",
        ] {
            assert!(!is_report(command), "{command}");
        }
        // A handler of another type is not rappel's either.
        let http = parsed(&format!(r#"{{"type":"http","command":"{RAPPEL}"}}"#));
        assert!(!is_ours(&http));
    }

    // Exercises install on settings without anything of rappel.
    // Simulates a user who has no settings yet, and one with settings of
    // their own, a hook of their own on SubagentStart and on another
    // event.
    #[test]
    fn adds_the_status_line_and_the_hooks() {
        // Empty settings take the status line and a group for each event,
        // which rappel claude prints.
        assert_eq!(
            added("{}", RAPPEL).unwrap(),
            pretty(&format!("{{{}}}", ours(RAPPEL)))
        );
        assert_eq!(parsed(&added("{}", RAPPEL).unwrap()), fresh(RAPPEL));
        // Other settings and hooks stay in their order, and the group of
        // rappel goes after the user's.
        let own = r#"{"theme":"dark","hooks":{"Stop":[{"hooks":[{"type":"command","command":"say done"}]}],"SubagentStart":[{"matcher":"Explore","hooks":[{"type":"command","command":"log"}]}]},"env":{"A":"1"}}"#;
        let group = format!(r#"{{"hooks":[{{"type":"command","command":"{RAPPEL}"}}]}}"#);
        assert_eq!(
            added(own, RAPPEL).unwrap(),
            pretty(&format!(
                r#"{{"theme":"dark","hooks":{{"Stop":[{{"hooks":[{{"type":"command","command":"say done"}}]}}],"SubagentStart":[{{"matcher":"Explore","hooks":[{{"type":"command","command":"log"}}]}},{group}],"SubagentStop":[{group}],"TeammateIdle":[{group}],"SessionStart":[{group}],"SessionEnd":[{group}]}},"env":{{"A":"1"}},"statusLine":{{"type":"command","command":"{RAPPEL}"}}}}"#
            ))
        );
    }

    // Exercises install over an earlier install.
    // Simulates rappel installed again from the same path, from another
    // path after it moved, and a status line of rappel with a padding
    // that the user set.
    #[test]
    fn replaces_the_hooks_of_an_earlier_install() {
        // The same rappel again changes nothing.
        let once = added("{}", RAPPEL).unwrap();
        assert_eq!(added(&once, RAPPEL).unwrap(), once);
        // A rappel that moved takes the place of the old one, with no
        // second group.
        assert_eq!(added(&once, MOVED).unwrap(), added("{}", MOVED).unwrap());
        // The status line of rappel keeps the user's padding.
        let padded =
            format!(r#"{{"statusLine":{{"type":"command","command":"{RAPPEL}","padding":2}}}}"#);
        let moved = parsed(&added(&padded, MOVED).unwrap());
        assert_eq!(
            moved[STATUS_LINE],
            json!({"type": "command", "command": MOVED, "padding": 2})
        );
    }

    // Exercises the settings that install refuses to change.
    // Simulates a status line of another program, one that is not an
    // object, hooks that are not an object, and hooks of an event that
    // are not a list.
    #[test]
    fn refuses_settings_it_cannot_take() {
        let other = r#"{"statusLine":{"type":"command","command":"~/.claude/statusline.sh"}}"#;
        assert_eq!(added(other, RAPPEL), Err(Problem::StatusLine));
        assert_eq!(
            added(r#"{"statusLine":null}"#, RAPPEL),
            Err(Problem::StatusLine)
        );
        assert_eq!(
            added(r#"{"hooks":[]}"#, RAPPEL),
            Err(Problem::Shape("its hooks are not a JSON object".to_owned()))
        );
        assert_eq!(
            added(r#"{"hooks":{"SubagentStop":{}}}"#, RAPPEL),
            Err(Problem::Shape(
                "its SubagentStop hooks are not a list".to_owned()
            ))
        );
    }

    // Exercises uninstall.
    // Simulates settings with the hooks of rappel at two paths, a group
    // where a hook of the user sits next to rappel's, hooks of the user
    // on another event, a status line of another program, settings
    // without anything of rappel, and an uninstall run twice.
    #[test]
    fn removes_only_what_is_rappels() {
        // Settings that only rappel filled become empty again.
        assert_eq!(removed(&added("{}", RAPPEL).unwrap()), "{}");
        // The user's hooks stay, even in a group with rappel's, and so do
        // a status line of another program and hooks rappel cannot read.
        let mixed = format!(
            r#"{{"statusLine":{{"type":"command","command":"jq ."}},"hooks":{{"SubagentStart":[{{"hooks":[{{"type":"command","command":"{RAPPEL}"}},{{"type":"command","command":"log"}}]}},{{"hooks":[{{"type":"command","command":"{MOVED}"}}]}}],"SubagentStop":[{{"hooks":[{{"type":"command","command":"{RAPPEL}"}}]}}],"Stop":[{{"hooks":[{{"type":"command","command":"say done"}}]}}],"TeammateIdle":"odd","SessionEnd":[{{"hooks":[{{"type":"command","command":"{RAPPEL}"}}]}}]}}}}"#
        );
        let once = removed(&mixed);
        assert_eq!(
            once,
            pretty(
                r#"{"statusLine":{"type":"command","command":"jq ."},"hooks":{"SubagentStart":[{"hooks":[{"type":"command","command":"log"}]}],"Stop":[{"hooks":[{"type":"command","command":"say done"}]}],"TeammateIdle":"odd"}}"#
            )
        );
        // A second uninstall changes nothing more.
        assert_eq!(removed(&once), once);
        // Lists and hooks that the user left empty stay.
        let empty = r#"{"hooks":{"SubagentStart":[]}}"#;
        assert_eq!(removed(empty), pretty(empty));
    }

    // Exercises the search for Claude Code.
    // Simulates a PATH with a directory that is missing, one with a claude
    // that cannot run, and one with a claude that can, and no PATH.
    #[test]
    fn looks_for_claude_in_path() {
        let dir = scratch("path");
        let (stale, runs) = (dir.join("stale"), dir.join("runs"));
        fs::create_dir_all(&stale).unwrap();
        fs::create_dir_all(&runs).unwrap();
        // A claude that cannot run is not Claude Code.
        fs::write(stale.join(PROGRAM), "").unwrap();
        fs::set_permissions(stale.join(PROGRAM), Permissions::from_mode(0o644)).unwrap();
        let path = |dirs: &[&Path]| Some(env::join_paths(dirs).unwrap());
        assert!(!installed(path(&[&dir.join("missing"), &stale])));
        // One that can run, in a later directory, is.
        fs::write(runs.join(PROGRAM), "").unwrap();
        fs::set_permissions(runs.join(PROGRAM), Permissions::from_mode(0o755)).unwrap();
        assert!(installed(path(&[&stale, &runs])));
        // A directory named claude is not.
        fs::create_dir_all(dir.join(PROGRAM)).unwrap();
        assert!(!installed(path(&[&dir])));
        assert!(!installed(None));
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises the file that install and uninstall write.
    // Simulates a user without settings and without a config directory,
    // settings kept through a link into a dotfiles directory with a mode
    // of their own, an install that changes nothing, an uninstall run
    // twice, and settings that do not parse.
    #[test]
    fn rewrites_the_settings_in_place() {
        let dir = scratch("rewrite");
        let config = dir.join(".claude");
        let path = config.join(SETTINGS);
        let install = |path: &Path| rewrite(path, |settings| add(settings, RAPPEL));
        let uninstall = |path: &Path| {
            rewrite(path, |settings| {
                remove(settings);
                Ok(())
            })
        };
        // Uninstall without settings writes nothing.
        uninstall(&path).unwrap();
        assert!(!config.exists());
        // Install makes the directory and a file that only the user reads.
        install(&path).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            added("{}", RAPPEL).unwrap() + "\n"
        );
        assert_eq!(fs::metadata(&config).unwrap().mode() & 0o777, 0o700);
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        // Settings behind a link are written where the link points, with
        // their mode, and the link stays.
        let dotfiles = dir.join("dotfiles");
        fs::create_dir_all(&dotfiles).unwrap();
        let kept = dotfiles.join("claude.json");
        fs::write(&kept, "{\n  \"theme\": \"dark\"\n}\n").unwrap();
        fs::set_permissions(&kept, Permissions::from_mode(0o640)).unwrap();
        fs::remove_file(&path).unwrap();
        symlink(&kept, &path).unwrap();
        install(&path).unwrap();
        assert!(
            fs::symlink_metadata(&path)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::metadata(&kept).unwrap().mode() & 0o777, 0o640);
        let installed = fs::read_to_string(&kept).unwrap();
        assert!(installed.starts_with("{\n  \"theme\": \"dark\",\n  \"statusLine\""));
        // An install that changes nothing leaves the file as it is.
        let inode = fs::metadata(&kept).unwrap().ino();
        install(&path).unwrap();
        assert_eq!(fs::metadata(&kept).unwrap().ino(), inode);
        // Uninstall gives the settings back, and no temporary file stays.
        uninstall(&path).unwrap();
        assert_eq!(
            fs::read_to_string(&kept).unwrap(),
            "{\n  \"theme\": \"dark\"\n}\n"
        );
        let mut names: Vec<_> = fs::read_dir(&dotfiles)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["claude.json"]);
        // A second uninstall leaves the file as it is.
        let inode = fs::metadata(&kept).unwrap().ino();
        uninstall(&path).unwrap();
        assert_eq!(fs::metadata(&kept).unwrap().ino(), inode);
        // Settings that do not parse, or that are not an object, are left
        // alone.
        for text in ["{\"theme\": ", "[]"] {
            fs::write(&kept, text).unwrap();
            assert!(matches!(
                install(&path),
                Err(CommandError::ClaudeSettingsBroken { path, .. })
                    if path == fs::canonicalize(&kept).unwrap()
            ));
            assert_eq!(fs::read_to_string(&kept).unwrap(), text);
        }
        // A link that points nowhere is not replaced by a file.
        fs::remove_file(&kept).unwrap();
        assert!(matches!(
            install(&path),
            Err(CommandError::ClaudeSettingsUnreadable { .. })
        ));
        assert!(
            fs::symlink_metadata(&path)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises a status line of another program in the file.
    // Simulates the settings of a user who has their own status line.
    #[test]
    fn leaves_the_file_of_another_status_line_alone() {
        let dir = scratch("taken");
        let path = dir.join(SETTINGS);
        let text = r#"{"statusLine":{"type":"command","command":"jq ."}}"#;
        fs::write(&path, text).unwrap();
        let installed = rewrite(&path, |settings| add(settings, RAPPEL));
        assert!(matches!(
            installed,
            Err(CommandError::ClaudeStatusLineTaken { .. })
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        fs::remove_dir_all(&dir).unwrap();
    }
}
