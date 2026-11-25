use std::{
    collections::{HashMap, VecDeque},
    future::poll_fn,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::{Poll, Waker},
    thread,
};

use smithay_client_toolkit::reexports::calloop::channel::Sender;
use zbus::{Connection, Message, MessageStream, OwnedVariant, Variant};

use crate::{
    Error,
    errors::kind::*,
    portal::{BUS, BUS_PATH, PORTAL, PORTAL_PATH, REGISTRY, call, poll_next, signals},
};

const NOTIFICATION: &str = "org.freedesktop.portal.Notification";
const ACTION: &str = "show";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub id: String,
    pub title: String,
    pub body: String,
}

pub(crate) struct Outbox(Mutex<Mail>);

#[derive(Default)]
struct Mail {
    notices: VecDeque<Notice>,
    waker: Option<Waker>,
    ended: bool,
}

enum Next {
    Notice(Notice),
    Signal(usize, Message),
}

impl Outbox {
    fn lock(&self) -> MutexGuard<'_, Mail> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn send(&self, notice: Notice) {
        let mut mail = self.lock();
        if mail.ended {
            return;
        }
        match mail
            .notices
            .iter_mut()
            .find(|queued| queued.id == notice.id)
        {
            Some(queued) => *queued = notice,
            None => mail.notices.push_back(notice),
        }
        if let Some(waker) = mail.waker.take() {
            waker.wake();
        }
    }

    fn poll(&self, waker: &Waker) -> Option<Notice> {
        let mut mail = self.lock();
        let notice = mail.notices.pop_front();
        if notice.is_none() {
            mail.waker = Some(waker.clone());
        }
        notice
    }

    fn end(&self) {
        let mut mail = self.lock();
        mail.ended = true;
        mail.notices.clear();
        mail.waker = None;
    }
}

pub(crate) fn spawn(app_id: String, clicks: Sender<String>) -> Arc<Outbox> {
    let outbox = Arc::new(Outbox(Mutex::default()));
    let mail = outbox.clone();
    let spawned = thread::Builder::new()
        .name("dbus-notify".to_owned())
        .spawn(move || {
            if let Err(error) = zbus::block_on(run(&app_id, &mail, &clicks)) {
                tracing::warn!(%error, "desktop notifications stopped, so rappel drops them");
            }
            mail.end();
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "cannot start the D-Bus thread, so rappel drops desktop notifications");
        outbox.end();
    }
    outbox
}

async fn run(app_id: &str, outbox: &Outbox, clicks: &Sender<String>) -> Result<(), Error> {
    let bus = Connection::session().await.map_err(|error| {
        tracing::warn!(%error, "cannot connect to the session bus");
        NO_SESSION_BUS
    })?;
    register(&bus, app_id).await;
    let mut invoked = signals(
        &bus,
        PORTAL,
        NOTIFICATION,
        Some("ActionInvoked"),
        PORTAL_PATH,
        None,
    )
    .await?;
    let mut owners = signals(
        &bus,
        BUS,
        BUS,
        Some("NameOwnerChanged"),
        BUS_PATH,
        Some(PORTAL),
    )
    .await?;
    loop {
        match next(outbox, &mut [&mut invoked, &mut owners]).await? {
            Next::Notice(notice) => post(&bus, &notice).await,
            Next::Signal(0, message) => {
                if let Some(id) = clicked(&message)
                    && clicks.send(id).is_err()
                {
                    return Ok(());
                }
            }
            Next::Signal(_, message) => {
                if started(&message) {
                    tracing::info!("the desktop portal started again");
                    register(&bus, app_id).await;
                }
            }
        }
    }
}

async fn register(bus: &Connection, app_id: &str) {
    let options = HashMap::<&str, Variant>::new();
    if call(bus, REGISTRY, "Register", &(app_id, options))
        .await
        .is_err()
    {
        tracing::warn!(
            "the desktop portal did not register rappel, so GNOME Shell shows its notifications only \
             when rappel runs in its systemd unit"
        );
    }
}

async fn next(outbox: &Outbox, streams: &mut [&mut MessageStream]) -> Result<Next, Error> {
    poll_fn(|cx| {
        if let Poll::Ready(next) = poll_next(streams, cx) {
            return Poll::Ready(next.map(|(index, message)| Next::Signal(index, message)));
        }
        match outbox.poll(cx.waker()) {
            Some(notice) => Poll::Ready(Ok(Next::Notice(notice))),
            None => Poll::Pending,
        }
    })
    .await
}

async fn post(bus: &Connection, notice: &Notice) {
    let mut notification = HashMap::from([
        ("title", Variant::from(notice.title.as_str())),
        ("default-action", Variant::from(ACTION)),
    ]);
    if !notice.body.is_empty() {
        notification.insert("body", Variant::from(notice.body.as_str()));
    }
    let body = (notice.id.as_str(), notification);
    if call(bus, NOTIFICATION, "AddNotification", &body)
        .await
        .is_ok()
    {
        tracing::info!("the desktop portal took a notification");
    }
}

fn clicked(message: &Message) -> Option<String> {
    let invoked: Result<(String, String, Vec<OwnedVariant>), _> = message.body().deserialize();
    let (id, action, _) = invoked
        .inspect_err(|error| tracing::info!(%error, "skipped a click that cannot be read"))
        .ok()?;
    (action == ACTION).then_some(id)
}

fn started(message: &Message) -> bool {
    let changed: Result<(String, String, String), _> = message.body().deserialize();
    changed.is_ok_and(|(_, _, owner)| !owner.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(id: &str, body: &str) -> Notice {
        Notice {
            id: id.to_owned(),
            title: "t".to_owned(),
            body: body.to_owned(),
        }
    }

    // Exercises the outbox: a notice of an id that waits replaces the one
    // before it in its place, so the queue holds one notice per id, and an
    // ended outbox takes nothing.
    // Simulates two tabs that post while the D-Bus thread is busy, one of
    // them twice, and a thread that stopped.
    #[test]
    fn keeps_one_waiting_notice_per_id() {
        let outbox = Outbox(Mutex::default());
        let waker = Waker::noop();
        outbox.send(notice("a", "1"));
        outbox.send(notice("b", "1"));
        outbox.send(notice("a", "2"));
        // The newer notice of a took the place of the older.
        assert_eq!(outbox.poll(waker), Some(notice("a", "2")));
        assert_eq!(outbox.poll(waker), Some(notice("b", "1")));
        assert_eq!(outbox.poll(waker), None);
        // Once the thread ends, the outbox drops what it is given.
        outbox.end();
        outbox.send(notice("a", "3"));
        assert_eq!(outbox.poll(waker), None);
    }

    // Exercises the signals: a click on the default action gives the id of
    // its notification, and other actions or broken bodies give none; a
    // portal that gets an owner started again, and one that loses it did
    // not.
    // Simulates the portal's ActionInvoked and the bus's NameOwnerChanged.
    #[test]
    fn reads_clicks_and_portal_restarts() {
        let signal = |member: &'static str| Message::signal(PORTAL_PATH, NOTIFICATION, member);
        let empty: Vec<Variant> = Vec::new();
        let click = signal("ActionInvoked")
            .build(&("tab", ACTION, empty.clone()))
            .unwrap();
        assert_eq!(clicked(&click), Some("tab".to_owned()));
        let other = signal("ActionInvoked")
            .build(&("tab", "other", empty))
            .unwrap();
        assert_eq!(clicked(&other), None);
        let broken = signal("ActionInvoked").build(&("tab",)).unwrap();
        assert_eq!(clicked(&broken), None);
        // A new owner of the portal's name is a start, an empty one is not.
        let owner = |new: &str| {
            signal("NameOwnerChanged")
                .build(&(PORTAL, "", new))
                .unwrap()
        };
        assert!(started(&owner(":1.7")));
        assert!(!started(&owner("")));
    }
}
