use std::{
    env,
    ffi::OsString,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    time::SystemTime,
};

const UNSAFE_CRATE_MANIFEST: &str = "crates/rappel-unsafe/Cargo.toml";
const FUZZ_DIR: &str = "crates/rappel-vt/fuzz";
const FUZZ_MANIFEST: &str = "crates/rappel-vt/fuzz/Cargo.toml";
const FUZZ_LOCK: &str = "crates/rappel-vt/fuzz/Cargo.lock";
const FUZZ_TARGET: &str = "terminal";
const EXEMPT_DIRS: [&str; 2] = ["fixtures", "snapshots"];
const ASCII_EXEMPT_FILES: [&str; 1] = ["THIRD_PARTY_NOTICES.md"];
const DESKTOP_FILE: &str = "crates/rappel/data/io.rbk.rappel.desktop";
const SERVICE_FILE: &str = "crates/rappel/data/dbus-1/io.rbk.rappel.service";
const UNIT_FILE: &str = "crates/rappel/data/systemd/app-io.rbk.rappel.service";
const APP_ICON: &str = "crates/rappel/data/icons/io.rbk.rappel.svg";
const SYMBOLIC_ICON: &str = "crates/rappel/data/icons/io.rbk.rappel-symbolic.svg";
const ICON_THEME: &str = "icons/hicolor";
const LAUNCHERS: [&str; 2] = ["cargo", "rustup"];

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.as_slice() {
        [cmd] if cmd == "check" => check(),
        [cmd, filters @ ..] if cmd == "harness" => harness(filters),
        [cmd] if cmd == "install-dev" => install_dev(),
        [cmd] if cmd == "uninstall-dev" => uninstall_dev(),
        [cmd, options @ ..] if cmd == "fuzz" => fuzz(options),
        _ => Err(
            "usage: cargo xtask <check|harness [filter...]|install-dev|uninstall-dev|fuzz [option...]>"
                .to_string(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("xtask: {err}");
            ExitCode::FAILURE
        }
    }
}

fn check() -> Result<(), String> {
    let root = workspace_root();
    let files = repo_files(&root)?;
    step("fmt", || {
        run(cargo(&root).args(["fmt", "--all", "--check"]))?;
        run(cargo(&root).args(["fmt", "--manifest-path", FUZZ_MANIFEST, "--check"]))
    })?;
    step("imports", || check_imports(&root))?;
    step("toml", || check_toml(&root, &files))?;
    step("ascii", || check_ascii(&root, &files))?;
    step("lints", || check_lints(&root, &files))?;
    step("deny", || run_deny(&root))?;
    step("fuzz lock", || check_fuzz_lock(&root))?;
    step("clippy", || {
        run(cargo(&root).args([
            "clippy",
            "--locked",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ]))?;
        run(cargo(&root).args([
            "clippy",
            "--locked",
            "--workspace",
            "--all-targets",
            "--all-features",
            "--",
            "-D",
            "warnings",
        ]))?;
        run(cargo(&root).args([
            "clippy",
            "--locked",
            "--manifest-path",
            FUZZ_MANIFEST,
            "--all-targets",
            "--no-default-features",
            "--",
            "-D",
            "warnings",
        ]))
    })?;
    step("test", || {
        run(cargo(&root).args(["test", "--locked", "--workspace"]))?;
        run(cargo(&root).args(["test", "--locked", "--workspace", "--all-features"]))
    })?;
    eprintln!("xtask: check passed");
    Ok(())
}

fn harness(filters: &[String]) -> Result<(), String> {
    let root = workspace_root();
    run(cargo(&root)
        .args(["test", "--locked", "--workspace", "--"])
        .args(filters)
        .args(["--ignored", "--test-threads=1"]))
}

fn install_dev() -> Result<(), String> {
    let root = workspace_root();
    run(cargo(&root).args(["build", "--locked", "--release", "-p", "rappel"]))?;
    let xtask = env::current_exe().map_err(|err| format!("cannot find xtask's binary: {err}"))?;
    let build = release_binary(&xtask)
        .filter(|binary| binary.is_absolute() && binary.is_file())
        .ok_or_else(|| format!("no release build of rappel next to {}", xtask.display()))?;
    let data = data_home(env::var_os("XDG_DATA_HOME"), env::var_os("HOME"))?;
    let bin = bin_home(env::var_os("HOME"))?;
    let running = running_shell(Path::new("/proc"), std::os::unix::process::parent_id());
    let files = completion_files(&data, env::var_os("BASH_COMPLETION_USER_DIR"));
    let scripts = completion_scripts(&build, files, running.as_deref())?;
    let services = data.join("dbus-1/services");
    let new_services = !services.is_dir();
    for path in install_files(&root, &build, &data, &bin, scripts)? {
        eprintln!("xtask: installed {}", path.display());
    }
    let unit = Path::new(UNIT_FILE)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    run(Command::new("systemctl").args(["--user", "daemon-reload"]))?;
    run(Command::new("systemctl").args(["--user", "enable", &unit]))?;
    eprintln!(
        "xtask: a rappel that runs keeps its build until `rappel restart`, or \
         `systemctl --user restart {unit}` for one older than that command"
    );
    if new_services {
        eprintln!(
            "xtask: {} is new, and a session bus that does not watch it starts \
             rappel only after the next login",
            services.display()
        );
    }
    let in_path =
        env::var_os("PATH").is_some_and(|path| env::split_paths(&path).any(|dir| dir == bin));
    if !in_path {
        eprintln!(
            "xtask: {} is not in PATH, so a shell does not find rappel",
            bin.display()
        );
    }
    Ok(())
}

fn install_files(
    root: &Path,
    build: &Path,
    data: &Path,
    bin: &Path,
    scripts: Vec<(PathBuf, String)>,
) -> Result<Vec<PathBuf>, String> {
    let binary = bin.join("rappel");
    let mut files = Vec::new();
    for (file, key, dest) in data_files(data) {
        let template =
            fs::read_to_string(root.join(file)).map_err(|err| format!("{file}: {err}"))?;
        files.push((dest, with_program(&template, key, &binary)?));
    }
    for (file, dest) in icon_files(data) {
        let icon = fs::read_to_string(root.join(file)).map_err(|err| format!("{file}: {err}"))?;
        files.push((dest, icon));
    }
    files.extend(scripts);
    fs::create_dir_all(bin).map_err(|err| format!("{}: {err}", bin.display()))?;
    let copy = bin.join(".rappel.xtask");
    if let Err(err) = fs::copy(build, &copy).and_then(|_| fs::rename(&copy, &binary)) {
        let _ = fs::remove_file(&copy);
        return Err(format!("{}: {err}", binary.display()));
    }
    let mut installed = vec![binary];
    for (dest, text) in files {
        if let Some(dir) = dest.parent() {
            fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
        }
        fs::write(&dest, text).map_err(|err| format!("{}: {err}", dest.display()))?;
        installed.push(dest);
    }
    touch_icon_theme(data);
    Ok(installed)
}

fn uninstall_dev() -> Result<(), String> {
    let data = data_home(env::var_os("XDG_DATA_HOME"), env::var_os("HOME"))?;
    let bin = bin_home(env::var_os("HOME"))?;
    let unit = Path::new(UNIT_FILE)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let installed = data_files(&data).any(|(file, _, dest)| file == UNIT_FILE && dest.is_file());
    if installed {
        run(Command::new("systemctl").args(["--user", "disable", &unit]))?;
    }
    let rappel = bin.join("rappel");
    if rappel.is_file()
        && let Err(err) = run(Command::new(&rappel).args(["claude", "uninstall"]))
    {
        eprintln!("xtask: {err}, so the settings of Claude Code may still name rappel");
    }
    let scripts: Vec<PathBuf> = completion_files(&data, env::var_os("BASH_COMPLETION_USER_DIR"))
        .map(|(_, dest)| dest)
        .collect();
    for path in remove_files(&data, &bin, &scripts)? {
        eprintln!("xtask: removed {}", path.display());
    }
    run(Command::new("systemctl").args(["--user", "daemon-reload"]))?;
    eprintln!(
        "xtask: a rappel that runs keeps running until it quits or \
         `systemctl --user stop {unit}`"
    );
    Ok(())
}

fn remove_files(data: &Path, bin: &Path, scripts: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut removed = Vec::new();
    for path in installed_paths(data, bin, scripts) {
        match fs::remove_file(&path) {
            Ok(()) => removed.push(path),
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(format!("{}: {err}", path.display())),
        }
    }
    let icons: Vec<PathBuf> = icon_files(data).map(|(_, dest)| dest).collect();
    if removed.iter().any(|path| icons.contains(path)) {
        touch_icon_theme(data);
    }
    Ok(removed)
}

fn touch_icon_theme(data: &Path) {
    let theme = data.join(ICON_THEME);
    let touched = fs::File::open(&theme).and_then(|dir| dir.set_modified(SystemTime::now()));
    if let Err(err) = touched {
        eprintln!(
            "xtask: {}: {err}, so GNOME Shell may miss the change of icons",
            theme.display()
        );
    }
}

fn installed_paths(data: &Path, bin: &Path, scripts: &[PathBuf]) -> Vec<PathBuf> {
    let mut paths = vec![bin.join("rappel")];
    paths.extend(data_files(data).map(|(_, _, dest)| dest));
    paths.extend(icon_files(data).map(|(_, dest)| dest));
    paths.extend_from_slice(scripts);
    paths
}

fn completion_files(
    data: &Path,
    bash_dirs: Option<OsString>,
) -> impl Iterator<Item = (&'static str, PathBuf)> {
    let bash = bash_dirs
        .and_then(|dirs| env::split_paths(&dirs).next())
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(|| data.join("bash-completion"));
    [
        ("bash", bash.join("completions/rappel.bash")),
        ("fish", data.join("fish/vendor_completions.d/rappel.fish")),
    ]
    .into_iter()
}

fn running_shell(proc: &Path, parent: u32) -> Option<String> {
    let mut pid = parent;
    loop {
        let dir = proc.join(pid.to_string());
        let comm = fs::read_to_string(dir.join("comm")).ok()?;
        let name = comm.trim_end_matches('\n');
        if !LAUNCHERS.contains(&name) {
            return Some(name.to_string());
        }
        let stat = fs::read_to_string(dir.join("stat")).ok()?;
        let (_, fields) = stat.rsplit_once(')')?;
        pid = fields.split_whitespace().nth(1)?.parse().ok()?;
    }
}

fn completion_scripts(
    build: &Path,
    files: impl Iterator<Item = (&'static str, PathBuf)>,
    running: Option<&str>,
) -> Result<Vec<(PathBuf, String)>, String> {
    files
        .filter(|(shell, _)| running == Some(*shell))
        .map(|(shell, dest)| Ok((dest, completion_script(build, shell)?)))
        .collect()
}

fn completion_script(build: &Path, shell: &str) -> Result<String, String> {
    let output = Command::new(build)
        .args(["completions", shell])
        .stderr(Stdio::inherit())
        .output()
        .map_err(|err| format!("{}: {err}", build.display()))?;
    if !output.status.success() {
        return Err(format!(
            "`{} completions {shell}` failed: {}",
            build.display(),
            output.status
        ));
    }
    String::from_utf8(output.stdout)
        .map_err(|err| format!("`{} completions {shell}`: {err}", build.display()))
}

fn data_files(data: &Path) -> impl Iterator<Item = (&'static str, &'static str, PathBuf)> {
    [
        (DESKTOP_FILE, "Exec", "applications"),
        (SERVICE_FILE, "Exec", "dbus-1/services"),
        (UNIT_FILE, "ExecStart", "systemd/user"),
    ]
    .into_iter()
    .map(|(file, key, dir)| {
        let name = Path::new(file).file_name().unwrap_or_default();
        (file, key, data.join(dir).join(name))
    })
}

fn icon_files(data: &Path) -> impl Iterator<Item = (&'static str, PathBuf)> {
    [
        (APP_ICON, "scalable/apps"),
        (SYMBOLIC_ICON, "symbolic/apps"),
    ]
    .into_iter()
    .map(|(file, dir)| {
        let name = Path::new(file).file_name().unwrap_or_default();
        (file, data.join(ICON_THEME).join(dir).join(name))
    })
}

fn fuzz(options: &[String]) -> Result<(), String> {
    let root = workspace_root();
    let installed = nightly_cargo(&root)
        .args(["fuzz", "--version"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !installed {
        return Err(
            "cargo-fuzz needs the nightly toolchain; run `rustup toolchain install nightly \
             --profile minimal` and `cargo install --locked cargo-fuzz`"
                .to_string(),
        );
    }
    let dict = root.join(FUZZ_DIR).join(format!("{FUZZ_TARGET}.dict"));
    run(nightly_cargo(&root)
        .args(["fuzz", "run", "--fuzz-dir", FUZZ_DIR, FUZZ_TARGET, "--"])
        .arg(format!("-dict={}", dict.display()))
        .args(options))
}

fn nightly_cargo(root: &Path) -> Command {
    let mut cmd = Command::new("rustup");
    cmd.current_dir(root).args(["run", "nightly", "cargo"]);
    cmd
}

fn release_binary(xtask: &Path) -> Option<PathBuf> {
    Some(xtask.parent()?.parent()?.join("release").join("rappel"))
}

fn data_home(xdg_data_home: Option<OsString>, home: Option<OsString>) -> Result<PathBuf, String> {
    match (xdg_data_home, home) {
        (Some(dir), _) if Path::new(&dir).is_absolute() => Ok(PathBuf::from(dir)),
        (_, Some(home)) => Ok(Path::new(&home).join(".local").join("share")),
        _ => Err("neither XDG_DATA_HOME nor HOME is set".to_string()),
    }
}

fn bin_home(home: Option<OsString>) -> Result<PathBuf, String> {
    home.map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .map(|home| home.join(".local").join("bin"))
        .ok_or_else(|| "HOME is not set to an absolute path".to_string())
}

fn with_program(text: &str, key: &str, binary: &Path) -> Result<String, String> {
    let path = binary
        .to_str()
        .filter(|path| {
            path.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/._+-".contains(&b))
        })
        .ok_or_else(|| {
            format!(
                "{} would need quoting in the installed files; build in a plainer path",
                binary.display()
            )
        })?;
    let prefix = format!("{key}=");
    let lines: Vec<String> = text
        .lines()
        .map(|line| match line.strip_prefix(&prefix) {
            Some(command) => {
                let args = command.split_once(' ').map_or("", |(_, args)| args);
                let space = if args.is_empty() { "" } else { " " };
                format!("{prefix}{path}{space}{args}")
            }
            None => line.to_string(),
        })
        .collect();
    Ok(lines.join("\n") + "\n")
}

fn step(name: &str, f: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    eprintln!("xtask: {name}");
    f().map_err(|err| format!("{name}: {err}"))
}

fn workspace_root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir.parent().unwrap_or(manifest_dir).to_path_buf()
}

fn cargo(root: &Path) -> Command {
    let mut cmd = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cmd.current_dir(root);
    cmd
}

fn run(cmd: &mut Command) -> Result<(), String> {
    let line = command_line(cmd);
    let status = cmd
        .status()
        .map_err(|err| format!("cannot run `{line}`: {err}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{line}` failed: {status}"))
    }
}

fn command_line(cmd: &Command) -> String {
    let program = Path::new(cmd.get_program())
        .file_name()
        .unwrap_or(cmd.get_program())
        .to_string_lossy()
        .into_owned();
    cmd.get_args().fold(program, |mut line, arg| {
        line.push(' ');
        line.push_str(&arg.to_string_lossy());
        line
    })
}

fn repo_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let output = Command::new("git")
        .current_dir(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .stderr(Stdio::inherit())
        .output()
        .map_err(|err| format!("cannot run git: {err}"))?;
    if !output.status.success() {
        return Err(format!("git ls-files failed: {}", output.status));
    }
    let mut files: Vec<PathBuf> = output
        .stdout
        .split(|&b| b == 0)
        .filter(|name| !name.is_empty())
        .map(|name| PathBuf::from(String::from_utf8_lossy(name).into_owned()))
        .collect();
    files.sort();
    files.dedup();
    Ok(files)
}

fn is_exempt(file: &Path) -> bool {
    file.components()
        .any(|c| EXEMPT_DIRS.iter().any(|dir| c.as_os_str() == *dir))
}

fn is_ascii_exempt(file: &Path) -> bool {
    is_exempt(file)
        || ASCII_EXEMPT_FILES
            .iter()
            .any(|name| file == Path::new(name))
}

fn read_file(root: &Path, file: &Path) -> Result<Option<Vec<u8>>, String> {
    let path = root.join(file);
    if path.is_dir() {
        return Ok(None);
    }
    match fs::read(&path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("{}: {err}", file.display())),
    }
}

fn check_ascii(root: &Path, files: &[PathBuf]) -> Result<(), String> {
    let mut found = Vec::new();
    for file in files.iter().filter(|file| !is_ascii_exempt(file)) {
        let Some(bytes) = read_file(root, file)? else {
            continue;
        };
        for (line, col) in non_ascii(&bytes) {
            found.push(format!("{}:{line}:{col}", file.display()));
        }
    }
    if found.is_empty() {
        Ok(())
    } else {
        Err(format!("non-ASCII bytes at\n  {}", found.join("\n  ")))
    }
}

fn non_ascii(bytes: &[u8]) -> Vec<(usize, usize)> {
    if bytes.contains(&0) {
        return Vec::new();
    }
    bytes
        .split(|&b| b == b'\n')
        .enumerate()
        .filter_map(|(n, line)| {
            line.iter()
                .position(|b| !b.is_ascii())
                .map(|col| (n + 1, col + 1))
        })
        .collect()
}

fn check_lints(root: &Path, files: &[PathBuf]) -> Result<(), String> {
    let mut found = Vec::new();
    for file in files.iter().filter(|file| is_crate_manifest(file)) {
        let Some(bytes) = read_file(root, file)? else {
            continue;
        };
        if !forbids_unsafe_code(&String::from_utf8_lossy(&bytes)) {
            found.push(file.display().to_string());
        }
    }
    if found.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "only {UNSAFE_CRATE_MANIFEST} may skip `[lints] workspace = true`, and a crate \
             with a workspace of its own sets `unsafe_code = \"forbid\"` under `[lints.rust]`; \
             missing in\n  {}",
            found.join("\n  ")
        ))
    }
}

fn is_crate_manifest(file: &Path) -> bool {
    file.file_name().is_some_and(|name| name == "Cargo.toml")
        && file != Path::new("Cargo.toml")
        && file != Path::new(UNSAFE_CRATE_MANIFEST)
        && !is_exempt(file)
}

fn forbids_unsafe_code(manifest: &str) -> bool {
    let mut table = String::new();
    let (mut inherits, mut own_workspace, mut forbids) = (false, false, false);
    for line in manifest.lines() {
        let line: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        if line.starts_with('[') {
            own_workspace |= line == "[workspace]";
            table = line;
        } else if table == "[lints]" && line == "workspace=true" {
            inherits = true;
        } else if table == "[lints.rust]" && line == "unsafe_code=\"forbid\"" {
            forbids = true;
        }
    }
    inherits || (own_workspace && forbids)
}

fn check_imports(root: &Path) -> Result<(), String> {
    let installed = nightly_cargo(root)
        .args(["fmt", "--version"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !installed {
        return Err(
            "nightly rustfmt is not installed; run `rustup toolchain install nightly \
             --profile minimal --component rustfmt`"
                .to_string(),
        );
    }
    let merge = ["--", "--config", "imports_granularity=Crate"];
    run(nightly_cargo(root)
        .args(["fmt", "--all", "--check"])
        .args(merge))?;
    run(nightly_cargo(root)
        .args(["fmt", "--manifest-path", FUZZ_MANIFEST, "--check"])
        .args(merge))
}

fn check_toml(root: &Path, files: &[PathBuf]) -> Result<(), String> {
    let installed = Command::new("taplo")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !installed {
        return Err("taplo is not installed; run `cargo install --locked taplo-cli`".to_string());
    }
    let status = Command::new("taplo")
        .current_dir(root)
        .env("RUST_LOG", "warn")
        .args(["fmt", "--check"])
        .args(toml_files(files).filter(|file| root.join(file).is_file()))
        .status()
        .map_err(|err| format!("cannot run taplo: {err}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("run `taplo fmt` to format the TOML files".to_string())
    }
}

fn toml_files(files: &[PathBuf]) -> impl Iterator<Item = &PathBuf> {
    files
        .iter()
        .filter(|file| file.extension().is_some_and(|ext| ext == "toml") && !is_exempt(file))
}

fn run_deny(root: &Path) -> Result<(), String> {
    let installed = cargo(root)
        .args(["deny", "--version"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !installed {
        return Err(
            "cargo-deny is not installed; run `cargo install --locked cargo-deny`".to_string(),
        );
    }
    run(cargo(root).args(["deny", "--locked", "check"]))?;
    run(cargo(root).args([
        "deny",
        "--manifest-path",
        FUZZ_MANIFEST,
        "--locked",
        "check",
    ]))
}

#[derive(Debug, Default)]
struct LockedPackage {
    name: String,
    version: String,
    deps: Vec<String>,
}

fn locked_packages(lock: &str) -> Vec<LockedPackage> {
    let mut packages: Vec<LockedPackage> = Vec::new();
    let mut in_deps = false;
    for line in lock.lines().map(str::trim) {
        if line == "[[package]]" {
            packages.push(LockedPackage::default());
            in_deps = false;
            continue;
        }
        let Some(package) = packages.last_mut() else {
            continue;
        };
        if in_deps {
            in_deps = line != "]";
            if in_deps {
                package.deps.push(line.trim_matches(['"', ',']).to_string());
            }
        } else if let Some(name) = quoted_value(line, "name") {
            package.name = name.to_string();
        } else if let Some(version) = quoted_value(line, "version") {
            package.version = version.to_string();
        } else {
            in_deps = line == "dependencies = [";
        }
    }
    packages
}

fn quoted_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    line.strip_prefix(key)?
        .trim_start()
        .strip_prefix('=')?
        .trim()
        .strip_prefix('"')?
        .strip_suffix('"')
}

fn dependency_tree<'a>(packages: &'a [LockedPackage], root: &str) -> Vec<&'a LockedPackage> {
    let mut seen = Vec::new();
    let mut queue: Vec<usize> = packages
        .iter()
        .position(|package| package.name == root)
        .into_iter()
        .collect();
    while let Some(index) = queue.pop() {
        if seen.contains(&index) {
            continue;
        }
        seen.push(index);
        for dep in &packages[index].deps {
            let mut words = dep.split_whitespace();
            let (name, version) = (words.next(), words.next());
            queue.extend(packages.iter().position(|package| {
                Some(package.name.as_str()) == name
                    && version.is_none_or(|version| package.version == version)
            }));
        }
    }
    seen.sort();
    seen.into_iter().map(|index| &packages[index]).collect()
}

fn unmatched_versions(fuzz: &str, main: &str) -> Result<Vec<String>, String> {
    let (fuzz, main) = (locked_packages(fuzz), locked_packages(main));
    let fuzz = dependency_tree(&fuzz, "rappel-vt");
    let main = dependency_tree(&main, "rappel-vt");
    if fuzz.is_empty() || main.is_empty() {
        return Err("a lockfile does not hold rappel-vt".to_string());
    }
    Ok(fuzz
        .iter()
        .filter(|package| {
            !main
                .iter()
                .any(|other| other.name == package.name && other.version == package.version)
        })
        .map(|package| {
            let versions: Vec<&str> = main
                .iter()
                .filter(|other| other.name == package.name)
                .map(|other| other.version.as_str())
                .collect();
            format!(
                "{} {}, which Cargo.lock has at {}",
                package.name,
                package.version,
                if versions.is_empty() {
                    "no version".to_string()
                } else {
                    versions.join(" and ")
                }
            )
        })
        .collect())
}

fn check_fuzz_lock(root: &Path) -> Result<(), String> {
    let read =
        |file: &str| fs::read_to_string(root.join(file)).map_err(|err| format!("{file}: {err}"));
    let found = unmatched_versions(&read(FUZZ_LOCK)?, &read("Cargo.lock")?)?;
    if found.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{FUZZ_LOCK} locks dependencies of rappel-vt at versions that Cargo.lock does not; \
             move each with `cargo update --manifest-path {FUZZ_MANIFEST} -p <name>@<version> \
             --precise <version in Cargo.lock>`:\n  {}",
            found.join("\n  ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    // Exercises the directory that install-dev writes the desktop file to.
    // Simulates the XDG base directory rules: XDG_DATA_HOME when it is an
    // absolute path, ~/.local/share otherwise.
    #[test]
    fn finds_the_data_home() {
        // An absolute XDG_DATA_HOME wins.
        let found = data_home(Some("/data".into()), Some("/home/u".into())).unwrap();
        assert_eq!(found, Path::new("/data"));
        // A relative or missing one falls back to HOME.
        let found = data_home(Some("data".into()), Some("/home/u".into())).unwrap();
        assert_eq!(found, Path::new("/home/u/.local/share"));
        let found = data_home(None, Some("/home/u".into())).unwrap();
        assert_eq!(found, Path::new("/home/u/.local/share"));
        // Without either there is nowhere to install.
        assert!(data_home(None, None).is_err());
    }

    // Exercises the directory that install-dev copies rappel to.
    // Simulates the XDG base directory spec, which names ~/.local/bin for
    // the user's programs, with an absolute, a relative and no HOME.
    #[test]
    fn finds_the_bin_home() {
        // An absolute HOME holds the directory.
        let found = bin_home(Some("/home/u".into())).unwrap();
        assert_eq!(found, Path::new("/home/u/.local/bin"));
        // A relative or missing one gives no path for the installed files.
        assert!(bin_home(Some("u".into())).is_err());
        assert!(bin_home(None).is_err());
    }

    // Exercises the paths of the completion scripts.
    // Simulates the defaults of bash-completion and fish, and a
    // BASH_COMPLETION_USER_DIR with one directory, with two, empty, and
    // relative.
    #[test]
    fn finds_the_completion_files() {
        let found = |dirs: Option<&str>| -> Vec<(&str, PathBuf)> {
            completion_files(Path::new("/data"), dirs.map(OsString::from)).collect()
        };
        let fish = (
            "fish",
            PathBuf::from("/data/fish/vendor_completions.d/rappel.fish"),
        );
        // bash-completion looks in the data directory by default.
        let default = (
            "bash",
            PathBuf::from("/data/bash-completion/completions/rappel.bash"),
        );
        assert_eq!(found(None), [default.clone(), fish.clone()]);
        // The first directory of BASH_COMPLETION_USER_DIR takes its place.
        let first = ("bash", PathBuf::from("/b/completions/rappel.bash"));
        assert_eq!(found(Some("/b")), [first.clone(), fish.clone()]);
        assert_eq!(found(Some("/b:/c")), [first, fish.clone()]);
        // An empty or a relative one keeps the default.
        assert_eq!(found(Some("")), [default.clone(), fish.clone()]);
        assert_eq!(found(Some("b")), [default, fish]);
    }

    // Exercises finding the shell that runs install-dev.
    // Simulates the processes above xtask in a temporary /proc: cargo,
    // run by the cargo proxy of rustup, run by fish, which a login bash
    // started; then a cargo whose parent is gone, and a cargo that systemd
    // runs.
    #[test]
    fn finds_the_running_shell() {
        let dir = env::temp_dir().join(format!("rappel-xtask-proc-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let process = |pid: u32, name: &str, parent: u32| {
            let entry = dir.join(pid.to_string());
            fs::create_dir_all(&entry).unwrap();
            fs::write(entry.join("comm"), format!("{name}\n")).unwrap();
            let stat = format!("{pid} ({name}) S {parent} {pid} {pid} 0 -1");
            fs::write(entry.join("stat"), stat).unwrap();
        };
        // xtask's parent is cargo, then the proxy, then fish and bash.
        process(40, "cargo", 30);
        process(30, "cargo", 20);
        process(20, "fish", 10);
        process(10, "bash", 1);
        // The first process that is no launcher is the shell.
        assert_eq!(running_shell(&dir, 40).as_deref(), Some("fish"));
        // A launcher whose parent is gone has no shell above it.
        process(50, "cargo", 60);
        assert_eq!(running_shell(&dir, 50), None);
        // Above a cargo that systemd runs there is systemd, no shell.
        process(70, "cargo", 1);
        process(1, "systemd", 0);
        assert_eq!(running_shell(&dir, 70).as_deref(), Some("systemd"));
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises the scripts that install-dev takes from the build.
    // Simulates a build that prints its arguments, as echo does, run from
    // bash, from fish, from zsh and from no shell, and a build that fails.
    #[test]
    fn takes_the_script_of_the_running_shell_from_the_build() {
        let data = Path::new("/data");
        let echo = Path::new("/bin/echo");
        let scripts = |build: &Path, running: Option<&str>| {
            completion_scripts(build, completion_files(data, None), running)
        };
        // bash and fish each get their own script, from the arguments
        // that name the command and the shell.
        let bash = data.join("bash-completion/completions/rappel.bash");
        let fish = data.join("fish/vendor_completions.d/rappel.fish");
        assert_eq!(
            scripts(echo, Some("bash")).unwrap(),
            [(bash, "completions bash\n".to_string())]
        );
        assert_eq!(
            scripts(echo, Some("fish")).unwrap(),
            [(fish, "completions fish\n".to_string())]
        );
        // Another shell, or none, gets no script and runs no build.
        assert!(
            scripts(Path::new("/nonexistent"), Some("zsh"))
                .unwrap()
                .is_empty()
        );
        assert!(scripts(Path::new("/nonexistent"), None).unwrap().is_empty());
        // A build that fails, or that cannot run, fails the install.
        assert!(scripts(Path::new("/bin/false"), Some("bash")).is_err());
        assert!(scripts(Path::new("/nonexistent"), Some("fish")).is_err());
    }

    // Exercises the files that install-dev writes after the build.
    // Simulates a release build and a home without the target directories,
    // under a temporary directory, installed twice, as a second install-dev
    // does after a new build. The icons go into the hicolor theme of the
    // data directory unchanged, and an install that replaces them updates
    // the modification time of the theme's directory, which GNOME Shell
    // read long ago.
    #[test]
    fn installs_a_copy_of_the_build_and_points_the_files_at_it() {
        let dir = env::temp_dir().join(format!("rappel-xtask-install-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (build, data, bin) = (dir.join("build/rappel"), dir.join("data"), dir.join("bin"));
        let binary = bin.join("rappel");
        // A build that cargo made executable.
        fs::create_dir_all(dir.join("build")).unwrap();
        fs::write(&build, "first").unwrap();
        fs::set_permissions(&build, fs::Permissions::from_mode(0o755)).unwrap();
        // The completion scripts of both shells.
        let scripts: Vec<(PathBuf, String)> = completion_files(&data, None)
            .map(|(shell, dest)| (dest, format!("{shell} script")))
            .collect();
        let dests: Vec<PathBuf> = scripts.iter().map(|(dest, _)| dest.clone()).collect();
        // The copy comes first, then the files of the data directory, and
        // the scripts last.
        let installed = install_files(&workspace_root(), &build, &data, &bin, scripts).unwrap();
        assert_eq!(installed, installed_paths(&data, &bin, &dests));
        assert_eq!(installed[0], binary);
        // The copy holds the build and stays executable.
        assert_eq!(fs::read(&binary).unwrap(), b"first");
        let mode = fs::metadata(&binary).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        // Every command line of every file starts the copy.
        let program = format!("{}", binary.display());
        for (_, key, dest) in data_files(&data) {
            let text = fs::read_to_string(&dest).unwrap();
            let prefix = format!("{key}=");
            let commands: Vec<&str> = text
                .lines()
                .filter_map(|line| line.strip_prefix(&prefix))
                .collect();
            assert!(!commands.is_empty(), "{}", dest.display());
            for command in commands {
                let args = command.strip_prefix(&program).unwrap();
                assert!(args.is_empty() || args.starts_with(' '), "{command}");
            }
        }
        // The icons are copies of the tracked ones, in the hicolor theme.
        let icons: Vec<PathBuf> = icon_files(&data).map(|(_, dest)| dest).collect();
        assert_eq!(
            icons,
            [
                data.join("icons/hicolor/scalable/apps/io.rbk.rappel.svg"),
                data.join("icons/hicolor/symbolic/apps/io.rbk.rappel-symbolic.svg"),
            ]
        );
        for (file, dest) in icon_files(&data) {
            let tracked = fs::read(workspace_root().join(file)).unwrap();
            assert_eq!(fs::read(&dest).unwrap(), tracked, "{}", dest.display());
        }
        // Each script holds what the build printed for its shell.
        for (shell, dest) in completion_files(&data, None) {
            let script = fs::read_to_string(&dest).unwrap();
            assert_eq!(script, format!("{shell} script"), "{}", dest.display());
        }
        // The theme's directory gets an old modification time.
        let theme = data.join(ICON_THEME);
        set_old_time(&theme);
        // A new build replaces the copy, and no temporary file stays.
        fs::write(&build, "second").unwrap();
        install_files(&workspace_root(), &build, &data, &bin, Vec::new()).unwrap();
        assert_eq!(fs::read(&binary).unwrap(), b"second");
        assert_eq!(fs::read_dir(&bin).unwrap().count(), 1);
        // The install updated the time of the theme's directory, although
        // it only replaced files in its subdirectories.
        assert!(modified(&theme) > SystemTime::UNIX_EPOCH);
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises finding the release build of rappel.
    // Simulates xtask run by cargo from a target directory, with and
    // without a target triple, which cargo uses for both builds alike.
    #[test]
    fn finds_the_release_build_beside_xtask() {
        // The release profile sits beside xtask's debug one.
        assert_eq!(
            release_binary(Path::new("/w/target/debug/xtask")).unwrap(),
            Path::new("/w/target/release/rappel")
        );
        // A target triple adds a level that both builds share.
        assert_eq!(
            release_binary(Path::new("/t/x86_64-unknown-linux-gnu/debug/xtask")).unwrap(),
            Path::new("/t/x86_64-unknown-linux-gnu/release/rappel")
        );
        // A binary without two parents has no build beside it.
        assert!(release_binary(Path::new("xtask")).is_none());
    }

    // Exercises the command lines of the installed files.
    // Simulates the tracked desktop file, whose Exec lines name the binary
    // with its arguments, and the tracked unit, whose ExecStart
    // names it by the path of a package, installed for the copy in
    // ~/.local/bin.
    #[test]
    fn points_the_commands_at_the_installed_binary() {
        let binary = Path::new("/home/u/.local/bin/rappel");
        let entry = "[Desktop Entry]\nExec=rappel show\nTerminal=false\n\n\
                     [Desktop Action quit]\nExec=rappel quit\n";
        // Each Exec line gets the absolute path and keeps its arguments;
        // the other lines stay.
        assert_eq!(
            with_program(entry, "Exec", binary).unwrap(),
            "[Desktop Entry]\nExec=/home/u/.local/bin/rappel show\nTerminal=false\n\n\
             [Desktop Action quit]\nExec=/home/u/.local/bin/rappel quit\n"
        );
        // The unit's ExecStart line changes, and no line of another key.
        let unit = "[Service]\nExecStart=/usr/bin/rappel run\nExecStop=/usr/bin/true\n";
        assert_eq!(
            with_program(unit, "ExecStart", binary).unwrap(),
            "[Service]\nExecStart=/home/u/.local/bin/rappel run\n\
             ExecStop=/usr/bin/true\n"
        );
        // A path that the files would need quoted is refused.
        assert!(with_program(entry, "Exec", Path::new("/my work/rappel")).is_err());
        assert!(with_program(entry, "Exec", Path::new("/w/%f/rappel")).is_err());
    }

    // Exercises the files that uninstall-dev removes.
    // Simulates an install into a temporary home that holds a file of
    // another app, removed twice, as a second uninstall-dev does, and then
    // a desktop file alone, as an install-dev from before the unit left,
    // and the script of fish alone, as an install-dev that found no bash.
    // Removing the icons updates the modification time of the theme's
    // directory, and removing other files leaves it alone.
    #[test]
    fn removes_every_installed_file_and_nothing_else() {
        let dir = env::temp_dir().join(format!("rappel-xtask-uninstall-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (build, data, bin) = (dir.join("build/rappel"), dir.join("data"), dir.join("bin"));
        // An install, next to the desktop file of another app.
        fs::create_dir_all(dir.join("build")).unwrap();
        fs::write(&build, "build").unwrap();
        let dests: Vec<PathBuf> = completion_files(&data, None)
            .map(|(_, dest)| dest)
            .collect();
        let scripts = dests.iter().map(|dest| (dest.clone(), String::new()));
        let installed =
            install_files(&workspace_root(), &build, &data, &bin, scripts.collect()).unwrap();
        let other = data.join("applications/other.desktop");
        fs::write(&other, "").unwrap();
        // The theme's directory gets an old modification time.
        let theme = data.join(ICON_THEME);
        set_old_time(&theme);
        // Every installed file goes, and the other app's file stays.
        assert_eq!(remove_files(&data, &bin, &dests).unwrap(), installed);
        assert!(installed.iter().all(|path| !path.exists()));
        assert!(other.is_file());
        // Removing the icons updated the time of the theme's directory.
        assert!(modified(&theme) > SystemTime::UNIX_EPOCH);
        // A second run finds nothing to remove.
        set_old_time(&theme);
        assert!(remove_files(&data, &bin, &dests).unwrap().is_empty());
        // The desktop file of an older install goes alone, and the theme's
        // directory keeps its time.
        let desktop = data.join("applications/io.rbk.rappel.desktop");
        fs::write(&desktop, "").unwrap();
        assert_eq!(remove_files(&data, &bin, &dests).unwrap(), vec![desktop]);
        assert_eq!(modified(&theme), SystemTime::UNIX_EPOCH);
        // The script of fish goes alone too.
        fs::write(&dests[1], "").unwrap();
        assert_eq!(
            remove_files(&data, &bin, &dests).unwrap(),
            vec![dests[1].clone()]
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    fn set_old_time(dir: &Path) {
        let file = fs::File::open(dir).unwrap();
        file.set_modified(SystemTime::UNIX_EPOCH).unwrap();
    }

    fn modified(dir: &Path) -> SystemTime {
        fs::metadata(dir).unwrap().modified().unwrap()
    }

    // A manifest with the standard `[lints]` table inherits the workspace lints.
    #[test]
    fn lints_table_with_workspace_inherits() {
        let manifest = "[package]\nname = \"a\"\n\n[lints]\nworkspace = true\n";
        assert!(forbids_unsafe_code(manifest));
    }

    // A manifest without a `[lints]` table does not inherit them.
    #[test]
    fn missing_lints_table_does_not_inherit() {
        let manifest = "[package]\nname = \"a\"\n";
        assert!(!forbids_unsafe_code(manifest));
    }

    // `workspace = true` under another table, such as a dependency, must not count.
    #[test]
    fn workspace_key_in_other_table_does_not_inherit() {
        let manifest =
            "[dependencies.foo]\nworkspace = true\n\n[lints.rust]\nunsafe_code = \"allow\"\n";
        assert!(!forbids_unsafe_code(manifest));
    }

    // A crate with a workspace of its own cannot inherit the lints, so it
    // passes when it forbids unsafe code itself, as the fuzz crate does.
    // Simulates manifests in the layout that cargo-fuzz writes.
    #[test]
    fn own_workspace_must_forbid_unsafe_code() {
        let fuzz = "[package]\nname = \"a-fuzz\"\n\n[lints.rust]\nunsafe_code = \"forbid\"\n\n\
                    # Use independent workspace for fuzzers\n[workspace]\nmembers = [\".\"]\n";
        assert!(forbids_unsafe_code(fuzz));
        // Without the lint, or with a weaker level, it fails.
        let missing = "[package]\nname = \"a-fuzz\"\n\n[workspace]\nmembers = [\".\"]\n";
        assert!(!forbids_unsafe_code(missing));
        let weaker = "[lints.rust]\nunsafe_code = \"deny\"\n[workspace]\n";
        assert!(!forbids_unsafe_code(weaker));
        // A member of the main workspace must inherit rather than set it.
        let member = "[package]\nname = \"a\"\n\n[lints.rust]\nunsafe_code = \"forbid\"\n";
        assert!(!forbids_unsafe_code(member));
    }

    // The lint check skips the root manifest, the unsafe crate at its exact
    // path and manifests under fixtures; any other crate is checked, including
    // the fuzz crate and a second directory that merely carries the unsafe
    // crate's name.
    #[test]
    fn crate_manifests_skip_root_unsafe_crate_and_fixtures() {
        assert!(!is_crate_manifest(Path::new("Cargo.toml")));
        assert!(!is_crate_manifest(Path::new(
            "crates/rappel-unsafe/Cargo.toml"
        )));
        assert!(!is_crate_manifest(Path::new(
            "crates/a/tests/fixtures/Cargo.toml"
        )));
        assert!(is_crate_manifest(Path::new("xtask/Cargo.toml")));
        assert!(is_crate_manifest(Path::new("crates/rappel-vt/Cargo.toml")));
        assert!(is_crate_manifest(Path::new(
            "crates/rappel-vt/fuzz/Cargo.toml"
        )));
        assert!(is_crate_manifest(Path::new(
            "crates/other/rappel-unsafe/Cargo.toml"
        )));
    }

    const MAIN_LOCK: &str = "\
[[package]]
name = \"cc\"
version = \"1.11.0\"

[[package]]
name = \"rappel-vt\"
version = \"0.0.0\"
dependencies = [
 \"insta\",
 \"unicode-width 0.2.3\",
 \"vte\",
]

[[package]]
name = \"unicode-width\"
version = \"0.1.14\"

[[package]]
name = \"unicode-width\"
version = \"0.2.3\"

[[package]]
name = \"vte\"
version = \"0.15.0\"
source = \"registry+https://github.com/rust-lang/crates.io-index\"
checksum = \"0000\"
dependencies = [
 \"memchr\",
]

[[package]]
name = \"memchr\"
version = \"2.8.3\"
";

    fn fuzz_lock(width: &str, memchr: &str, cc: &str) -> String {
        format!(
            "[[package]]\nname = \"cc\"\nversion = \"{cc}\"\n\n\
             [[package]]\nname = \"libfuzzer-sys\"\nversion = \"0.4.13\"\n\
             dependencies = [\n \"cc\",\n]\n\n\
             [[package]]\nname = \"rappel-vt\"\nversion = \"0.0.0\"\n\
             dependencies = [\n \"unicode-width\",\n \"vte\",\n]\n\n\
             [[package]]\nname = \"unicode-width\"\nversion = \"{width}\"\n\n\
             [[package]]\nname = \"vte\"\nversion = \"0.15.0\"\n\
             dependencies = [\n \"memchr\",\n]\n\n\
             [[package]]\nname = \"memchr\"\nversion = \"{memchr}\"\n"
        )
    }

    fn unmatched(width: &str, memchr: &str, cc: &str) -> Vec<String> {
        let found = unmatched_versions(&fuzz_lock(width, memchr, cc), MAIN_LOCK).unwrap();
        found
            .iter()
            .map(|line| line.split(',').next().unwrap_or_default().to_string())
            .collect()
    }

    // Exercises the comparison of the fuzz crate's lock with the main one.
    // Simulates the two lockfiles after an update of the main one, which
    // the fuzz lock would not follow on its own.
    #[test]
    fn fuzz_lock_must_hold_the_versions_of_the_main_lock() {
        // The same versions pass, whatever the fuzz crate adds besides,
        // such as a cc that the main lock holds at another version.
        assert!(unmatched("0.2.3", "2.8.3", "1.10.0").is_empty());
        // A direct and an indirect dependency of rappel-vt left behind are
        // both reported.
        assert_eq!(
            unmatched("0.2.2", "2.8.3", "1.11.0"),
            ["unicode-width 0.2.2"]
        );
        assert_eq!(unmatched("0.2.3", "2.7.4", "1.11.0"), ["memchr 2.7.4"]);
        // A version that only another crate of the main lock uses is
        // reported too, since rappel-vt does not ship with it.
        assert_eq!(
            unmatched("0.1.14", "2.8.3", "1.11.0"),
            ["unicode-width 0.1.14"]
        );
        // The report names the version to move to.
        let found = unmatched_versions(&fuzz_lock("0.2.2", "2.8.3", "1.11.0"), MAIN_LOCK).unwrap();
        assert_eq!(
            found,
            ["unicode-width 0.2.2, which Cargo.lock has at 0.2.3"]
        );
        // A lockfile without rappel-vt is an error, not a pass.
        assert!(unmatched_versions("[[package]]\nname = \"cc\"\n", MAIN_LOCK).is_err());
    }

    // Exercises reading a lockfile.
    // Simulates the entries cargo writes: dependencies by name, by name and
    // version when several versions are locked, and keys around them.
    #[test]
    fn reads_locked_packages() {
        let packages = locked_packages(MAIN_LOCK);
        let names: Vec<(&str, &str)> = packages
            .iter()
            .map(|package| (package.name.as_str(), package.version.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("cc", "1.11.0"),
                ("rappel-vt", "0.0.0"),
                ("unicode-width", "0.1.14"),
                ("unicode-width", "0.2.3"),
                ("vte", "0.15.0"),
                ("memchr", "2.8.3"),
            ]
        );
        assert_eq!(packages[1].deps, ["insta", "unicode-width 0.2.3", "vte"]);
        assert_eq!(packages[4].deps, ["memchr"]);
    }

    // Fixture and snapshot directories are exempt at any depth, and the
    // third-party notices file is exempt from the ASCII scan only.
    #[test]
    fn exemptions_match_dirs_and_notices_file() {
        assert!(is_exempt(Path::new("crates/a/tests/fixtures/x.txt")));
        assert!(is_exempt(Path::new("crates/a/src/snapshots/b.snap")));
        assert!(!is_exempt(Path::new("crates/a/src/lib.rs")));
        assert!(is_ascii_exempt(Path::new("THIRD_PARTY_NOTICES.md")));
        assert!(!is_ascii_exempt(Path::new("docs/THIRD_PARTY_NOTICES.md")));
    }

    // Exercises the choice of the files that taplo checks.
    // Simulates a repository with manifests, the settings of taplo, a TOML
    // file among the fixtures of a test, and files of other kinds.
    #[test]
    fn picks_the_toml_files_outside_fixtures() {
        let files: Vec<PathBuf> = [
            ".taplo.toml",
            "Cargo.toml",
            "crates/a/tests/fixtures/broken.toml",
            "crates/a/src/lib.rs",
            "docs/toml.md",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        // Only the settings and the manifest outside the fixtures remain.
        assert_eq!(
            toml_files(&files).collect::<Vec<_>>(),
            [&files[0], &files[1]]
        );
    }

    // Plain ASCII text has no findings.
    #[test]
    fn ascii_text_is_clean() {
        assert!(non_ascii(b"fn main() {}\n// ok\n").is_empty());
    }

    // A non-ASCII byte is reported with its 1-based line and byte column,
    // once per line even when the line holds several.
    #[test]
    fn non_ascii_reports_line_and_column() {
        let text = "first\nab\u{e9}\u{e9}\nok\nx\u{fc}\n";
        assert_eq!(non_ascii(text.as_bytes()), vec![(2, 3), (4, 2)]);
    }

    // A file holding a NUL byte is treated as binary and skipped, even when it
    // also holds bytes above 0x7f.
    #[test]
    fn binary_file_is_skipped() {
        assert!(non_ascii(&[0x89, b'P', b'N', b'G', 0x00, 0xff]).is_empty());
    }
}
