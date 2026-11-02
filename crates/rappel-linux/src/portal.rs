use std::{collections::HashMap, future::poll_fn, pin::Pin, task::Poll, thread};

use smithay_client_toolkit::reexports::calloop::channel::Sender;
use zbus::{
    Connection, DynamicType, MatchRule, Message, MessageStream, OwnedObjectPath, OwnedVariant,
    Variant,
    export::{futures_core::Stream, serde::Serialize},
    message::Type,
};

use crate::{Error, errors::kind::*};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const REGISTRY: &str = "org.freedesktop.host.portal.Registry";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
const REQUEST: &str = "org.freedesktop.portal.Request";
const SESSION: &str = "org.freedesktop.portal.Session";
const BUS: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub id: String,
    pub description: String,
    pub trigger: String,
}

pub(crate) fn spawn(app_id: String, shortcut: Shortcut, sender: Sender<Option<String>>) {
    let spawned = thread::Builder::new()
        .name("dbus".to_owned())
        .spawn(move || {
            if let Err(error) = zbus::block_on(run(&app_id, &shortcut, &sender)) {
                tracing::warn!(%error, "the hotkey is not available");
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "cannot start the D-Bus thread, so the hotkey is not available");
    }
}

async fn run(
    app_id: &str,
    shortcut: &Shortcut,
    sender: &Sender<Option<String>>,
) -> Result<(), Error> {
    let bus = Connection::session().await.map_err(|error| {
        tracing::warn!(%error, "cannot connect to the session bus");
        NO_SESSION_BUS
    })?;
    call(
        &bus,
        REGISTRY,
        "Register",
        &(app_id, HashMap::<&str, Variant>::new()),
    )
    .await?;
    let options = HashMap::from([
        ("handle_token", Variant::from("rappel_session")),
        ("session_handle_token", Variant::from("rappel")),
    ]);
    let results = request(&bus, "CreateSession", "rappel_session", &(options,)).await?;
    let session = session_handle(&results)?;
    let mut shortcuts = signals(&bus, PORTAL, SHORTCUTS, None, PORTAL_PATH, None).await?;
    let mut closed = signals(
        &bus,
        PORTAL,
        SESSION,
        Some("Closed"),
        session.as_str(),
        None,
    )
    .await?;
    let mut gone = signals(
        &bus,
        BUS,
        BUS,
        Some("NameOwnerChanged"),
        BUS_PATH,
        Some(PORTAL),
    )
    .await?;
    let properties = HashMap::from([
        ("description", Variant::from(shortcut.description.as_str())),
        (
            "preferred_trigger",
            Variant::from(shortcut.trigger.as_str()),
        ),
    ]);
    let options = HashMap::from([("handle_token", Variant::from("rappel_bind"))]);
    request(
        &bus,
        "BindShortcuts",
        "rappel_bind",
        &(
            &session,
            vec![(shortcut.id.as_str(), properties)],
            "",
            options,
        ),
    )
    .await?;
    tracing::info!(id = shortcut.id, "the hotkey is bound");
    let mut repeats = Repeats::default();
    loop {
        let streams = &mut [&mut shortcuts, &mut closed, &mut gone];
        let message = match next(streams).await? {
            (0, message) => message,
            (1, _) => {
                tracing::warn!("the portal closed the hotkey's session");
                return Ok(());
            }
            _ => {
                tracing::warn!("the desktop portal stopped, and the hotkey with it");
                return Ok(());
            }
        };
        let header = message.header();
        let pressed = match header.member().map(|member| member.as_str()) {
            Some("Activated") => true,
            Some("Deactivated") => false,
            _ => continue,
        };
        let activation: Result<(OwnedObjectPath, String, u64, HashMap<String, OwnedVariant>), _> =
            message.body().deserialize();
        let Ok((handle, id, _, options)) = activation.inspect_err(|error| {
            tracing::info!(%error, "skipped an activation that cannot be read");
        }) else {
            continue;
        };
        if handle != session || id != shortcut.id {
            continue;
        }
        if !pressed {
            repeats.release();
            continue;
        }
        if !repeats.press() {
            continue;
        }
        let token = options
            .get("activation_token")
            .and_then(|token| String::try_from(token.clone()).ok());
        if sender.send(token).is_err() {
            return Ok(());
        }
    }
}

#[derive(Debug, Default)]
struct Repeats {
    held: bool,
}

impl Repeats {
    fn press(&mut self) -> bool {
        !std::mem::replace(&mut self.held, true)
    }

    fn release(&mut self) {
        self.held = false;
    }
}

async fn call<B>(
    bus: &Connection,
    interface: &str,
    method: &str,
    body: &B,
) -> Result<Message, Error>
where
    B: Serialize + DynamicType,
{
    bus.call_method(Some(PORTAL), PORTAL_PATH, Some(interface), method, body)
        .await
        .map_err(|error| {
            tracing::warn!(%error, interface, method, "a portal call failed");
            PORTAL_FAILED.into()
        })
}

async fn request<B>(
    bus: &Connection,
    method: &str,
    token: &str,
    body: &B,
) -> Result<HashMap<String, OwnedVariant>, Error>
where
    B: Serialize + DynamicType,
{
    let sender = bus
        .unique_name()
        .map(|name| name.trim_start_matches(':').replace('.', "_"))
        .unwrap_or_default();
    let path = format!("{PORTAL_PATH}/request/{sender}/{token}");
    let mut responses = signals(bus, PORTAL, REQUEST, Some("Response"), &path, None).await?;
    call(bus, SHORTCUTS, method, body).await?;
    let (_, message) = next(&mut [&mut responses]).await?;
    let (response, results): (u32, HashMap<String, OwnedVariant>) =
        message.body().deserialize().map_err(bad_reply)?;
    if response != 0 {
        tracing::warn!(method, response, "the portal refused the hotkey");
        return HOTKEY_REFUSED.into();
    }
    Ok(results)
}

fn session_handle(results: &HashMap<String, OwnedVariant>) -> Result<OwnedObjectPath, Error> {
    let handle = results.get("session_handle").ok_or_else(|| {
        tracing::warn!("the portal created a session without a handle");
        PORTAL_FAILED
    })?;
    match &**handle {
        Variant::ObjectPath(path) => Ok(path.clone().into()),
        Variant::Str(path) => OwnedObjectPath::try_from(path.as_str()).map_err(|error| {
            tracing::warn!(%error, "the session handle is not an object path");
            PORTAL_FAILED.into()
        }),
        other => {
            tracing::warn!(?other, "the session handle is not an object path");
            PORTAL_FAILED.into()
        }
    }
}

async fn signals(
    bus: &Connection,
    sender: &str,
    interface: &str,
    member: Option<&str>,
    path: &str,
    first: Option<&str>,
) -> Result<MessageStream, Error> {
    let mut rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(sender)
        .interface(interface)
        .path(path);
    if let Some(member) = member {
        rule = rule.member(member);
    }
    if let Some(first) = first {
        rule = rule.arg(0, first);
    }
    let rule = rule.build().map_err(bad_reply)?;
    MessageStream::for_match_rule(rule, bus, None)
        .await
        .map_err(|error| {
            tracing::warn!(%error, interface, member, "cannot listen to a portal signal");
            PORTAL_FAILED.into()
        })
}

async fn next(streams: &mut [&mut MessageStream]) -> Result<(usize, Message), Error> {
    let (index, item) = poll_fn(|cx| {
        for (index, stream) in streams.iter_mut().enumerate() {
            if let Poll::Ready(item) = Pin::new(&mut **stream).poll_next(cx) {
                return Poll::Ready((index, item));
            }
        }
        Poll::Pending
    })
    .await;
    match item {
        Some(Ok(message)) => Ok((index, message)),
        Some(Err(error)) => {
            tracing::warn!(%error, "the portal connection failed");
            PORTAL_FAILED.into()
        }
        None => {
            tracing::warn!("the session bus closed the connection");
            PORTAL_FAILED.into()
        }
    }
}

fn bad_reply(error: zbus::Error) -> Error {
    tracing::warn!(%error, "the portal sent an unexpected message");
    PORTAL_FAILED.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises telling a press of the hotkey from its autorepeat.
    // Simulates the portal's Activated signals of a held key, however far
    // apart they come, and its Deactivated on release.
    #[test]
    fn ignores_the_autorepeat_of_a_held_hotkey() {
        let mut repeats = Repeats::default();
        // The first activation is a press; those that repeat it are not.
        assert!(repeats.press());
        assert!(!repeats.press());
        assert!(!repeats.press());
        // After the release, the next activation is a press again.
        repeats.release();
        assert!(repeats.press());
        assert!(!repeats.press());
    }
}
