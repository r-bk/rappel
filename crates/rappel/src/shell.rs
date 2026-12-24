use std::{
    ffi::OsString,
    fs::{self, DirBuilder},
    io,
    os::unix::fs::DirBuilderExt,
    path::Path,
};

use clap::ValueEnum;

const BASH: &str = include_str!("shell/rappel.bash");
const ZSH: &str = include_str!("shell/rappel.zsh");
const BASH_START: &str = "bashrc";
const BASH_FILES: [(&str, &str); 2] = [
    (BASH_START, include_str!("shell/bashrc")),
    ("rappel.bash", BASH),
];
const ZSH_FILES: [(&str, &str); 2] = [
    (".zshenv", include_str!("shell/zshenv")),
    ("rappel.zsh", ZSH),
];
const FILES: &str = "shell";
const RCFILE_OPTION: &str = "--rcfile";
const ZDOTDIR: &str = "ZDOTDIR";
const KEPT_ZDOTDIR: &str = "RAPPEL_ZDOTDIR";
const SYSTEM_ZSHENV: [&str; 2] = ["/etc/zshenv", "/etc/zsh/zshenv"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum IntegratedShell {
    Bash,
    Zsh,
}

impl IntegratedShell {
    fn of(program: &Path) -> Option<IntegratedShell> {
        match program.file_name()?.to_str()? {
            "bash" => Some(IntegratedShell::Bash),
            "zsh" => Some(IntegratedShell::Zsh),
            _ => None,
        }
    }

    fn files(self) -> &'static [(&'static str, &'static str)] {
        match self {
            IntegratedShell::Bash => &BASH_FILES,
            IntegratedShell::Zsh => &ZSH_FILES,
        }
    }
}

pub fn script(shell: IntegratedShell) -> &'static str {
    match shell {
        IntegratedShell::Bash => BASH,
        IntegratedShell::Zsh => ZSH,
    }
}

pub fn integrate(env: &mut Vec<(OsString, OsString)>, dir: Option<&Path>) -> Vec<OsString> {
    integrate_beside(&SYSTEM_ZSHENV.map(Path::new), env, dir)
}

fn integrate_beside(
    system: &[&Path],
    env: &mut Vec<(OsString, OsString)>,
    dir: Option<&Path>,
) -> Vec<OsString> {
    let Some(shell) = IntegratedShell::of(&rappel_pty::program(env)) else {
        return Vec::new();
    };
    let Some(dir) = dir.map(|dir| dir.join(FILES)) else {
        tracing::info!(
            "XDG_RUNTIME_DIR names no directory, so the shell starts without the integration"
        );
        return Vec::new();
    };
    let own = env
        .iter()
        .find(|(name, value)| name == ZDOTDIR && Path::new(value) != dir)
        .map(|(_, value)| value.clone());
    if shell == IntegratedShell::Zsh
        && own.is_none()
        && let Some(path) = system.iter().find(|path| names_zdotdir(path))
    {
        tracing::info!(path = %path.display(), "this file names ZDOTDIR, so zsh starts without the integration");
        return Vec::new();
    }
    if let Err(error) = write(&dir, shell.files()) {
        tracing::warn!(path = %dir.display(), %error, "rappel cannot write the files of the shell integration, so the shell starts without it");
        return Vec::new();
    }
    match shell {
        IntegratedShell::Bash => vec![RCFILE_OPTION.into(), dir.join(BASH_START).into()],
        IntegratedShell::Zsh => {
            env.retain(|(name, _)| name != ZDOTDIR && name != KEPT_ZDOTDIR);
            env.extend(own.map(|own| (KEPT_ZDOTDIR.into(), own)));
            env.push((ZDOTDIR.into(), dir.into()));
            Vec::new()
        }
    }
}

fn names_zdotdir(path: &Path) -> bool {
    let text = fs::read(path).unwrap_or_default();
    String::from_utf8_lossy(&text)
        .lines()
        .any(|line| !line.trim_start().starts_with('#') && line.contains(ZDOTDIR))
}

fn write(dir: &Path, files: &[(&str, &str)]) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    for (name, text) in files {
        let path = dir.join(name);
        if fs::read(&path).is_ok_and(|kept| kept == text.as_bytes()) {
            continue;
        }
        let new = dir.join(format!("{name}.{}", std::process::id()));
        fs::write(&new, text)?;
        fs::rename(new, path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        os::{fd::BorrowedFd, unix::fs::MetadataExt},
        path::PathBuf,
        time::{Duration, Instant},
    };

    use rappel_pty::{Output, Shell, Size};
    use rustix::event::{PollFd, PollFlags, Timespec, poll};

    use super::*;

    const SIZE: Size = Size {
        cols: 200,
        rows: 24,
        width: 2000,
        height: 480,
    };
    const TIMEOUT: Duration = Duration::from_secs(10);
    const PROMPT_START: &str = "\x1b]133;A\x07";
    const PROMPT_END: &str = "\x1b]133;B\x07";
    const DIRECTORY: &str = "\x1b]7;";

    type Env = Vec<(OsString, OsString)>;

    // Makes an empty directory that holds the home and the runtime
    // directory of a test.
    fn root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("rappel-shell-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("home")).unwrap();
        root
    }

    fn env(program: &Path, root: &Path) -> Env {
        let path = std::env::var_os("PATH").unwrap_or_default();
        vec![
            ("SHELL".into(), program.into()),
            ("HOME".into(), root.join("home").into()),
            ("PATH".into(), path),
        ]
    }

    fn value(env: &Env, name: &str) -> Option<OsString> {
        let mut values = env.iter().filter(|(other, _)| other == name);
        let value = values.next().map(|(_, value)| value.clone());
        assert!(values.next().is_none(), "{name} is set twice");
        value
    }

    fn find(program: &str) -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path)
            .map(|dir| dir.join(program))
            .find(|candidate| candidate.is_file())
    }

    fn ready(fd: BorrowedFd<'_>, flags: PollFlags, deadline: Instant) -> bool {
        let left = deadline.saturating_duration_since(Instant::now());
        let timeout = Timespec::try_from(left).unwrap();
        let mut fds = [PollFd::new(&fd, flags)];
        poll(&mut fds, Some(&timeout)).unwrap() > 0
    }

    // Reads what the shell prints up to the end of its next prompt, which
    // only the integration marks.
    fn prompt(shell: &Shell) -> String {
        let deadline = Instant::now() + TIMEOUT;
        let (mut seen, mut buf) = (Vec::new(), [0; 4096]);
        loop {
            let text = String::from_utf8_lossy(&seen).into_owned();
            if text.contains(PROMPT_END) {
                return text;
            }
            assert!(
                ready(shell.master(), PollFlags::IN, deadline),
                "no marked prompt in {text:?}"
            );
            match shell.read(&mut buf).unwrap() {
                Output::Bytes(n) => seen.extend_from_slice(&buf[..n]),
                Output::Empty => {}
                Output::Closed => panic!("the shell ended in {text:?}"),
            }
        }
    }

    fn run(shell: &Shell, line: &str) -> String {
        let line = format!("{line}\r");
        let mut rest = line.as_bytes();
        let deadline = Instant::now() + TIMEOUT;
        while !rest.is_empty() {
            assert!(ready(shell.master(), PollFlags::OUT, deadline));
            rest = &rest[shell.write(rest).unwrap()..];
        }
        prompt(shell)
    }

    // Starts the shell as a new tab does, and checks that each prompt has
    // its marks and tells the directory once, and that the end of a
    // command tells its status.
    fn start(mut env: Env, root: &Path) -> Shell {
        let args = integrate(&mut env, Some(&root.join("run")));
        let home = root.join("home");
        let shell = Shell::spawn(env, SIZE, Some(&home), "xterm-rappel", None, &args).unwrap();
        for seen in [prompt(&shell), run(&shell, "")] {
            assert_eq!(seen.matches(PROMPT_START).count(), 1, "{seen:?}");
            assert_eq!(seen.matches(DIRECTORY).count(), 1, "{seen:?}");
        }
        let seen = run(&shell, "false");
        assert!(seen.contains("\x1b]133;D;1\x07"), "{seen:?}");
        shell
    }

    // Exercises the shell integration that rappel loads into bash.
    // Simulates a user whose ~/.bashrc rejects unset variables and sets a
    // prompt and a variable, and one whose ~/.bashrc loads the script too,
    // as it had to before.
    #[test]
    fn bash_loads_the_integration_after_the_bashrc_of_the_user() {
        let Some(bash) = find("bash") else {
            return;
        };
        let root = root("bash");
        let bashrc = root.join("home/.bashrc");
        // The file of the user is read, and the shell is no login shell,
        // as without the integration.
        fs::write(&bashrc, "set -u\nPS1='$ '\nown=read\n").unwrap();
        let shell = start(env(&bash, &root), &root);
        assert!(!run(&shell, "").contains("unbound"));
        let line = "echo \"<$own|$(type -t ssh)|$(shopt -q login_shell || echo no login)>\"";
        let seen = run(&shell, line);
        assert!(seen.contains("<read|function|no login>"), "{seen:?}");
        // The script loaded twice still sends everything once.
        fs::write(root.join("home/script"), BASH).unwrap();
        fs::write(&bashrc, "PS1='$ '\nsource ~/script\n").unwrap();
        start(env(&bash, &root), &root);
        // Without a ~/.bashrc bash starts with the script alone.
        fs::remove_file(&bashrc).unwrap();
        start(env(&bash, &root), &root);
        fs::remove_dir_all(&root).unwrap();
    }

    // Exercises the shell integration that rappel loads into zsh. Runs
    // only where zsh is installed.
    // Simulates a user with startup files in the home directory, one whose
    // ~/.zshenv moves them with ZDOTDIR, one whose desktop session sets
    // ZDOTDIR, and one whose .zshrc loads the script too.
    #[test]
    fn zsh_loads_the_integration_and_gets_its_zdotdir_back() {
        let Some(zsh) = find("zsh") else {
            return;
        };
        let root = root("zsh");
        let (home, moved) = (root.join("home"), root.join("home/moved"));
        fs::create_dir(&moved).unwrap();
        // Skip the compinit of Ubuntu's global zshrc, which stops to ask
        // about insecure directories on some machines.
        let skip = "skip_global_compinit=1\n";
        let zshrc = |own: &str| format!("PS1='$ '\nown={own}\n");
        let ask = "echo \"<$own|$(whence -w ssh)|${ZDOTDIR-unset}|${RAPPEL_ZDOTDIR-unset}>\"";
        fs::write(home.join(".zshenv"), skip).unwrap();
        fs::write(home.join(".zshrc"), zshrc("home")).unwrap();
        fs::write(moved.join(".zshrc"), zshrc("moved")).unwrap();
        // Files in the home directory are read, and ZDOTDIR stays unset.
        let shell = start(env(&zsh, &root), &root);
        let seen = run(&shell, ask);
        assert!(
            seen.contains("<home|ssh: function|unset|unset>"),
            "{seen:?}"
        );
        // A ~/.zshenv that sets ZDOTDIR leads to the .zshrc there.
        let to_moved = format!("{skip}ZDOTDIR=~/moved\n");
        fs::write(home.join(".zshenv"), to_moved).unwrap();
        let shell = start(env(&zsh, &root), &root);
        let seen = run(&shell, ask);
        let wanted = format!("<moved|ssh: function|{}|unset>", moved.display());
        assert!(seen.contains(&wanted), "{seen:?}");
        // So does a ZDOTDIR in the environment, whose .zshenv is read in
        // place of the one in the home directory.
        fs::remove_file(home.join(".zshenv")).unwrap();
        fs::write(moved.join(".zshenv"), skip).unwrap();
        let mut vars = env(&zsh, &root);
        vars.push((ZDOTDIR.into(), moved.clone().into()));
        let shell = start(vars, &root);
        let seen = run(&shell, ask);
        assert!(seen.contains(&wanted), "{seen:?}");
        // The script loaded twice still sends everything once.
        fs::write(home.join(".zshenv"), skip).unwrap();
        fs::write(home.join("script"), ZSH).unwrap();
        fs::write(home.join(".zshrc"), "PS1='$ '\nsource ~/script\n").unwrap();
        start(env(&zsh, &root), &root);
        fs::remove_dir_all(&root).unwrap();
    }

    // Exercises what rappel changes to start a shell with the integration.
    // Simulates shells that have a script and one that has none, a rappel
    // started from a zsh of its own, a system whose zshenv moves the
    // startup files, one without a runtime directory, and one whose
    // directory cannot hold the files.
    #[test]
    fn changes_only_what_the_shell_needs() {
        let root = root("env");
        let (run, files) = (root.join("run"), root.join("run/shell"));
        let started = |program: &str, vars: &[(&str, &Path)], dir: Option<&Path>| {
            let mut env = env(Path::new(program), &root);
            env.extend(
                vars.iter()
                    .map(|&(name, value)| (name.into(), value.into())),
            );
            let before = env.clone();
            let args = integrate_beside(&[], &mut env, dir);
            (args, env == before, env)
        };
        // A shell without a script starts as it is, and nothing is written.
        let (args, same, _) = started("/usr/bin/fish", &[], Some(&run));
        assert!(args.is_empty() && same && !run.exists());
        // bash gets an option, and its environment stays.
        let (args, same, _) = started("/bin/bash", &[], Some(&run));
        assert_eq!(
            args,
            [OsString::from("--rcfile"), files.join("bashrc").into()]
        );
        assert!(same);
        // The files are the user's alone, and stay when nothing changed.
        assert_eq!(fs::metadata(&files).unwrap().mode() & 0o777, 0o700);
        let inode = || fs::metadata(files.join("bashrc")).unwrap().ino();
        let first = inode();
        started("bash", &[], Some(&run));
        assert_eq!(inode(), first);
        // Those of another version are written again.
        fs::write(files.join("rappel.bash"), "exit\n").unwrap();
        started("bash", &[], Some(&run));
        assert_eq!(fs::read_to_string(files.join("rappel.bash")).unwrap(), BASH);
        // zsh gets ZDOTDIR, and the user's own beside it.
        let (args, _, env) = started("/bin/zsh", &[], Some(&run));
        assert!(args.is_empty());
        assert_eq!(value(&env, ZDOTDIR), Some(files.clone().into()));
        assert_eq!(value(&env, KEPT_ZDOTDIR), None);
        let own = [(ZDOTDIR, Path::new("/own"))];
        let (_, _, env) = started("/bin/zsh", &own, Some(&run));
        assert_eq!(value(&env, ZDOTDIR), Some(files.clone().into()));
        assert_eq!(value(&env, KEPT_ZDOTDIR), Some("/own".into()));
        // rappel's own directory is never the user's, or its .zshenv would
        // read itself.
        let left = [(ZDOTDIR, files.as_path()), (KEPT_ZDOTDIR, files.as_path())];
        let (_, _, env) = started("/bin/zsh", &left, Some(&run));
        assert_eq!(value(&env, KEPT_ZDOTDIR), None);
        // A system file that names ZDOTDIR may keep rappel's value and never
        // set the user's, so zsh starts as it is, but a comment is none.
        let system = root.join("home/system");
        let beside = |text: &str, program: &str, own: Option<&str>| {
            fs::write(&system, text).unwrap();
            let mut vars = self::env(Path::new(program), &root);
            vars.extend(own.map(|own| (ZDOTDIR.into(), own.into())));
            let before = vars.clone();
            let missing = root.join("missing");
            let args = integrate_beside(&[&missing, &system], &mut vars, Some(&run));
            (args, vars == before)
        };
        let moves = "export ZDOTDIR=${ZDOTDIR:-$HOME/.config/zsh}\n";
        assert_eq!(beside(moves, "zsh", None), (Vec::new(), true));
        assert!(!beside("  # ZDOTDIR is unset\n", "zsh", None).1);
        // A ZDOTDIR in the environment is given back, and bash ignores the
        // file.
        assert!(!beside(moves, "zsh", Some("/own")).1);
        assert_eq!(beside(moves, "bash", None).0.len(), 2);
        // Without a directory, or with a file in its place, the shell
        // starts as it is.
        let blocked = root.join("home/file");
        fs::write(&blocked, "").unwrap();
        for dir in [None, Some(blocked.as_path())] {
            for program in ["bash", "zsh"] {
                let (args, same, _) = started(program, &[], dir);
                assert!(args.is_empty() && same, "{program} {dir:?}");
            }
        }
        fs::remove_dir_all(&root).unwrap();
    }
}
