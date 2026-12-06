use std::{
    collections::HashMap,
    future::poll_fn,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::{Poll, Waker},
    thread::{self, JoinHandle},
};

use zbus::{
    OwnedVariant, Variant,
    export::futures_core::Stream,
    fdo::{self, RequestNameFlags, RequestNameReply},
    message::Type,
};

use crate::{
    Error, Session,
    errors::kind::*,
    session::{bad_reply, bus_failed, connect},
};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const DEFAULT_ITEM_PATH: &str = "/StatusNotifierItem";
const ITEM: &str = "org.kde.StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const INTROSPECTABLE: &str = "org.freedesktop.DBus.Introspectable";

type Entry = (i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusItem {
    pub name: String,
    pub path: String,
}

pub struct Watcher {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

#[derive(Default)]
struct Shared(Mutex<State>);

#[derive(Default)]
struct State {
    items: Vec<StatusItem>,
    labels: Vec<(i32, String)>,
    stopped: bool,
    waker: Option<Waker>,
}

impl Watcher {
    pub(crate) fn start(address: &str) -> Result<Watcher, Error> {
        let bus = connect(address)?;
        let calls = zbus::MessageStream::from(&bus);
        let rule = zbus::MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(MENU)
            .member("ItemsPropertiesUpdated")
            .build()
            .map_err(bus_failed)?;
        let updates = zbus::block_on(zbus::MessageStream::for_match_rule(rule, &bus, None))
            .map_err(bus_failed)?;
        let reply =
            zbus::block_on(bus.request_name_with_flags(WATCHER, RequestNameFlags::DO_NOT_QUEUE));
        match reply {
            Ok(RequestNameReply::PrimaryOwner) => {}
            Ok(reply) => {
                tracing::info!(?reply, "the StatusNotifierWatcher name is taken");
                return BUS_FAILED.into();
            }
            Err(error) => {
                tracing::info!(%error, "cannot own the StatusNotifierWatcher name");
                return BUS_FAILED.into();
            }
        }
        let shared = Arc::new(Shared::default());
        let served = shared.clone();
        let thread = thread::spawn(move || serve(&bus, calls, updates, &served));
        Ok(Watcher {
            shared,
            thread: Some(thread),
        })
    }

    pub fn items(&self) -> Vec<StatusItem> {
        self.shared.lock().items.clone()
    }

    pub fn labels(&self) -> Vec<(i32, String)> {
        self.shared.lock().labels.clone()
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        {
            let mut state = self.shared.lock();
            state.stopped = true;
            if let Some(waker) = state.waker.take() {
                waker.wake();
            }
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Session {
    pub fn item_property(&self, item: &StatusItem, name: &str) -> Result<String, Error> {
        let reply = self.call(&item.name, &item.path, PROPERTIES, "Get", &(ITEM, name))?;
        let (value,): (OwnedVariant,) = reply.body().deserialize().map_err(bad_reply)?;
        text(&value)
    }

    pub fn introspect(&self, name: &str, path: &str) -> Result<String, Error> {
        let reply = self.call(name, path, INTROSPECTABLE, "Introspect", &())?;
        let (xml,): (String,) = reply.body().deserialize().map_err(bad_reply)?;
        Ok(xml)
    }

    pub fn item_menu(&self, item: &StatusItem) -> Result<Vec<(i32, String)>, Error> {
        let menu = self.item_property(item, "Menu")?;
        let reply = self.call(
            &item.name,
            &menu,
            MENU,
            "GetLayout",
            &(0i32, -1i32, Vec::<&str>::new()),
        )?;
        let (_, (_, _, children)): (u32, Entry) = reply.body().deserialize().map_err(bad_reply)?;
        children
            .into_iter()
            .map(|child| {
                let (id, properties, _) = Entry::try_from(child).map_err(|error| {
                    tracing::info!(%error, "a menu item is not an (ia{{sv}}av)");
                    BAD_REPLY
                })?;
                let name = properties.get("label").or_else(|| properties.get("type"));
                let name = name.map(text).transpose()?;
                Ok((id, name.unwrap_or_default()))
            })
            .collect()
    }

    pub fn click_item_menu(
        &self,
        item: &StatusItem,
        id: i32,
        token: Option<&str>,
    ) -> Result<(), Error> {
        let menu = self.item_property(item, "Menu")?;
        self.provide_token(item, token)?;
        self.call(
            &item.name,
            &menu,
            MENU,
            "Event",
            &(id, "clicked", Variant::from(0i32), 0u32),
        )?;
        Ok(())
    }

    pub fn activate_item(
        &self,
        item: &StatusItem,
        method: &str,
        token: Option<&str>,
    ) -> Result<(), Error> {
        self.provide_token(item, token)?;
        self.call(&item.name, &item.path, ITEM, method, &(0i32, 0i32))?;
        Ok(())
    }

    fn provide_token(&self, item: &StatusItem, token: Option<&str>) -> Result<(), Error> {
        if let Some(token) = token {
            self.call(
                &item.name,
                &item.path,
                ITEM,
                "ProvideXdgActivationToken",
                &(token,),
            )?;
        }
        Ok(())
    }
}

fn serve(
    bus: &zbus::Connection,
    mut calls: zbus::MessageStream,
    mut updates: zbus::MessageStream,
    shared: &Shared,
) {
    zbus::block_on(async {
        loop {
            let next = poll_fn(|cx| {
                {
                    let mut state = shared.lock();
                    if state.stopped {
                        return Poll::Ready(None);
                    }
                    state.waker = Some(cx.waker().clone());
                }
                if let Poll::Ready(update) = Pin::new(&mut updates).poll_next(cx) {
                    return Poll::Ready(Some(update));
                }
                Pin::new(&mut calls).poll_next(cx).map(Some)
            })
            .await;
            let Some(Some(Ok(message))) = next else {
                break;
            };
            if message.message_type() == Type::Signal {
                record(&message, shared);
                continue;
            }
            if message.message_type() != Type::MethodCall {
                continue;
            }
            let header = message.header();
            let member = header.member().map_or("", |member| member.as_str());
            let path = header.path().map(|path| path.as_str());
            let replied = match (path, member) {
                (Some(WATCHER_PATH), "RegisterStatusNotifierItem") => {
                    let service: Result<(String,), _> = message.body().deserialize();
                    match (service, header.sender()) {
                        (Ok((service,)), Some(sender)) => {
                            let item = match service.starts_with('/') {
                                true => StatusItem {
                                    name: sender.to_string(),
                                    path: service,
                                },
                                false => StatusItem {
                                    name: service,
                                    path: DEFAULT_ITEM_PATH.to_owned(),
                                },
                            };
                            tracing::info!(?item, "an item registered with the watcher");
                            shared.lock().items.push(item);
                            bus.reply(&header, &()).await
                        }
                        _ => {
                            let error = fdo::Error::InvalidArgs("the method takes s".to_owned());
                            bus.reply_dbus_error(&header, error).await
                        }
                    }
                }
                _ => {
                    let error =
                        fdo::Error::UnknownMethod(format!("the watcher has no method {member}"));
                    bus.reply_dbus_error(&header, error).await
                }
            };
            if let Err(error) = replied {
                tracing::info!(%error, "the watcher cannot answer a call");
            }
        }
        if let Err(error) = bus.release_name(WATCHER).await {
            tracing::info!(%error, "the watcher cannot give up its name");
        }
    });
}

fn record(signal: &zbus::Message, shared: &Shared) {
    if signal.header().member().map(|member| member.as_str()) != Some("ItemsPropertiesUpdated") {
        return;
    }
    type Updated = Vec<(i32, HashMap<String, OwnedVariant>)>;
    type Removed = Vec<(i32, Vec<String>)>;
    let Ok((updated, _)) = signal.body().deserialize::<(Updated, Removed)>() else {
        tracing::info!("an ItemsPropertiesUpdated signal cannot be read");
        return;
    };
    let labels = updated.into_iter().filter_map(|(id, properties)| {
        let label = text(properties.get("label")?).ok()?;
        Some((id, label))
    });
    shared.lock().labels.extend(labels);
}

fn text(value: &OwnedVariant) -> Result<String, Error> {
    match &**value {
        Variant::Str(text) => Ok(text.as_str().to_owned()),
        Variant::ObjectPath(path) => Ok(path.as_str().to_owned()),
        other => {
            tracing::info!(?other, "the value is not a string");
            BAD_REPLY.into()
        }
    }
}
