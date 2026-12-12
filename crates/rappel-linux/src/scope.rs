use std::{
    collections::VecDeque,
    future::poll_fn,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::Waker,
};

use zbus::{
    Connection, Message, MessageStream, Variant,
    export::futures_core::Stream,
    message::{Flags, Type},
};

use crate::{Error, errors::kind::*};

const SYSTEMD: &str = "org.freedesktop.systemd1";
const SYSTEMD_PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const SLICE: &str = "app.slice";
const CGROUP: &str = "/proc/self/cgroup";
const UUID: &str = "/proc/sys/kernel/random/uuid";
const UNIT_TYPES: [&str; 5] = [".service", ".scope", ".socket", ".mount", ".swap"];

type Properties<'a> = Vec<(&'a str, Variant<'a>)>;
type Body<'a> = (
    &'a str,
    &'a str,
    Properties<'a>,
    Vec<(&'a str, Properties<'a>)>,
);

pub struct Scopes {
    queue: Option<Arc<Queue>>,
}

pub(crate) struct Queue(Mutex<Waiting>);

#[derive(Default)]
struct Waiting {
    shells: VecDeque<(u32, PathBuf)>,
    waker: Option<Waker>,
    ended: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Scope {
    name: String,
    description: String,
    pid: u32,
}

impl Scopes {
    pub(crate) fn new() -> (Scopes, Option<Arc<Queue>>) {
        let cgroup = std::fs::read_to_string(CGROUP).unwrap_or_else(|error| {
            tracing::info!(%error, "cannot read the cgroup of rappel");
            String::new()
        });
        let queue = match user_unit(&cgroup) {
            Some(unit) => {
                tracing::info!(unit, "rappel runs in a unit of the systemd user manager");
                Some(Arc::new(Queue(Mutex::default())))
            }
            None => {
                tracing::info!(
                    cgroup = cgroup.trim(),
                    "rappel runs in no unit of the systemd user manager, so the shells of its \
                     tabs stay in its own cgroup"
                );
                None
            }
        };
        let thread = queue.clone();
        (Scopes { queue }, thread)
    }

    pub fn add(&self, pid: u32, program: &Path) {
        let Some(queue) = &self.queue else {
            return;
        };
        let mut waiting = queue.lock();
        if waiting.ended {
            return;
        }
        waiting.shells.push_back((pid, program.to_owned()));
        if let Some(waker) = waiting.waker.take() {
            waker.wake();
        }
    }
}

impl Queue {
    fn lock(&self) -> MutexGuard<'_, Waiting> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn poll(&self, waker: &Waker) -> Option<(u32, PathBuf)> {
        let mut waiting = self.lock();
        let shell = waiting.shells.pop_front();
        if shell.is_none() {
            waiting.waker = Some(waker.clone());
        }
        shell
    }

    pub(crate) fn end(&self) {
        let mut waiting = self.lock();
        waiting.ended = true;
        waiting.shells.clear();
        waiting.waker = None;
    }
}

impl Scope {
    pub(crate) fn of((pid, program): (u32, PathBuf)) -> Option<Scope> {
        let uuid = std::fs::read_to_string(UUID)
            .inspect_err(|error| {
                tracing::warn!(%error, pid, "cannot read a random UUID, so the shell gets no scope");
            })
            .ok()?;
        let Some(random) = random(&uuid) else {
            tracing::warn!(
                uuid,
                pid,
                "the random UUID cannot be read, so the shell gets no scope"
            );
            return None;
        };
        let shell = program.file_name().unwrap_or(program.as_os_str());
        Some(Scope {
            name: name(shell.as_encoded_bytes(), &random),
            description: format!("{} in a tab of rappel", shell.to_string_lossy()),
            pid,
        })
    }

    fn body(&self) -> Body<'_> {
        let properties = vec![
            ("Description", Variant::from(self.description.as_str())),
            ("PIDs", Variant::from(vec![self.pid])),
            ("Slice", Variant::from(SLICE)),
        ];
        (self.name.as_str(), "fail", properties, Vec::new())
    }

    pub(crate) async fn start(&self, bus: &Connection) {
        if self.ask(bus).await.is_ok() {
            tracing::info!(
                unit = self.name,
                pid = self.pid,
                "systemd queued the scope of the shell of a pane"
            );
        }
    }

    async fn ask(&self, bus: &Connection) -> Result<(), Error> {
        let refused = |error: &str, text: Option<String>| -> Error {
            tracing::warn!(
                error,
                text,
                unit = self.name,
                pid = self.pid,
                "systemd made no scope for the shell of a pane, so it stays in rappel's cgroup"
            );
            SCOPE_REFUSED.into()
        };
        let message = Message::method_call(SYSTEMD_PATH, "StartTransientUnit")
            .destination(SYSTEMD)
            .interface(MANAGER)
            .with_flags(Flags::NO_AUTO_START)
            .build(&self.body())
            .map_err(|error| refused(&error.to_string(), None))?;
        let serial = message.primary_header().serial_num();
        let mut replies = MessageStream::from(bus);
        bus.send(&message)
            .await
            .map_err(|error| refused(&error.to_string(), None))?;
        loop {
            let reply = poll_fn(|cx| Pin::new(&mut replies).poll_next(cx))
                .await
                .ok_or_else(|| refused("the session bus closed the connection", None))?
                .map_err(|error| refused(&error.to_string(), None))?;
            let header = reply.header();
            if header.reply_serial() != Some(serial) {
                continue;
            }
            return match reply.message_type() {
                Type::Error => {
                    let name = header.error_name().map(|name| name.as_str().to_owned());
                    let text: Option<String> = reply.body().deserialize().ok();
                    Err(refused(name.as_deref().unwrap_or_default(), text))
                }
                Type::MethodReturn | Type::MethodCall | Type::Signal => Ok(()),
            };
        }
    }
}

fn user_unit(cgroup: &str) -> Option<&str> {
    let path = cgroup.lines().find_map(|line| line.strip_prefix("0::"))?;
    let mut parts = path.split('/').filter(|part| !part.is_empty());
    let manager = parts.find(|part| !is_slice(part))?;
    let uid = manager.strip_prefix("user@")?.strip_suffix(".service")?;
    if uid.is_empty() || !uid.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let unit = parts.find(|part| !is_slice(part))?;
    UNIT_TYPES
        .iter()
        .any(|kind| unit.len() > kind.len() && unit.ends_with(kind))
        .then_some(unit)
}

fn is_slice(part: &str) -> bool {
    part.len() > ".slice".len() && part.ends_with(".slice")
}

fn random(uuid: &str) -> Option<String> {
    let random: String = uuid.trim().chars().filter(|&ch| ch != '-').collect();
    (random.len() == 32 && random.bytes().all(|byte| byte.is_ascii_hexdigit())).then_some(random)
}

fn name(shell: &[u8], random: &str) -> String {
    let shell: String = shell
        .iter()
        .map(|&byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'.' => char::from(byte),
            _ => '_',
        })
        .collect();
    format!("app-rappel-{shell}-{random}.scope")
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, task::Wake};

    use zbus::OwnedVariant;

    use super::*;

    type Received = (
        String,
        String,
        Vec<(String, OwnedVariant)>,
        Vec<(String, Vec<(String, OwnedVariant)>)>,
    );

    struct Counter(Mutex<u32>);

    impl Wake for Counter {
        fn wake(self: Arc<Self>) {
            *self.0.lock().unwrap() += 1;
        }
    }

    // Exercises telling whether rappel runs in a unit of the user manager.
    // Simulates /proc/self/cgroup of rappel started by its systemd unit, by
    // a shell in a terminal's scope, in a cgroup of its own below a unit, by
    // a login over ssh, by a system service, by the user manager's slice
    // alone, and on a machine with cgroup v1 only.
    #[test]
    fn finds_the_unit_of_the_user_manager_it_runs_in() {
        // rappel's own service and a terminal's scope are units.
        let service = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/\
                       app-io.rbk.rappel.service\n";
        assert_eq!(user_unit(service), Some("app-io.rbk.rappel.service"));
        let scope = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/\
                     app-gnome-guake-4242.scope\n";
        assert_eq!(user_unit(scope), Some("app-gnome-guake-4242.scope"));
        // A cgroup below a unit belongs to that unit.
        let below = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/\
                     vte-spawn-1.scope/sub\n";
        assert_eq!(user_unit(below), Some("vte-spawn-1.scope"));
        // A login session, a system service, the manager's slice alone and
        // a file with v1 hierarchies only are not.
        assert_eq!(
            user_unit("0::/user.slice/user-1000.slice/session-2.scope\n"),
            None
        );
        assert_eq!(user_unit("0::/system.slice/cron.service\n"), None);
        assert_eq!(
            user_unit("0::/user.slice/user-1000.slice/user@1000.service/app.slice\n"),
            None
        );
        assert_eq!(user_unit("1:name=systemd:/user.slice\n"), None);
        assert_eq!(user_unit(""), None);
        assert_eq!(
            user_unit("0::/user.slice/user-1000.slice/user@.service/a.scope"),
            None
        );
    }

    // Exercises the name of a scope.
    // Simulates the shells bash, a shell whose name holds a dash, a space
    // and a byte that is not UTF-8, and the UUIDs the kernel gives.
    #[test]
    fn names_the_scope_after_the_shell() {
        // The random part is the UUID without its dashes and newline.
        let uuid = "5d2c3f1e-8a6b-4c7d-9e0f-1a2b3c4d5e6f\n";
        let random = random(uuid).unwrap();
        assert_eq!(random, "5d2c3f1e8a6b4c7d9e0f1a2b3c4d5e6f");
        assert_eq!(
            name(b"bash", &random),
            "app-rappel-bash-5d2c3f1e8a6b4c7d9e0f1a2b3c4d5e6f.scope"
        );
        // Every character but letters, digits, _ and . turns into _, so
        // that the shell's part holds no dash.
        assert_eq!(
            name(b"my-sh 5.2\xff@x", "0"),
            "app-rappel-my_sh_5.2__x-0.scope"
        );
        // Text that is not a UUID gives no random part.
        assert_eq!(super::random("not a uuid"), None);
        assert_eq!(super::random(""), None);
    }

    // Exercises the call that asks systemd for a scope.
    // Simulates the scope of the shell 4242, bash, built into a method call.
    #[test]
    fn asks_for_a_scope_in_the_app_slice_with_the_pid() {
        let scope = Scope {
            name: name(b"bash", "0"),
            description: "bash in a tab of rappel".to_owned(),
            pid: 4242,
        };
        // The call has the arguments of StartTransientUnit, ssa(sv)a(sa(sv)),
        // which zbus shows as one structure; it fails when the unit exists,
        // and gives the description, the PID and the slice.
        let message = Message::method_call(SYSTEMD_PATH, "StartTransientUnit")
            .build(&scope.body())
            .unwrap();
        let body = message.body();
        assert_eq!(body.signature().to_string(), "(ssa(sv)a(sa(sv)))");
        let (unit, mode, properties, aux): Received = body.deserialize().unwrap();
        assert_eq!(
            (unit.as_str(), mode.as_str()),
            ("app-rappel-bash-0.scope", "fail")
        );
        assert!(aux.is_empty());
        let properties: HashMap<_, _> = properties.into_iter().collect();
        assert_eq!(
            String::try_from(&*properties["Description"]).unwrap(),
            "bash in a tab of rappel"
        );
        let pids = Variant::try_from(&*properties["PIDs"]).unwrap();
        assert_eq!(Vec::<u32>::try_from(pids).unwrap(), [4242]);
        assert_eq!(
            String::try_from(&*properties["Slice"]).unwrap(),
            "app.slice"
        );
    }

    // Exercises the queue of shells between the main loop and the D-Bus
    // thread.
    // Simulates two tabs that start while the thread waits, and one that
    // starts after the thread ended.
    #[test]
    fn hands_the_shells_to_the_thread_in_order() {
        let queue = Arc::new(Queue(Mutex::default()));
        let scopes = Scopes {
            queue: Some(queue.clone()),
        };
        let counter = Arc::new(Counter(Mutex::new(0)));
        let waker = Waker::from(counter.clone());
        // An empty queue keeps the waker, and the first shell wakes it.
        assert_eq!(queue.poll(&waker), None);
        scopes.add(1, Path::new("/bin/bash"));
        scopes.add(2, Path::new("/bin/zsh"));
        assert_eq!(*counter.0.lock().unwrap(), 1);
        // The thread takes the shells in the order they started.
        assert_eq!(queue.poll(&waker), Some((1, PathBuf::from("/bin/bash"))));
        assert_eq!(queue.poll(&waker), Some((2, PathBuf::from("/bin/zsh"))));
        assert_eq!(queue.poll(&waker), None);
        // After the thread ends, shells are dropped and wake nothing.
        queue.end();
        scopes.add(3, Path::new("/bin/sh"));
        assert_eq!(queue.poll(&waker), None);
        assert_eq!(*counter.0.lock().unwrap(), 1);
    }
}
