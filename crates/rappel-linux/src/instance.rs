use std::{
    collections::HashMap,
    fmt,
    future::poll_fn,
    pin::Pin,
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, RecvTimeoutError},
    },
    task::{Poll, Waker},
    thread,
    time::{Duration, Instant},
};

use smithay_client_toolkit::reexports::calloop::channel::{self, Channel, Sender};
use zbus::{
    Connection, Message, MessageStream, OwnedVariant, Variant,
    export::futures_core::Stream,
    fdo::{self, RequestNameFlags, RequestNameReply},
    message::{Flags, Header, Type},
};

use crate::{
    Error,
    errors::{BusError, kind::*},
};

const APPLICATION: &str = "org.freedesktop.Application";
const BUS: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";
const TOKEN: &str = "activation-token";
const STARTUP_ID: &str = "desktop-startup-id";
const SERVICE_UNKNOWN: &str = "org.freedesktop.DBus.Error.ServiceUnknown";
const NAME_HAS_NO_OWNER: &str = "org.freedesktop.DBus.Error.NameHasNoOwner";
const NO_REPLY_ERROR: &str = "org.freedesktop.DBus.Error.NoReply";
const TIMEOUT: Duration = Duration::from_secs(5);
const RELEASE_WAIT: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Show,
    Hide,
    Toggle,
    NewTab,
    Quit,
    Restart(Option<u32>),
}

pub struct Requests(pub(crate) Channel<Call>);

pub(crate) struct Call {
    pub(crate) at: Instant,
    pub(crate) request: Request,
    pub(crate) token: Option<String>,
    pub(crate) reply: Option<Reply>,
}

#[derive(Clone)]
pub struct Reply(Arc<Asker>);

struct Asker(Arc<Decision>);

#[derive(Default)]
struct Decision(Mutex<Deciding>);

#[derive(Default)]
struct Deciding {
    leave: Option<Leave>,
    waker: Option<Waker>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Leave {
    Quit,
    Stay,
}

pub enum Claim {
    Owner(Requests, Name),
    Taken,
}

pub struct Name {
    stop: Arc<Stop>,
    released: mpsc::Receiver<()>,
}

#[derive(Default)]
struct Stop(Mutex<Stopping>);

#[derive(Default)]
struct Stopping {
    asked: bool,
    kept: bool,
    waker: Option<Waker>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Method {
    Request(Request),
    Action,
}

enum Next {
    Call(Option<zbus::Result<Message>>),
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forwarded {
    Done,
    NoResident,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Names {
    name: String,
    path: String,
}

impl Names {
    fn new(app_id: &str) -> Names {
        Names {
            name: app_id.to_owned(),
            path: format!("/{}", app_id.replace('.', "/")),
        }
    }
}

impl Request {
    fn member(self) -> &'static str {
        match self {
            Request::Show => "Show",
            Request::Hide => "Hide",
            Request::Toggle => "Toggle",
            Request::NewTab => "NewTab",
            Request::Quit => "Quit",
            Request::Restart(_) => "Restart",
        }
    }
}

impl Reply {
    fn new() -> (Reply, Arc<Decision>) {
        let decision = Arc::new(Decision::default());
        (Reply(Arc::new(Asker(decision.clone()))), decision)
    }

    pub fn quit(self) {
        self.0.0.decide(Leave::Quit);
    }

    pub fn stay(self) {
        self.0.0.decide(Leave::Stay);
    }
}

impl fmt::Debug for Reply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Reply")
    }
}

impl PartialEq for Reply {
    fn eq(&self, other: &Reply) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Drop for Asker {
    fn drop(&mut self) {
        self.0.decide(Leave::Quit);
    }
}

impl Decision {
    fn decide(&self, leave: Leave) {
        let mut deciding = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if deciding.leave.is_none() {
            deciding.leave = Some(leave);
            if let Some(waker) = deciding.waker.take() {
                waker.wake();
            }
        }
    }

    fn decided(&self, waker: &Waker) -> Option<Leave> {
        let mut deciding = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if deciding.leave.is_none() {
            deciding.waker = Some(waker.clone());
        }
        deciding.leave
    }
}

impl Name {
    pub fn keep(self) {
        self.stop.keep();
        if self.released.recv_timeout(RELEASE_WAIT).is_err() {
            tracing::info!("the D-Bus thread did not confirm that it keeps the name");
        }
        std::mem::forget(self);
    }
}

impl Drop for Name {
    fn drop(&mut self) {
        self.stop.ask();
        if self.released.recv_timeout(RELEASE_WAIT).is_err() {
            tracing::info!("the D-Bus thread did not confirm that it gave up the name");
        }
    }
}

impl Stop {
    fn ask(&self) {
        self.stop(false);
    }

    fn keep(&self) {
        self.stop(true);
    }

    fn stop(&self, keep: bool) {
        let mut stopping = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        stopping.asked = true;
        stopping.kept = keep;
        if let Some(waker) = stopping.waker.take() {
            waker.wake();
        }
    }

    fn kept(&self) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).kept
    }

    fn asked(&self, waker: &Waker) -> bool {
        let mut stopping = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !stopping.asked {
            stopping.waker = Some(waker.clone());
        }
        stopping.asked
    }
}

pub fn claim(app_id: &str) -> Result<Claim, Error> {
    let names = Names::new(app_id);
    let (sender, channel) = channel::channel();
    let (claimed, outcome) = mpsc::channel();
    let (gone, released) = mpsc::channel();
    let stop = Arc::new(Stop::default());
    let stopped = stop.clone();
    thread::Builder::new()
        .name("instance".to_owned())
        .spawn(move || zbus::block_on(serve(&names, &sender, &claimed, &stopped, &gone)))
        .map_err(|error| logged(BusError::NoThread { error }))?;
    match wait(&outcome).map_err(logged)?? {
        true => Ok(Claim::Owner(Requests(channel), Name { stop, released })),
        false => Ok(Claim::Taken),
    }
}

pub fn forward(
    app_id: &str,
    request: Request,
    token: Option<String>,
) -> Result<Forwarded, BusError> {
    let names = Names::new(app_id);
    let (sent, outcome) = mpsc::channel();
    thread::Builder::new()
        .name("forward".to_owned())
        .spawn(move || {
            let _ = sent.send(zbus::block_on(call(&names, request, token)));
        })
        .map_err(|error| BusError::NoThread { error })?;
    wait(&outcome)?
}

fn wait<T, E>(outcome: &mpsc::Receiver<Result<T, E>>) -> Result<Result<T, E>, BusError> {
    outcome
        .recv_timeout(TIMEOUT)
        .map_err(|_: RecvTimeoutError| BusError::NoReply)
}

fn logged(e: BusError) -> Error {
    tracing::warn!("{e}");
    e.into()
}

async fn serve(
    names: &Names,
    sender: &Sender<Call>,
    claimed: &mpsc::Sender<Result<bool, Error>>,
    stop: &Stop,
    gone: &mpsc::Sender<()>,
) {
    let (bus, mut calls) = match own(names).await {
        Ok(Some(owned)) => owned,
        Ok(None) => {
            let _ = claimed.send(Ok(false));
            return;
        }
        Err(error) => {
            let _ = claimed.send(Err(error));
            return;
        }
    };
    if claimed.send(Ok(true)).is_err() {
        return;
    }
    tracing::info!(name = names.name, "rappel owns its name on the session bus");
    answer(&bus, &mut calls, names, sender, stop).await;
    if stop.kept() {
        tracing::info!(name = names.name, "rappel keeps its name until it exits");
        let _ = gone.send(());
        refuse(&bus, &mut calls).await;
        return;
    }
    release(&bus, names).await;
    let _ = gone.send(());
}

async fn release(bus: &Connection, names: &Names) {
    match bus.release_name(names.name.as_str()).await {
        Ok(_) => tracing::info!(name = names.name, "rappel gave up its name"),
        Err(error) => tracing::warn!(%error, name = names.name, "cannot give up the name"),
    }
}

async fn own(names: &Names) -> Result<Option<(Connection, MessageStream)>, Error> {
    let bus = session().await.map_err(logged)?;
    let calls = MessageStream::from(&bus);
    let reply = bus
        .request_name_with_flags(names.name.as_str(), RequestNameFlags::DO_NOT_QUEUE)
        .await;
    match reply {
        Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => {
            Ok(Some((bus, calls)))
        }
        Ok(RequestNameReply::Exists | RequestNameReply::InQueue) | Err(zbus::Error::NameTaken) => {
            tracing::info!(name = names.name, "another rappel owns the name");
            Ok(None)
        }
        Err(error) => {
            tracing::warn!(%error, name = names.name, "cannot ask for the name");
            NAME_FAILED.into()
        }
    }
}

async fn answer(
    bus: &Connection,
    calls: &mut MessageStream,
    names: &Names,
    sender: &Sender<Call>,
    stop: &Stop,
) {
    let mut quitting = false;
    loop {
        let message = match next_or_stop(calls, stop).await {
            Next::Stop => return,
            Next::Call(Some(Ok(message))) => message,
            Next::Call(Some(Err(error))) => {
                tracing::warn!(%error, "the session bus connection failed");
                break;
            }
            Next::Call(None) => break,
        };
        if message.message_type() != Type::MethodCall {
            continue;
        }
        let at = Instant::now();
        let header = message.header();
        let request = route(
            header.path().map(|path| path.as_str()),
            header.interface().map(|interface| interface.as_str()),
            header.member().map_or("", |member| member.as_str()),
            names,
        )
        .and_then(|method| read(method, &message))
        .and_then(|call| match quitting {
            true => Err(fdo::Error::ServiceUnknown("rappel is quitting".to_owned())),
            false => Ok(call),
        });
        let request = match request {
            Ok((Request::Restart(_), token)) => {
                Ok((Request::Restart(caller(bus, &header).await), token))
            }
            request => request,
        };
        if let Ok((ending @ (Request::Quit | Request::Restart(_)), token)) = &request {
            tracing::info!(
                ?ending,
                token = token.is_some(),
                "rappel got the command to end"
            );
            let (reply, decision) = Reply::new();
            let call = Call {
                at,
                request: *ending,
                token: token.clone(),
                reply: Some(reply),
            };
            if sender.send(call).is_err() {
                return;
            }
            if decide(&decision, stop).await == Leave::Quit {
                if *ending == Request::Quit && !stop.kept() {
                    release(bus, names).await;
                }
                quitting = true;
            }
        }
        let wanted = !header.primary().flags().contains(Flags::NO_REPLY_EXPECTED);
        let replied = match &request {
            Ok(_) if !wanted => Ok(()),
            Ok(_) => bus.reply(&header, &()).await,
            Err(error) if !wanted => {
                tracing::info!(%error, "a call to rappel failed");
                Ok(())
            }
            Err(error) => bus.reply_dbus_error(&header, error.clone()).await,
        };
        if let Err(error) = replied {
            tracing::warn!(%error, "cannot answer a call");
        }
        let (request, token) = match request {
            Ok((Request::Quit | Request::Restart(_), _)) | Err(_) => continue,
            Ok(call) => call,
        };
        tracing::info!(?request, token = token.is_some(), "rappel got a command");
        let call = Call {
            at,
            request,
            token,
            reply: None,
        };
        if sender.send(call).is_err() {
            return;
        }
    }
    tracing::warn!("the session bus closed the connection, so rappel takes no more commands");
}

async fn refuse(bus: &Connection, calls: &mut MessageStream) {
    while let Some(Ok(message)) = next(calls).await {
        let header = message.header();
        if message.message_type() != Type::MethodCall
            || header.primary().flags().contains(Flags::NO_REPLY_EXPECTED)
        {
            continue;
        }
        let error = fdo::Error::ServiceUnknown("rappel is restarting".to_owned());
        if let Err(error) = bus.reply_dbus_error(&header, error).await {
            tracing::warn!(%error, "cannot answer a call");
        }
    }
}

async fn caller(bus: &Connection, header: &Header<'_>) -> Option<u32> {
    let sender = header.sender()?;
    let reply = bus
        .call_method(
            Some(BUS),
            BUS_PATH,
            Some(BUS),
            "GetConnectionUnixProcessID",
            &(sender.as_str(),),
        )
        .await
        .inspect_err(|error| tracing::info!(%error, "cannot learn the process of a caller"))
        .ok()?;
    reply
        .body()
        .deserialize()
        .inspect_err(|error| tracing::info!(%error, "the session bus sent no process id"))
        .ok()
}

async fn decide(decision: &Decision, stop: &Stop) -> Leave {
    poll_fn(|cx| {
        if let Some(leave) = decision.decided(cx.waker()) {
            return Poll::Ready(leave);
        }
        if stop.asked(cx.waker()) {
            return Poll::Ready(Leave::Quit);
        }
        Poll::Pending
    })
    .await
}

async fn next_or_stop(calls: &mut MessageStream, stop: &Stop) -> Next {
    poll_fn(|cx| {
        if stop.asked(cx.waker()) {
            return Poll::Ready(Next::Stop);
        }
        Pin::new(&mut *calls).poll_next(cx).map(Next::Call)
    })
    .await
}

fn route(
    path: Option<&str>,
    interface: Option<&str>,
    member: &str,
    names: &Names,
) -> Result<Method, fdo::Error> {
    if path != Some(names.path.as_str()) {
        return Err(fdo::Error::UnknownObject(format!(
            "rappel has no object at {}",
            path.unwrap_or_default()
        )));
    }
    let ours = interface.is_none_or(|interface| interface == names.name);
    let application = interface.is_none_or(|interface| interface == APPLICATION);
    match member {
        "Show" if ours => Ok(Method::Request(Request::Show)),
        "Hide" if ours => Ok(Method::Request(Request::Hide)),
        "Toggle" if ours => Ok(Method::Request(Request::Toggle)),
        "NewTab" if ours => Ok(Method::Request(Request::NewTab)),
        "Quit" if ours => Ok(Method::Request(Request::Quit)),
        "Restart" if ours => Ok(Method::Request(Request::Restart(None))),
        "Activate" if application => Ok(Method::Request(Request::Show)),
        "ActivateAction" if application => Ok(Method::Action),
        _ if ours || application => Err(fdo::Error::UnknownMethod(format!(
            "rappel has no method {member}"
        ))),
        _ => Err(fdo::Error::UnknownInterface(format!(
            "rappel has no interface {}",
            interface.unwrap_or_default()
        ))),
    }
}

fn read(method: Method, message: &Message) -> Result<(Request, Option<String>), fdo::Error> {
    let body = message.body();
    match method {
        Method::Request(request) => {
            let (data,): (HashMap<String, OwnedVariant>,) =
                body.deserialize().map_err(|error| {
                    fdo::Error::InvalidArgs(format!("the method takes a{{sv}}: {error}"))
                })?;
            Ok((request, token(&data)))
        }
        Method::Action => {
            let (name, _, data): (String, Vec<OwnedVariant>, HashMap<String, OwnedVariant>) =
                body.deserialize().map_err(|error| {
                    fdo::Error::InvalidArgs(format!("the method takes sava{{sv}}: {error}"))
                })?;
            Ok((action(&name)?, token(&data)))
        }
    }
}

fn action(name: &str) -> Result<Request, fdo::Error> {
    match name {
        "toggle" => Ok(Request::Toggle),
        "quit" => Ok(Request::Quit),
        _ => Err(fdo::Error::InvalidArgs(format!(
            "rappel has no action {name}"
        ))),
    }
}

fn token(data: &HashMap<String, OwnedVariant>) -> Option<String> {
    [TOKEN, STARTUP_ID].into_iter().find_map(|key| {
        let value = data.get(key)?;
        String::try_from(value.clone())
            .ok()
            .filter(|token| !token.is_empty())
    })
}

async fn call(
    names: &Names,
    request: Request,
    token: Option<String>,
) -> Result<Forwarded, BusError> {
    let bus = session().await?;
    let mut replies = MessageStream::from(&bus);
    let flags = match request {
        Request::Quit | Request::Restart(_) => Flags::NO_AUTO_START,
        Request::Show | Request::Hide | Request::Toggle | Request::NewTab => Flags::empty(),
    };
    let data: HashMap<&str, Variant> = token
        .iter()
        .map(|token| (TOKEN, Variant::from(token.as_str())))
        .collect();
    let message = Message::method_call(names.path.as_str(), request.member())
        .destination(names.name.as_str())
        .interface(names.name.as_str())
        .with_flags(flags)
        .build(&(data,))
        .map_err(|error| BusError::CallFailed { error })?;
    let serial = message.primary_header().serial_num();
    bus.send(&message)
        .await
        .map_err(|error| BusError::CallFailed { error })?;
    while let Some(reply) = next(&mut replies).await {
        let reply = reply.map_err(|error| BusError::CallFailed { error })?;
        if reply.header().reply_serial() != Some(serial) {
            continue;
        }
        match reply.message_type() {
            Type::MethodReturn => return Ok(Forwarded::Done),
            Type::Error => return refused(reply),
            Type::MethodCall | Type::Signal => continue,
        }
    }
    BusError::CallCut.into()
}

fn refused(reply: Message) -> Result<Forwarded, BusError> {
    let gone = matches!(
        reply.header().error_name().map(|name| name.as_str()),
        Some(SERVICE_UNKNOWN | NAME_HAS_NO_OWNER | NO_REPLY_ERROR)
    );
    if gone {
        return Ok(Forwarded::NoResident);
    }
    let error = zbus::Error::from(reply);
    BusError::CallFailed { error }.into()
}

async fn session() -> Result<Connection, BusError> {
    Connection::session()
        .await
        .map_err(|error| BusError::NoSessionBus { error })
}

async fn next(stream: &mut MessageStream) -> Option<zbus::Result<Message>> {
    poll_fn(|cx| Pin::new(&mut *stream).poll_next(cx)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Names {
        Names::new("io.rbk.rappel")
    }

    fn data(entries: &[(&str, Variant<'_>)]) -> HashMap<String, OwnedVariant> {
        entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.try_to_owned().unwrap()))
            .collect()
    }

    // Exercises the names that the app ID gives on the bus.
    // Simulates rappel's own app ID.
    #[test]
    fn derives_the_path_from_the_app_id() {
        let names = names();
        assert_eq!(names.name, "io.rbk.rappel");
        assert_eq!(names.path, "/io/rbk/rappel");
    }

    // Exercises the methods that the object takes.
    // Simulates calls of each method of rappel's interface, Activate and
    // ActivateAction of org.freedesktop.Application, and calls without an
    // interface, as the D-Bus specification allows.
    #[test]
    fn takes_the_methods_of_both_interfaces() {
        let names = names();
        let path = Some("/io/rbk/rappel");
        let ours = Some("io.rbk.rappel");
        // Each method of rappel's interface is its request.
        for (member, request) in [
            ("Show", Request::Show),
            ("Hide", Request::Hide),
            ("Toggle", Request::Toggle),
            ("NewTab", Request::NewTab),
            ("Quit", Request::Quit),
            ("Restart", Request::Restart(None)),
        ] {
            let method = Ok(Method::Request(request));
            assert_eq!(route(path, ours, member, &names), method);
            assert_eq!(route(path, None, member, &names), method);
        }
        // Activate of the application interface shows the band.
        let show = Ok(Method::Request(Request::Show));
        assert_eq!(route(path, Some(APPLICATION), "Activate", &names), show);
        assert_eq!(route(path, None, "Activate", &names), show);
        // ActivateAction runs an action of the desktop file.
        assert_eq!(
            route(path, Some(APPLICATION), "ActivateAction", &names),
            Ok(Method::Action)
        );
    }

    // Exercises the actions of the desktop file.
    // Simulates GNOME Shell and Ubuntu Dock calling ActivateAction, through
    // GIO, with each action of the desktop file and its token, an action
    // that rappel lacks, and a call with the arguments of Activate.
    #[test]
    fn runs_the_actions_of_the_desktop_file() {
        let call = |body: &(&str, Vec<Variant<'_>>, HashMap<&str, Variant<'_>>)| {
            Message::method_call("/io/rbk/rappel", "ActivateAction")
                .interface(APPLICATION)
                .build(body)
                .unwrap()
        };
        let data: HashMap<&str, Variant> = [(TOKEN, Variant::from("t"))].into();
        // toggle and quit are the commands of the same name, with the token.
        let toggle = call(&("toggle", Vec::new(), data.clone()));
        assert_eq!(
            read(Method::Action, &toggle),
            Ok((Request::Toggle, Some("t".to_owned())))
        );
        let quit = call(&("quit", Vec::new(), HashMap::new()));
        assert_eq!(read(Method::Action, &quit), Ok((Request::Quit, None)));
        // An action that rappel lacks fails.
        let lacking = call(&("new-window", Vec::new(), data));
        assert!(matches!(
            read(Method::Action, &lacking),
            Err(fdo::Error::InvalidArgs(_))
        ));
        // The arguments of Activate do not make an action.
        let activate = Message::method_call("/io/rbk/rappel", "ActivateAction")
            .build(&(HashMap::<&str, Variant>::new(),))
            .unwrap();
        assert!(matches!(
            read(Method::Action, &activate),
            Err(fdo::Error::InvalidArgs(_))
        ));
    }

    // Exercises the errors that wrong calls get.
    // Simulates a method that rappel lacks, a method of the other
    // interface, another interface and another path.
    #[test]
    fn rejects_calls_that_it_does_not_have() {
        let names = names();
        let path = Some("/io/rbk/rappel");
        // A method that neither interface has.
        assert!(matches!(
            route(path, Some("io.rbk.rappel"), "NewWindow", &names),
            Err(fdo::Error::UnknownMethod(_))
        ));
        // Each interface keeps its own methods.
        assert!(matches!(
            route(path, Some("io.rbk.rappel"), "Activate", &names),
            Err(fdo::Error::UnknownMethod(_))
        ));
        assert!(matches!(
            route(path, Some(APPLICATION), "Toggle", &names),
            Err(fdo::Error::UnknownMethod(_))
        ));
        assert!(matches!(
            route(path, Some("io.rbk.rappel"), "ActivateAction", &names),
            Err(fdo::Error::UnknownMethod(_))
        ));
        // Another interface, and another path.
        assert!(matches!(
            route(path, Some("org.freedesktop.DBus.Peer"), "Ping", &names),
            Err(fdo::Error::UnknownInterface(_))
        ));
        assert!(matches!(
            route(Some("/"), Some("io.rbk.rappel"), "Show", &names),
            Err(fdo::Error::UnknownObject(_))
        ));
    }

    // Exercises the answer to a command that the session bus or rappel
    // refuses.
    // Simulates the error reply of a bus on which no rappel owns the name,
    // and that of a running rappel that lacks the method: the first means
    // that no rappel runs, and the second carries the name of the D-Bus
    // error and its text, which the line that rappel prints shows.
    #[test]
    fn keeps_the_error_of_a_refused_command() {
        let names = names();
        // A call of Show to rappel's name, which the replies answer.
        let call = Message::method_call(names.path.as_str(), "Show")
            .destination(names.name.as_str())
            .build(&())
            .unwrap();
        // An error reply to that call, with a D-Bus error name and a text.
        let reply = |name: &str| {
            Message::error(&call.header(), name)
                .build(&("the text",))
                .unwrap()
        };
        // No owner of the name: no rappel runs.
        assert!(matches!(
            refused(reply(SERVICE_UNKNOWN)),
            Ok(Forwarded::NoResident)
        ));
        // A method that the running rappel lacks: the error and its text.
        let Err(e) = refused(reply("org.freedesktop.DBus.Error.UnknownMethod")) else {
            panic!("a refused command succeeded");
        };
        assert_eq!(e.kind(), CALL_FAILED);
        assert_eq!(
            e.to_string(),
            "the command cannot reach the running rappel: \
             org.freedesktop.DBus.Error.UnknownMethod: the text"
        );
    }

    // Exercises how the main loop answers a Quit that the D-Bus thread
    // hands it.
    // Simulates a main loop that quits, one that stays, one that answers
    // twice, one that drops the reply unanswered, one that answers from
    // another thread while the D-Bus thread waits, and a Name dropped while
    // it waits.
    #[test]
    fn waits_for_the_main_loop_to_decide_on_quit() {
        let stop = Stop::default();
        // Quit and stay reach the D-Bus thread as they are.
        let (reply, decision) = Reply::new();
        reply.quit();
        assert_eq!(zbus::block_on(decide(&decision, &stop)), Leave::Quit);
        let (reply, decision) = Reply::new();
        reply.stay();
        assert_eq!(zbus::block_on(decide(&decision, &stop)), Leave::Stay);
        // The first answer counts, also through a clone.
        let (reply, decision) = Reply::new();
        let copy = reply.clone();
        reply.stay();
        copy.quit();
        assert_eq!(zbus::block_on(decide(&decision, &stop)), Leave::Stay);
        // A reply dropped without an answer quits, once every clone is gone.
        let (reply, decision) = Reply::new();
        let copy = reply.clone();
        drop(reply);
        let waker = Waker::noop();
        assert_eq!(decision.decided(waker), None);
        drop(copy);
        assert_eq!(zbus::block_on(decide(&decision, &stop)), Leave::Quit);
        // An answer from another thread wakes the waiting thread.
        let (reply, decision) = Reply::new();
        let answering = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            reply.stay();
        });
        assert_eq!(zbus::block_on(decide(&decision, &stop)), Leave::Stay);
        answering.join().unwrap();
        // A Name dropped while the thread waits stops the wait, as a quit.
        let (_reply, decision) = Reply::new();
        stop.ask();
        assert_eq!(zbus::block_on(decide(&decision, &stop)), Leave::Quit);
        assert!(!stop.kept());
    }

    // Exercises the stop that Name::keep asks for.
    // Simulates a rappel that restarts while the D-Bus thread waits for a
    // decision: the wait ends as for a dropped Name, and the thread learns
    // that it keeps the name.
    #[test]
    fn keeps_the_name_when_asked_to_stop_for_a_restart() {
        let stop = Stop::default();
        let (_reply, decision) = Reply::new();
        // Keeping stops the wait, as a quit.
        stop.keep();
        assert_eq!(zbus::block_on(decide(&decision, &stop)), Leave::Quit);
        // It stops the wait for calls too, and tells the thread to keep
        // the name.
        assert!(stop.asked(Waker::noop()));
        assert!(stop.kept());
    }

    // Exercises the activation token of a call.
    // Simulates the platform data of GIO and GNOME Shell, which carry the
    // token under both keys, of a sender with only the older key, of one
    // without a token, and of one with a value that is not a string.
    #[test]
    fn reads_the_token_from_the_platform_data() {
        // Both keys: the activation token.
        let both = data(&[
            (STARTUP_ID, Variant::from("old")),
            (TOKEN, Variant::from("new")),
        ]);
        assert_eq!(token(&both).as_deref(), Some("new"));
        // The older key alone.
        let old = data(&[(STARTUP_ID, Variant::from("old"))]);
        assert_eq!(token(&old).as_deref(), Some("old"));
        // No token, an empty one, or one that is not a string.
        assert_eq!(token(&data(&[])), None);
        assert_eq!(token(&data(&[(TOKEN, Variant::from(""))])), None);
        assert_eq!(token(&data(&[(TOKEN, Variant::from(7u32))])), None);
    }
}
