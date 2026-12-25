mod desktop;

use std::{
    env,
    ffi::OsString,
    fs,
    io::{ErrorKind, Read},
    net::TcpStream,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::{run, workspace_root};

const USAGE: &str = "usage: cargo xtask kubuntu <command>

  create                 build the image and make an empty VM
  start [--installer]    start the VM, with the ISO of Kubuntu for the install
  stop [--force]         shut the VM down, or cut its power
  save                   make the stopped VM the state that reset goes back to
  reset                  drop every change made in the VM since save
  shell [command...]     open a shell in the VM, or run a command in it
  session <command...>   run a command in the graphical session of the VM
  shot <file>            save the screen as a PNG file
  key <key[+key]...>     press keys together, such as f12 or ctrl+t
  down|up <key...>       hold or release keys
  type <text...>         type a text
  move|click|double|right <x> <y>
  drag <x> <y> <x> <y>
  scroll <up|down> <n>
  clients                list who looks at the screen";
const DIR_VARIABLE: &str = "RAPPEL_KUBUNTU_DIR";
const DIR_NAME: &str = "rappel-kubuntu";
const CONTAINER: &str = "rappel-kubuntu";
const IMAGE: &str = "rappel-kubuntu-qemu";
const IMAGE_DIR: &str = "xtask/kubuntu";
const ISO: &str = "kubuntu-26.04.1-desktop-amd64.iso";
const ISO_URL: &str = "https://cdimage.ubuntu.com/kubuntu/releases/26.04/release";
const SUMS: &str = "SHA256SUMS";
const SIGNATURE: &str = "SHA256SUMS.gpg";
const DISK: &str = "disk.qcow2";
const DISK_SIZE: &str = "40G";
const VARS: &str = "vars.fd";
const CLEAN_DISK: &str = "clean.qcow2";
const CLEAN_VARS: &str = "clean-vars.fd";
const KEY: &str = "key";
const KNOWN_HOSTS: &str = "known_hosts";
const QMP: &str = "qmp.sock";
const LOG: &str = "qemu.log";
const START_TIMEOUT: Duration = Duration::from_secs(10);
const STOP_TIMEOUT: Duration = Duration::from_secs(60);
const REFUSED_STOP_TIMEOUT: Duration = Duration::from_secs(5);
const VNC: (&str, u16) = ("127.0.0.1", 5901);
const VNC_TIMEOUT: Duration = Duration::from_secs(1);
const DIR_MAX: usize = 98;
const DIR_REFUSED: &str = ":\"\\%$";

pub fn kubuntu(args: &[String]) -> Result<(), String> {
    let vm = Vm::from_env()?;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["create"] => vm.create(),
        ["start"] => vm.start(false),
        ["start", "--installer"] => vm.start(true),
        ["stop"] => vm.stop(),
        ["stop", "--force"] => vm.kill(),
        ["save"] => vm.save(),
        ["reset"] => vm.reset(),
        ["shell", command @ ..] => run(vm.ssh().args(command)),
        ["session", command @ ..] if !command.is_empty() => vm.session(command),
        ["shot", file] => desktop::shot(Path::new(file)),
        ["clients"] => desktop::clients(&vm.path(QMP)),
        _ => desktop::input(&vm.path(QMP), &args),
    }
}

struct Vm {
    dir: PathBuf,
}

impl Vm {
    fn from_env() -> Result<Self, String> {
        let dir = vm_dir(
            env::var_os(DIR_VARIABLE),
            env::var_os("XDG_DATA_HOME"),
            env::var_os("HOME"),
        )
        .ok_or_else(|| {
            format!(
                "set {DIR_VARIABLE} to an absolute path of at most {DIR_MAX} bytes, without \
                 spaces or any of {DIR_REFUSED}"
            )
        })?;
        Ok(Self { dir })
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn create(&self) -> Result<(), String> {
        if [DISK, CLEAN_DISK]
            .iter()
            .any(|disk| self.path(disk).exists())
        {
            return Err(format!(
                "{} holds a VM already; remove the directory to install another",
                self.dir.display()
            ));
        }
        fs::create_dir_all(&self.dir)
            .map_err(|err| format!("cannot create {}: {err}", self.dir.display()))?;
        build_image()?;
        for name in [SUMS, SIGNATURE] {
            self.fetch(name, &[])?;
        }
        self.fetch(ISO, &["--continue-at", "-"])?;
        run(self.tools()?.arg(format!(
            "gpgv --keyring /usr/share/keyrings/ubuntu-archive-keyring.gpg {SIGNATURE} {SUMS}"
        )))?;
        let checked = run(self
            .tools()?
            .arg(format!("grep {ISO} {SUMS} | sha256sum --check")));
        if let Err(err) = checked {
            remove(&self.path(ISO))?;
            return Err(format!(
                "{err}; removed {ISO}, so create downloads it again"
            ));
        }
        remove(&self.path(KNOWN_HOSTS))?;
        if !self.path(KEY).exists() {
            run(Command::new("ssh-keygen")
                .args(["-q", "-t", "ed25519", "-N", "", "-C", CONTAINER, "-f"])
                .arg(self.path(KEY)))?;
        }
        run(self.tools()?.arg(format!(
            "cp /usr/share/OVMF/OVMF_VARS_4M.fd {VARS} \
             && qemu-img create -q -f qcow2 {DISK} {DISK_SIZE}"
        )))
    }

    fn fetch(&self, name: &str, options: &[&str]) -> Result<(), String> {
        run(Command::new("curl")
            .args(["--fail", "--location", "--output"])
            .arg(self.path(name))
            .args(options)
            .arg(format!("{ISO_URL}/{name}")))
    }

    fn tools(&self) -> Result<Command, String> {
        let mut cmd = self.docker(&["run", "--rm"])?;
        cmd.args([IMAGE, "sh", "-c"]);
        Ok(cmd)
    }

    fn docker(&self, args: &[&str]) -> Result<Command, String> {
        let owner = fs::metadata(&self.dir)
            .map_err(|err| format!("cannot read {}: {err}", self.dir.display()))?;
        let mut cmd = Command::new("docker");
        cmd.args(args)
            .arg(format!("--user={}:{}", owner.uid(), owner.gid()))
            .arg(format!("--volume={}:/vm", self.dir.display()))
            .arg("--workdir=/vm");
        Ok(cmd)
    }

    fn start(&self, installer: bool) -> Result<(), String> {
        expect_stopped()?;
        if !self.path(DISK).exists() {
            let command = match self.path(CLEAN_DISK).exists() {
                true => "reset",
                false => "create",
            };
            return Err(format!(
                "there is no VM; run `cargo xtask kubuntu {command}`"
            ));
        }
        build_image()?;
        create_network()?;
        remove(&self.path(QMP))?;
        let kvm = fs::metadata("/dev/kvm").map_err(|err| format!("/dev/kvm: {err}"))?;
        let mut cmd = self.docker(&["run", "--detach", "--rm", "--name", CONTAINER])?;
        cmd.args(["--cpus=4", "--memory=8g", "--device=/dev/kvm"])
            .arg(format!("--group-add={}", kvm.gid()))
            .arg(format!("--network={CONTAINER}"))
            .args(["5901", "6080", "2222"].map(|port| format!("--publish=127.0.0.1:{port}:{port}")))
            .args([IMAGE, "sh", "-c"])
            .arg(format!(
                "websockify --web /usr/share/novnc --auth-plugin ExpectOrigin \
                 --auth-source 'http://127.0.0.1:6080 http://localhost:6080' \
                 6080 127.0.0.1:5901 >/dev/null 2>&1 & \
                 exec \"$@\" >{LOG} 2>&1"
            ))
            .arg("sh")
            .args(qemu(installer));
        run(cmd.stdout(Stdio::null()))?;
        let started = wait(START_TIMEOUT, || Ok(screen_is_up() || !running()?))?;
        if !started || !running()? {
            let log = fs::read_to_string(self.path(LOG)).unwrap_or_default();
            return Err(format!("QEMU does not run:\n{}", log.trim_end()));
        }
        eprintln!(
            "xtask: see the VM with `remote-viewer vnc://127.0.0.1:5901` or at \
             http://127.0.0.1:6080/vnc.html"
        );
        Ok(())
    }

    fn stop(&self) -> Result<(), String> {
        if !running()? {
            return Ok(());
        }
        let asked = run(self.ssh().args(["sudo", "systemctl", "poweroff"]));
        let timeout = match asked.is_ok() {
            true => STOP_TIMEOUT,
            false => REFUSED_STOP_TIMEOUT,
        };
        if wait(timeout, || Ok(!running()?))? {
            return Ok(());
        }
        Err("the VM still runs; `cargo xtask kubuntu stop --force` cuts its power".to_string())
    }

    fn kill(&self) -> Result<(), String> {
        if !running()? {
            return Ok(());
        }
        run(Command::new("docker")
            .args(["stop", CONTAINER])
            .stdout(Stdio::null()))
    }

    fn save(&self) -> Result<(), String> {
        expect_stopped()?;
        build_image()?;
        if self.path(CLEAN_DISK).exists() {
            run(self.tools()?.arg(format!("qemu-img commit -q {DISK}")))?;
        } else {
            fs::rename(self.path(DISK), self.path(CLEAN_DISK))
                .map_err(|err| format!("cannot rename {}: {err}", self.path(DISK).display()))?;
        }
        copy(&self.path(VARS), &self.path(CLEAN_VARS))?;
        self.reset()
    }

    fn reset(&self) -> Result<(), String> {
        expect_stopped()?;
        if !self.path(CLEAN_DISK).exists() {
            return Err(
                "there is no saved VM; `cargo xtask kubuntu save` makes the VM of now the one \
                 that reset goes back to"
                    .to_string(),
            );
        }
        build_image()?;
        copy(&self.path(CLEAN_VARS), &self.path(VARS))?;
        run(self.tools()?.arg(format!(
            "qemu-img create -q -f qcow2 -b {CLEAN_DISK} -F qcow2 {DISK}"
        )))
    }

    fn ssh(&self) -> Command {
        let mut cmd = Command::new("ssh");
        cmd.args(["-F", "none", "-p", "2222", "-i"])
            .arg(self.path(KEY))
            .arg("-o")
            .arg(format!(
                "UserKnownHostsFile={}",
                self.path(KNOWN_HOSTS).display()
            ))
            .args(["-o", "IdentitiesOnly=yes"])
            .args(["-o", "StrictHostKeyChecking=accept-new"])
            .args(["-o", "ConnectTimeout=5", "rappel@127.0.0.1"]);
        cmd
    }

    fn session(&self, command: &[&str]) -> Result<(), String> {
        run(self.ssh().args(in_session(&command.join(" "))))
    }
}

fn in_session(command: &str) -> Vec<String> {
    let mut args: Vec<String> = ["systemd-run", "--user", "--quiet", "--pipe", "--collect"]
        .map(str::to_string)
        .to_vec();
    args.extend(["--expand-environment=no", "bash", "-c"].map(str::to_string));
    args.push(quoted(command));
    args
}

fn vm_dir(
    own: Option<OsString>,
    data: Option<OsString>,
    home: Option<OsString>,
) -> Option<PathBuf> {
    match own {
        Some(own) => Some(PathBuf::from(own)),
        None => data
            .map(PathBuf::from)
            .filter(|data| data.is_absolute())
            .or_else(|| Some(PathBuf::from(home?).join(".local/share")))
            .map(|data| data.join(DIR_NAME)),
    }
    .filter(|dir| {
        dir.is_absolute()
            && dir.to_str().is_some_and(|dir| {
                dir.len() <= DIR_MAX
                    && !dir.contains(|c: char| c.is_whitespace() || DIR_REFUSED.contains(c))
            })
    })
}

fn qemu(installer: bool) -> Vec<String> {
    let mut args: Vec<String> = [
        "qemu-system-x86_64",
        "-machine",
        "q35,accel=kvm",
        "-cpu",
        "host",
        "-smp",
        "4",
        "-m",
        "6G",
        "-device",
        "virtio-vga,xres=1920,yres=1080",
        "-display",
        "none",
        "-vnc",
        "0.0.0.0:1,share=ignore",
        "-device",
        "qemu-xhci",
        "-device",
        "usb-kbd",
        "-device",
        "usb-tablet",
        "-netdev",
        "user,id=net,hostfwd=tcp::2222-:22",
        "-device",
        "virtio-net-pci,netdev=net",
        "-drive",
        "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd",
    ]
    .map(str::to_string)
    .to_vec();
    args.extend([
        "-drive".to_string(),
        format!("if=pflash,format=raw,file={VARS}"),
        "-drive".to_string(),
        format!("if=virtio,discard=unmap,file={DISK}"),
        "-qmp".to_string(),
        format!("unix:{QMP},server=on,wait=off"),
    ]);
    if installer {
        args.extend(["-cdrom".to_string(), ISO.to_string()]);
    }
    args
}

fn build_image() -> Result<(), String> {
    run(Command::new("docker")
        .current_dir(workspace_root())
        .args(["build", "--quiet", "--tag", IMAGE, IMAGE_DIR])
        .stdout(Stdio::null()))
}

fn create_network() -> Result<(), String> {
    if docker_lists(&["network", "ls"], &format!("name=^{CONTAINER}$"))? {
        return Ok(());
    }
    run(Command::new("docker")
        .args(["network", "create", CONTAINER])
        .stdout(Stdio::null()))
}

fn running() -> Result<bool, String> {
    docker_lists(&["ps"], &format!("name=^/{CONTAINER}$"))
}

fn expect_stopped() -> Result<(), String> {
    match running()? {
        true => Err("the VM runs; stop it with `cargo xtask kubuntu stop`".to_string()),
        false => Ok(()),
    }
}

fn expect_running() -> Result<(), String> {
    match running()? {
        true => Ok(()),
        false => Err("the VM does not run; start it with `cargo xtask kubuntu start`".to_string()),
    }
}

fn screen_is_up() -> bool {
    let mut greeting = [0; 4];
    TcpStream::connect(VNC)
        .and_then(|mut stream| {
            stream.set_read_timeout(Some(VNC_TIMEOUT))?;
            stream.read_exact(&mut greeting)
        })
        .is_ok_and(|()| greeting == *b"RFB ")
}

fn docker_lists(command: &[&str], filter: &str) -> Result<bool, String> {
    let output = Command::new("docker")
        .args(command)
        .args(["--quiet", "--filter", filter])
        .stderr(Stdio::inherit())
        .output()
        .map_err(|err| format!("cannot run docker: {err}"))?;
    match output.status.success() {
        true => Ok(!output.stdout.is_empty()),
        false => Err(format!(
            "docker {} failed: {}",
            command.join(" "),
            output.status
        )),
    }
}

fn wait(timeout: Duration, mut done: impl FnMut() -> Result<bool, String>) -> Result<bool, String> {
    let start = Instant::now();
    while !done()? {
        if start.elapsed() > timeout {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(200));
    }
    Ok(true)
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    fs::read(from)
        .and_then(|bytes| fs::write(to, bytes))
        .map_err(|err| format!("cannot copy {} to {}: {err}", from.display(), to.display()))
}

fn remove(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Err(err) if err.kind() != ErrorKind::NotFound => {
            Err(format!("cannot remove {}: {err}", path.display()))
        }
        _ => Ok(()),
    }
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the choice of the directory of the VM.
    // Simulates the environment with the variable of its own, with and
    // without XDG_DATA_HOME, and values that name no absolute path.
    #[test]
    fn finds_the_directory_of_the_vm() {
        let dir = |own: Option<&str>, data: Option<&str>, home: Option<&str>| {
            vm_dir(
                own.map(Into::into),
                data.map(Into::into),
                home.map(Into::into),
            )
        };
        // The variable of the VM names the directory itself.
        assert_eq!(
            dir(Some("/disk/vm"), Some("/data"), Some("/home/a")),
            Some("/disk/vm".into())
        );
        // Without it, the VM lives in the data directory of the user.
        assert_eq!(
            dir(None, Some("/data"), Some("/home/a")),
            Some("/data/rappel-kubuntu".into())
        );
        assert_eq!(
            dir(None, None, Some("/home/a")),
            Some("/home/a/.local/share/rappel-kubuntu".into())
        );
        // A relative XDG_DATA_HOME counts as unset, as its specification
        // asks, and a relative directory of the VM as a mistake.
        assert_eq!(
            dir(None, Some("data"), Some("/home/a")),
            Some("/home/a/.local/share/rappel-kubuntu".into())
        );
        assert_eq!(dir(Some("vm"), Some("/data"), Some("/home/a")), None);
        assert_eq!(dir(None, None, None), None);
        // ssh, Docker and QEMU cannot take every path: a space, a colon
        // and a path too long for the socket of QEMU are mistakes too.
        assert_eq!(dir(Some("/my vm"), None, None), None);
        assert_eq!(dir(Some("/a:b"), None, None), None);
        let longest = format!("/{}", "a".repeat(DIR_MAX - 1));
        assert_eq!(dir(Some(&longest), None, None), Some((&longest).into()));
        assert_eq!(dir(Some(&format!("{longest}a")), None, None), None);
    }

    // Exercises the command line of a program in the graphical session.
    // Simulates a script with variables of its own, which systemd-run would
    // otherwise replace before the shell sees them.
    #[test]
    fn leaves_the_variables_of_a_session_command_alone() {
        let args = in_session("x=1; echo ${x} $$");
        // systemd-run is told to expand nothing, before the command starts.
        let option = args.iter().position(|arg| arg == "--expand-environment=no");
        let shell = args.iter().position(|arg| arg == "bash");
        assert!(option.is_some() && option < shell);
        // The script is one argument for the shell of ssh.
        assert_eq!(args.last().unwrap(), "'x=1; echo ${x} $$'");
    }

    // Exercises quoting a command for the shell of the VM.
    // Simulates a command with quotes, a variable and spaces of its own.
    #[test]
    fn quotes_a_command_for_the_shell() {
        // The shell takes everything between the quotes as it is.
        assert_eq!(quoted("echo \"$HOME\"  a"), "'echo \"$HOME\"  a'");
        // A single quote ends the quotes, comes escaped and starts them
        // again.
        assert_eq!(quoted("echo 'a'"), r"'echo '\''a'\'''");
    }

    // Exercises the command line of QEMU.
    // Simulates a start for the installer and one of the installed system.
    #[test]
    fn attaches_the_iso_only_for_the_installer() {
        // The installer boots from the ISO.
        assert!(qemu(true).iter().any(|arg| arg == ISO));
        // The installed system starts without it.
        assert!(!qemu(false).iter().any(|arg| arg == ISO));
    }
}
