use std::{
    collections::HashMap,
    future::poll_fn,
    num::NonZeroU32,
    pin::Pin,
    sync::{Arc, Mutex, PoisonError},
    task::{Poll, Waker},
    thread,
};

use smithay_client_toolkit::reexports::calloop::channel::Sender;
use zbus::{
    Connection, MatchRule, Message, MessageStream, ObjectPath, OwnedVariant, Variant,
    export::futures_core::Stream,
    fdo,
    message::{Flags, Type},
};

use crate::{Error, Request, errors::kind::*};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
const MENU_PATH: &str = "/MenuBar";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const INTROSPECTABLE: &str = "org.freedesktop.DBus.Introspectable";
const BUS: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";
const SERVICE_UNKNOWN: &str = "org.freedesktop.DBus.Error.ServiceUnknown";
const NAME_HAS_NO_OWNER: &str = "org.freedesktop.DBus.Error.NameHasNoOwner";
const ROOT: i32 = 0;
const SHOW_HIDE: i32 = 1;
const QUIT: i32 = 2;
const ABOUT: i32 = 3;
const SEPARATOR: i32 = 4;
const ITEMS: [i32; 5] = [ROOT, SHOW_HIDE, ABOUT, SEPARATOR, QUIT];
const REVISION: u32 = 1;
const MENU_VERSION: u32 = 2;

const ITEM_XML: &str = r#"<!DOCTYPE node PUBLIC "-//freedesktop//DTD D-BUS Object Introspection 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd">
<node>
  <interface name="org.freedesktop.DBus.Introspectable">
    <method name="Introspect">
      <arg name="xml" type="s" direction="out"/>
    </method>
  </interface>
  <interface name="org.freedesktop.DBus.Properties">
    <method name="Get">
      <arg name="interface" type="s" direction="in"/>
      <arg name="name" type="s" direction="in"/>
      <arg name="value" type="v" direction="out"/>
    </method>
    <method name="GetAll">
      <arg name="interface" type="s" direction="in"/>
      <arg name="properties" type="a{sv}" direction="out"/>
    </method>
  </interface>
  <interface name="org.kde.StatusNotifierItem">
    <property name="Category" type="s" access="read"/>
    <property name="Id" type="s" access="read"/>
    <property name="Title" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="WindowId" type="i" access="read"/>
    <property name="IconThemePath" type="s" access="read"/>
    <property name="IconName" type="s" access="read"/>
    <property name="Menu" type="o" access="read"/>
    <property name="ItemIsMenu" type="b" access="read"/>
    <method name="Activate">
      <arg name="x" type="i" direction="in"/>
      <arg name="y" type="i" direction="in"/>
    </method>
    <method name="SecondaryActivate">
      <arg name="x" type="i" direction="in"/>
      <arg name="y" type="i" direction="in"/>
    </method>
    <method name="ProvideXdgActivationToken">
      <arg name="token" type="s" direction="in"/>
    </method>
    <method name="Scroll">
      <arg name="delta" type="i" direction="in"/>
      <arg name="orientation" type="s" direction="in"/>
    </method>
  </interface>
</node>
"#;

const MENU_XML: &str = r#"<!DOCTYPE node PUBLIC "-//freedesktop//DTD D-BUS Object Introspection 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd">
<node>
  <interface name="org.freedesktop.DBus.Introspectable">
    <method name="Introspect">
      <arg name="xml" type="s" direction="out"/>
    </method>
  </interface>
  <interface name="org.freedesktop.DBus.Properties">
    <method name="Get">
      <arg name="interface" type="s" direction="in"/>
      <arg name="name" type="s" direction="in"/>
      <arg name="value" type="v" direction="out"/>
    </method>
    <method name="GetAll">
      <arg name="interface" type="s" direction="in"/>
      <arg name="properties" type="a{sv}" direction="out"/>
    </method>
  </interface>
  <interface name="com.canonical.dbusmenu">
    <property name="Version" type="u" access="read"/>
    <property name="Status" type="s" access="read"/>
    <method name="GetLayout">
      <arg name="parentId" type="i" direction="in"/>
      <arg name="recursionDepth" type="i" direction="in"/>
      <arg name="propertyNames" type="as" direction="in"/>
      <arg name="revision" type="u" direction="out"/>
      <arg name="layout" type="(ia{sv}av)" direction="out"/>
    </method>
    <method name="GetGroupProperties">
      <arg name="ids" type="ai" direction="in"/>
      <arg name="propertyNames" type="as" direction="in"/>
      <arg name="properties" type="a(ia{sv})" direction="out"/>
    </method>
    <method name="GetProperty">
      <arg name="id" type="i" direction="in"/>
      <arg name="name" type="s" direction="in"/>
      <arg name="value" type="v" direction="out"/>
    </method>
    <method name="Event">
      <arg name="id" type="i" direction="in"/>
      <arg name="eventId" type="s" direction="in"/>
      <arg name="data" type="v" direction="in"/>
      <arg name="timestamp" type="u" direction="in"/>
    </method>
    <method name="AboutToShow">
      <arg name="id" type="i" direction="in"/>
      <arg name="needUpdate" type="b" direction="out"/>
    </method>
    <signal name="ItemsPropertiesUpdated">
      <arg name="updatedProps" type="a(ia{sv})"/>
      <arg name="removedProps" type="a(ias)"/>
    </signal>
    <signal name="LayoutUpdated">
      <arg name="revision" type="u"/>
      <arg name="parent" type="i"/>
    </signal>
  </interface>
</node>
"#;

type Properties = HashMap<&'static str, Variant<'static>>;
type Layout = (i32, Properties, Vec<Variant<'static>>);
type Command = (Order, Option<String>);
type Answer = (Result<Message, fdo::Error>, Option<Command>);
type Commands = Sender<Command>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Order {
    Request(Request),
    About,
}

pub struct Icon {
    shared: Arc<Shared>,
}

struct Shared(Mutex<Wanted>);

struct Wanted {
    shown: bool,
    changed: bool,
    stopped: bool,
    waker: Option<Waker>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Object {
    Item,
    Menu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Method {
    Introspect(Object),
    Get(Object),
    GetAll(Object),
    Activate,
    ProvideToken,
    Scroll,
    GetLayout,
    GetGroupProperties,
    GetProperty,
    Event,
    AboutToShow,
}

enum Next {
    Message(Option<zbus::Result<Message>>),
    Watcher(Option<zbus::Result<Message>>),
    Shown(bool),
    Stop,
}

struct Item {
    app_id: String,
    title: String,
    shown: bool,
    token: Option<String>,
}

impl Icon {
    pub fn set_shown(&self, shown: bool) {
        let mut wanted = self.shared.lock();
        if wanted.shown != shown {
            wanted.shown = shown;
            wanted.changed = true;
            if let Some(waker) = wanted.waker.take() {
                waker.wake();
            }
        }
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        let mut wanted = self.shared.lock();
        wanted.stopped = true;
        if let Some(waker) = wanted.waker.take() {
            waker.wake();
        }
    }
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, Wanted> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn poll(&self, waker: &Waker) -> Option<Next> {
        let mut wanted = self.lock();
        if wanted.stopped {
            return Some(Next::Stop);
        }
        if std::mem::take(&mut wanted.changed) {
            return Some(Next::Shown(wanted.shown));
        }
        wanted.waker = Some(waker.clone());
        None
    }
}

pub(crate) fn spawn(app_id: String, title: String, shown: bool, sender: Commands) -> Icon {
    let shared = Arc::new(Shared(Mutex::new(Wanted {
        shown,
        changed: false,
        stopped: false,
        waker: None,
    })));
    let served = shared.clone();
    let spawned = thread::Builder::new()
        .name("icon".to_owned())
        .spawn(move || {
            let item = Item {
                app_id,
                title,
                shown,
                token: None,
            };
            if let Err(error) = zbus::block_on(run(item, &served, &sender)) {
                tracing::warn!(%error, "the top-bar icon is not available");
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "cannot start the D-Bus thread, so the top bar shows no icon");
    }
    Icon { shared }
}

async fn run(mut item: Item, shared: &Shared, sender: &Commands) -> Result<(), Error> {
    let bus = Connection::session().await.map_err(|error| {
        tracing::warn!(%error, "cannot connect to the session bus");
        NO_SESSION_BUS
    })?;
    let mut messages = MessageStream::from(&bus);
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(BUS)
        .interface(BUS)
        .member("NameOwnerChanged")
        .path(BUS_PATH)
        .arg(0, WATCHER)
        .build()
        .map_err(|error| {
            tracing::warn!(%error, "cannot build the rule for the StatusNotifierWatcher");
            ICON_FAILED
        })?;
    let mut watchers = MessageStream::for_match_rule(rule, &bus, None)
        .await
        .map_err(|error| {
            tracing::warn!(%error, "cannot watch for a StatusNotifierWatcher");
            ICON_FAILED
        })?;
    let mut registration = register(&bus).await;
    loop {
        let message = match next(&mut messages, &mut watchers, shared).await {
            Next::Stop => return Ok(()),
            Next::Shown(shown) => {
                if item.shown != shown {
                    item.shown = shown;
                    changed(&bus, &item).await;
                }
                continue;
            }
            Next::Watcher(Some(Ok(signal))) => {
                let owners: Result<(String, String, String), _> = signal.body().deserialize();
                if let Ok((_, _, owner)) = owners
                    && !owner.is_empty()
                {
                    tracing::info!("a StatusNotifierWatcher started");
                    registration = register(&bus).await;
                }
                continue;
            }
            Next::Message(Some(Ok(message))) => message,
            Next::Message(Some(Err(error))) | Next::Watcher(Some(Err(error))) => {
                tracing::warn!(%error, "the session bus connection failed");
                return ICON_FAILED.into();
            }
            Next::Message(None) | Next::Watcher(None) => {
                tracing::warn!("the session bus closed the connection, so the icon goes");
                return ICON_FAILED.into();
            }
        };
        let header = message.header();
        match message.message_type() {
            Type::MethodCall => {}
            Type::MethodReturn | Type::Error
                if registration.is_some() && header.reply_serial() == registration =>
            {
                registered(&message);
                registration = None;
                continue;
            }
            Type::MethodReturn | Type::Error | Type::Signal => continue,
        }
        let (answer, request) = item.answer(&message);
        let wanted = !header.primary().flags().contains(Flags::NO_REPLY_EXPECTED);
        let replied = match answer {
            Ok(_) if !wanted => Ok(()),
            Ok(reply) => bus.send(&reply).await,
            Err(error) if !wanted => {
                tracing::info!(%error, "a call to the top-bar icon failed");
                Ok(())
            }
            Err(error) => bus.reply_dbus_error(&header, error).await,
        };
        if let Err(error) = replied {
            tracing::warn!(%error, "cannot answer a call to the top-bar icon");
        }
        if let Some((request, token)) = request {
            tracing::info!(
                ?request,
                token = token.is_some(),
                "the top-bar icon got a command"
            );
            if sender.send((request, token)).is_err() {
                return Ok(());
            }
        }
    }
}

async fn register(bus: &Connection) -> Option<NonZeroU32> {
    let message = Message::method_call(WATCHER_PATH, "RegisterStatusNotifierItem")
        .destination(WATCHER)
        .interface(WATCHER)
        .with_flags(Flags::NO_AUTO_START)
        .build(&(ITEM_PATH,));
    let message = match message {
        Ok(message) => message,
        Err(error) => {
            tracing::warn!(%error, "cannot build the registration of the top-bar icon");
            return None;
        }
    };
    let serial = message.primary_header().serial_num();
    match bus.send(&message).await {
        Ok(()) => Some(serial),
        Err(error) => {
            tracing::warn!(%error, "cannot register the top-bar icon");
            None
        }
    }
}

fn registered(reply: &Message) {
    let header = reply.header();
    let error = match reply.message_type() {
        Type::Error => header.error_name().map(|name| name.as_str().to_owned()),
        Type::MethodReturn | Type::MethodCall | Type::Signal => {
            tracing::info!("the StatusNotifierWatcher took the top-bar icon");
            return;
        }
    };
    if matches!(error.as_deref(), Some(SERVICE_UNKNOWN | NAME_HAS_NO_OWNER)) {
        tracing::info!(
            "no StatusNotifierWatcher runs, so the top bar shows no icon until one starts"
        );
        return;
    }
    let text: Option<String> = reply.body().deserialize().ok();
    tracing::warn!(
        error,
        text,
        "the StatusNotifierWatcher refused the top-bar icon"
    );
}

async fn changed(bus: &Connection, item: &Item) {
    let updated: Vec<(i32, Properties)> = item
        .menu_properties(SHOW_HIDE)
        .map(|properties| (SHOW_HIDE, properties))
        .into_iter()
        .collect();
    let removed: Vec<(i32, Vec<&str>)> = Vec::new();
    let signal =
        Message::signal(MENU_PATH, MENU, "ItemsPropertiesUpdated").build(&(updated, removed));
    let sent = match signal {
        Ok(signal) => bus.send(&signal).await,
        Err(error) => Err(error),
    };
    if let Err(error) = sent {
        tracing::warn!(%error, "cannot tell the top bar that the menu changed");
    }
}

async fn next(messages: &mut MessageStream, watchers: &mut MessageStream, shared: &Shared) -> Next {
    poll_fn(|cx| {
        if let Some(next) = shared.poll(cx.waker()) {
            return Poll::Ready(next);
        }
        if let Poll::Ready(watcher) = Pin::new(&mut *watchers).poll_next(cx) {
            return Poll::Ready(Next::Watcher(watcher));
        }
        Pin::new(&mut *messages).poll_next(cx).map(Next::Message)
    })
    .await
}

fn route(path: Option<&str>, interface: Option<&str>, member: &str) -> Result<Method, fdo::Error> {
    let object = match path {
        Some(ITEM_PATH) => Object::Item,
        Some(MENU_PATH) => Object::Menu,
        _ => {
            return Err(fdo::Error::UnknownObject(format!(
                "rappel has no object at {}",
                path.unwrap_or_default()
            )));
        }
    };
    let own = match object {
        Object::Item => ITEM,
        Object::Menu => MENU,
    };
    let is = |name: &str| interface.is_none_or(|interface| interface == name);
    match (object, member) {
        (_, "Introspect") if is(INTROSPECTABLE) => Ok(Method::Introspect(object)),
        (_, "Get") if is(PROPERTIES) => Ok(Method::Get(object)),
        (_, "GetAll") if is(PROPERTIES) => Ok(Method::GetAll(object)),
        (Object::Item, "Activate" | "SecondaryActivate") if is(ITEM) => Ok(Method::Activate),
        (Object::Item, "ProvideXdgActivationToken") if is(ITEM) => Ok(Method::ProvideToken),
        (Object::Item, "Scroll") if is(ITEM) => Ok(Method::Scroll),
        (Object::Menu, "GetLayout") if is(MENU) => Ok(Method::GetLayout),
        (Object::Menu, "GetGroupProperties") if is(MENU) => Ok(Method::GetGroupProperties),
        (Object::Menu, "GetProperty") if is(MENU) => Ok(Method::GetProperty),
        (Object::Menu, "Event") if is(MENU) => Ok(Method::Event),
        (Object::Menu, "AboutToShow") if is(MENU) => Ok(Method::AboutToShow),
        _ if [own, PROPERTIES, INTROSPECTABLE].into_iter().any(is) => Err(
            fdo::Error::UnknownMethod(format!("the top-bar icon has no method {member}")),
        ),
        _ => Err(fdo::Error::UnknownInterface(format!(
            "the top-bar icon has no interface {}",
            interface.unwrap_or_default()
        ))),
    }
}

impl Item {
    fn answer(&mut self, call: &Message) -> Answer {
        let header = call.header();
        let method = route(
            header.path().map(|path| path.as_str()),
            header.interface().map(|interface| interface.as_str()),
            header.member().map_or("", |member| member.as_str()),
        );
        let mut request = None;
        let reply = method.and_then(|method| {
            let body = call.body();
            let reply = Message::method_return(&header);
            let built = match method {
                Method::Introspect(Object::Item) => reply.build(&(ITEM_XML,)),
                Method::Introspect(Object::Menu) => reply.build(&(MENU_XML,)),
                Method::Get(object) => {
                    let (interface, name): (String, String) = arguments(&body, "ss")?;
                    let value = self
                        .properties(object, &interface)?
                        .remove(name.as_str())
                        .ok_or_else(|| {
                            fdo::Error::UnknownProperty(format!(
                                "{interface} has no property {name}"
                            ))
                        })?;
                    reply.build(&(value,))
                }
                Method::GetAll(object) => {
                    let (interface,): (String,) = arguments(&body, "s")?;
                    reply.build(&(self.properties(object, &interface)?,))
                }
                Method::Activate => {
                    let _: (i32, i32) = arguments(&body, "ii")?;
                    request = Some((Order::Request(Request::Toggle), self.token.take()));
                    reply.build(&())
                }
                Method::ProvideToken => {
                    let (token,): (String,) = arguments(&body, "s")?;
                    self.token = Some(token).filter(|token| !token.is_empty());
                    reply.build(&())
                }
                Method::Scroll => {
                    let _: (i32, String) = arguments(&body, "is")?;
                    reply.build(&())
                }
                Method::GetLayout => {
                    let (parent, depth, names): (i32, i32, Vec<String>) = arguments(&body, "iias")?;
                    reply.build(&(REVISION, self.layout(parent, depth, &names)?))
                }
                Method::GetGroupProperties => {
                    let (ids, names): (Vec<i32>, Vec<String>) = arguments(&body, "aias")?;
                    reply.build(&(self.group(&ids, &names),))
                }
                Method::GetProperty => {
                    let (id, name): (i32, String) = arguments(&body, "is")?;
                    let value = self
                        .menu_properties(id)
                        .and_then(|mut properties| properties.remove(name.as_str()))
                        .ok_or_else(|| {
                            fdo::Error::InvalidArgs(format!(
                                "the menu has no property {name} on item {id}"
                            ))
                        })?;
                    reply.build(&(value,))
                }
                Method::Event => {
                    let (id, event, _, _): (i32, String, OwnedVariant, u32) =
                        arguments(&body, "isvu")?;
                    request = self.event(id, &event)?;
                    reply.build(&())
                }
                Method::AboutToShow => {
                    let (id,): (i32,) = arguments(&body, "i")?;
                    self.menu_properties(id).ok_or_else(|| unknown_item(id))?;
                    reply.build(&(false,))
                }
            };
            built.map_err(|error| fdo::Error::Failed(format!("cannot build the reply: {error}")))
        });
        (reply, request)
    }

    fn properties(&self, object: Object, interface: &str) -> Result<Properties, fdo::Error> {
        match (object, interface) {
            (Object::Item, ITEM) => Ok(HashMap::from([
                ("Category", Variant::from("ApplicationStatus")),
                ("Id", Variant::from(self.app_id.clone())),
                ("Title", Variant::from(self.title.clone())),
                ("Status", Variant::from("Active")),
                ("WindowId", Variant::from(0i32)),
                ("IconThemePath", Variant::from("")),
                (
                    "IconName",
                    Variant::from(format!("{}-symbolic", self.app_id)),
                ),
                (
                    "Menu",
                    Variant::from(ObjectPath::from_static_str_unchecked(MENU_PATH)),
                ),
                ("ItemIsMenu", Variant::from(false)),
            ])),
            (Object::Menu, MENU) => Ok(HashMap::from([
                ("Version", Variant::from(MENU_VERSION)),
                ("Status", Variant::from("normal")),
            ])),
            _ => Err(fdo::Error::UnknownInterface(format!(
                "the object has no interface {interface}"
            ))),
        }
    }

    fn layout(&self, id: i32, depth: i32, names: &[String]) -> Result<Layout, fdo::Error> {
        let properties = self.menu_properties(id).ok_or_else(|| unknown_item(id))?;
        let children = match depth {
            0 => Vec::new(),
            _ => self
                .children(id)
                .into_iter()
                .map(|child| {
                    self.layout(child, depth.saturating_sub(1), names)
                        .map(Variant::from)
                })
                .collect::<Result<_, _>>()?,
        };
        Ok((id, filtered(properties, names), children))
    }

    fn group(&self, ids: &[i32], names: &[String]) -> Vec<(i32, Properties)> {
        let ids = match ids.is_empty() {
            true => self.ids(),
            false => ids.to_vec(),
        };
        ids.into_iter()
            .filter_map(|id| Some((id, filtered(self.menu_properties(id)?, names))))
            .collect()
    }

    fn event(&mut self, id: i32, event: &str) -> Result<Option<Command>, fdo::Error> {
        self.menu_properties(id).ok_or_else(|| unknown_item(id))?;
        let order = match (id, event) {
            (SHOW_HIDE, "clicked") if self.shown => Order::Request(Request::Hide),
            (SHOW_HIDE, "clicked") => Order::Request(Request::Show),
            (ABOUT, "clicked") => Order::About,
            (QUIT, "clicked") => Order::Request(Request::Quit),
            _ => return Ok(None),
        };
        Ok(Some((order, self.token.take())))
    }

    fn ids(&self) -> Vec<i32> {
        ITEMS.to_vec()
    }

    fn children(&self, id: i32) -> Vec<i32> {
        match id {
            ROOT => vec![SHOW_HIDE, ABOUT, SEPARATOR, QUIT],
            _ => Vec::new(),
        }
    }

    fn menu_properties(&self, id: i32) -> Option<Properties> {
        let (name, value) = match id {
            ROOT => ("children-display", "submenu"),
            SHOW_HIDE if self.shown => ("label", "Hide"),
            SHOW_HIDE => ("label", "Show"),
            ABOUT => ("label", "About"),
            SEPARATOR => ("type", "separator"),
            QUIT => ("label", "Quit"),
            _ => return None,
        };
        Some(HashMap::from([(name, Variant::from(value))]))
    }
}

fn filtered(properties: Properties, names: &[String]) -> Properties {
    if names.is_empty() {
        return properties;
    }
    properties
        .into_iter()
        .filter(|(name, _)| names.iter().any(|wanted| wanted == name))
        .collect()
}

fn arguments<'b, T>(body: &'b zbus::message::Body, signature: &str) -> Result<T, fdo::Error>
where
    T: zbus::wire::DynamicDeserialize<'b>,
{
    body.deserialize()
        .map_err(|error| fdo::Error::InvalidArgs(format!("the method takes {signature}: {error}")))
}

fn unknown_item(id: i32) -> fdo::Error {
    fdo::Error::InvalidArgs(format!("the menu has no item {id}"))
}

#[cfg(test)]
mod tests {
    use zbus::{DynamicType, export::serde::Serialize};

    use super::*;

    type Entry = (i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>);

    fn item(shown: bool) -> Item {
        Item {
            app_id: "io.rbk.rappel".to_owned(),
            title: "rappel".to_owned(),
            shown,
            token: None,
        }
    }

    fn call<B>(item: &mut Item, path: &str, interface: &str, member: &str, body: &B) -> Answer
    where
        B: Serialize + DynamicType,
    {
        let message = Message::method_call(path, member)
            .interface(interface)
            .build(body)
            .unwrap();
        item.answer(&message)
    }

    fn text(value: &OwnedVariant) -> String {
        match &**value {
            Variant::Str(text) => text.as_str().to_owned(),
            Variant::ObjectPath(path) => path.as_str().to_owned(),
            other => panic!("not a string: {other:?}"),
        }
    }

    fn all(item: &mut Item, path: &str, interface: &str) -> HashMap<String, OwnedVariant> {
        let (reply, _) = call(item, path, PROPERTIES, "GetAll", &(interface,));
        let (properties,) = reply.unwrap().body().deserialize().unwrap();
        properties
    }

    fn layout(item: &mut Item, parent: i32, depth: i32, names: &[&str]) -> Entry {
        let (reply, _) = call(item, MENU_PATH, MENU, "GetLayout", &(parent, depth, names));
        let (revision, layout): (u32, Entry) = reply.unwrap().body().deserialize().unwrap();
        assert_eq!(revision, REVISION);
        layout
    }

    fn labels(item: &mut Item, parent: i32) -> Vec<(i32, String)> {
        let (_, _, children) = layout(item, parent, -1, &[]);
        children
            .into_iter()
            .map(|child| {
                let (id, properties, _) = Entry::try_from(child).unwrap();
                let name = properties.get("label").or_else(|| properties.get("type"));
                (id, text(name.unwrap()))
            })
            .collect()
    }

    fn click(item: &mut Item, id: i32, event: &str) -> Answer {
        let body = (id, event, Variant::from(0i32), 0u32);
        call(item, MENU_PATH, MENU, "Event", &body)
    }

    // Exercises the routing of calls to the item and to its menu.
    // Simulates the calls of the AppIndicator extension and of KDE Plasma,
    // with and without an interface, as the D-Bus specification allows, and
    // calls that rappel does not serve.
    #[test]
    fn routes_the_calls_of_the_item_and_the_menu() {
        let item = Some(ITEM_PATH);
        let menu = Some(MENU_PATH);
        // Each object answers the standard interfaces.
        for (path, object) in [(item, Object::Item), (menu, Object::Menu)] {
            assert_eq!(
                route(path, Some(INTROSPECTABLE), "Introspect"),
                Ok(Method::Introspect(object))
            );
            assert_eq!(
                route(path, Some(PROPERTIES), "Get"),
                Ok(Method::Get(object))
            );
            assert_eq!(route(path, None, "GetAll"), Ok(Method::GetAll(object)));
        }
        // A double click and a middle click both activate the item.
        assert_eq!(route(item, Some(ITEM), "Activate"), Ok(Method::Activate));
        assert_eq!(route(item, None, "SecondaryActivate"), Ok(Method::Activate));
        assert_eq!(
            route(item, Some(ITEM), "ProvideXdgActivationToken"),
            Ok(Method::ProvideToken)
        );
        assert_eq!(route(menu, Some(MENU), "GetLayout"), Ok(Method::GetLayout));
        assert_eq!(route(menu, None, "Event"), Ok(Method::Event));
        // The Ayatana form of the middle click, which the extension tries
        // first, is unknown, so that it falls back to SecondaryActivate.
        assert!(matches!(
            route(item, Some(ITEM), "XAyatanaSecondaryActivate"),
            Err(fdo::Error::UnknownMethod(_))
        ));
        // Each object keeps its own methods.
        assert!(matches!(
            route(menu, Some(MENU), "Activate"),
            Err(fdo::Error::UnknownMethod(_))
        ));
        assert!(matches!(
            route(item, Some(MENU), "GetLayout"),
            Err(fdo::Error::UnknownInterface(_))
        ));
        // Another path has no object.
        assert!(matches!(
            route(Some("/"), Some(ITEM), "Activate"),
            Err(fdo::Error::UnknownObject(_))
        ));
    }

    // Exercises the properties of the item and of its menu.
    // Simulates the GetAll that the extension's proxy sends when it takes
    // the item, the Get of Status that it sends to check that the item is
    // alive, and a Get of a property that rappel does not have.
    #[test]
    fn serves_the_properties_of_the_item() {
        let mut item = item(false);
        // The item names rappel, its symbolic icon and its menu, and shows.
        let properties = all(&mut item, ITEM_PATH, ITEM);
        let texts: HashMap<&str, String> =
            ["Id", "Title", "Category", "Status", "IconName", "Menu"]
                .into_iter()
                .map(|name| (name, text(&properties[name])))
                .collect();
        assert_eq!(texts["Id"], "io.rbk.rappel");
        assert_eq!(texts["Title"], "rappel");
        assert_eq!(texts["Category"], "ApplicationStatus");
        assert_eq!(texts["Status"], "Active");
        assert_eq!(texts["IconName"], "io.rbk.rappel-symbolic");
        assert_eq!(texts["Menu"], MENU_PATH);
        assert_eq!(bool::try_from(properties["ItemIsMenu"].clone()), Ok(false));
        // Get reads one property.
        let (reply, _) = call(&mut item, ITEM_PATH, PROPERTIES, "Get", &(ITEM, "Status"));
        let (status,): (OwnedVariant,) = reply.unwrap().body().deserialize().unwrap();
        assert_eq!(text(&status), "Active");
        // A property or an interface that the object lacks fails.
        let (reply, _) = call(&mut item, ITEM_PATH, PROPERTIES, "Get", &(ITEM, "ToolTip"));
        assert!(matches!(reply, Err(fdo::Error::UnknownProperty(_))));
        let (reply, _) = call(&mut item, ITEM_PATH, PROPERTIES, "GetAll", &(MENU,));
        assert!(matches!(reply, Err(fdo::Error::UnknownInterface(_))));
        // The menu gives the version of the dbusmenu API that it follows.
        let properties = all(&mut item, MENU_PATH, MENU);
        assert_eq!(
            u32::try_from(properties["Version"].clone()),
            Ok(MENU_VERSION)
        );
        assert_eq!(text(&properties["Status"]), "normal");
    }

    // Exercises the introspection data of both objects.
    // Simulates the extension, which looks for Activate in it to decide
    // whether a double click activates the item, and checks that every
    // property that rappel serves is declared.
    #[test]
    fn declares_what_it_serves() {
        let mut item = item(false);
        for (path, interface, xml) in [(ITEM_PATH, ITEM, ITEM_XML), (MENU_PATH, MENU, MENU_XML)] {
            // Introspect answers with the object's own data.
            let (reply, _) = call(&mut item, path, INTROSPECTABLE, "Introspect", &());
            let (answered,): (String,) = reply.unwrap().body().deserialize().unwrap();
            assert_eq!(answered, xml);
            // Each property is declared.
            for name in all(&mut item, path, interface).keys() {
                assert!(
                    xml.contains(&format!("<property name=\"{name}\"")),
                    "{name}"
                );
            }
        }
        assert!(ITEM_XML.contains("<method name=\"Activate\">"));
        assert!(!ITEM_XML.contains("XAyatanaSecondaryActivate"));
    }

    // Exercises the layout of the menu and its properties.
    // Simulates the extension, which reads the whole layout with the type
    // properties only and then the properties of each item, KDE Plasma,
    // which reads all of them at once, and a request for an item that the
    // menu lacks.
    #[test]
    fn lays_out_the_menu_as_the_band_is() {
        // A hidden band offers Show, a shown one Hide, and both About and,
        // below a separator, Quit.
        let menu = |label: &str| {
            [
                (SHOW_HIDE, label.to_owned()),
                (ABOUT, "About".to_owned()),
                (SEPARATOR, "separator".to_owned()),
                (QUIT, "Quit".to_owned()),
            ]
        };
        assert_eq!(labels(&mut item(false), ROOT), menu("Show"));
        let mut shown = item(true);
        assert_eq!(labels(&mut shown, ROOT), menu("Hide"));
        // The root opens its items as a submenu.
        let (id, properties, children) = layout(&mut shown, ROOT, 0, &[]);
        assert_eq!(id, ROOT);
        assert_eq!(text(&properties["children-display"]), "submenu");
        assert!(children.is_empty());
        // Only the properties asked for come, here of the items only the
        // type of the separator.
        let (_, _, children) = layout(&mut shown, ROOT, 1, &["type", "children-display"]);
        for child in children {
            let (id, properties, children) = Entry::try_from(child).unwrap();
            assert!(children.is_empty());
            let names: Vec<&str> = properties.keys().map(String::as_str).collect();
            let wanted: &[&str] = if id == SEPARATOR { &["type"] } else { &[] };
            assert_eq!(names, wanted, "{id}");
        }
        // An item has no children.
        let (id, properties, children) = layout(&mut shown, QUIT, -1, &[]);
        assert_eq!((id, text(&properties["label"])), (QUIT, "Quit".to_owned()));
        assert!(children.is_empty());
        let (reply, _) = call(
            &mut shown,
            MENU_PATH,
            MENU,
            "GetLayout",
            &(7, -1, Vec::<&str>::new()),
        );
        assert!(matches!(reply, Err(fdo::Error::InvalidArgs(_))));
        // GetGroupProperties without ids gives every item, and skips an id
        // that the menu lacks.
        let group = |ids: &[i32], names: &[&str]| {
            let (reply, _) = call(
                &mut item(true),
                MENU_PATH,
                MENU,
                "GetGroupProperties",
                &(ids, names),
            );
            let (group,): (Vec<(i32, HashMap<String, OwnedVariant>)>,) =
                reply.unwrap().body().deserialize().unwrap();
            group
        };
        let ids: Vec<i32> = group(&[], &[]).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, ITEMS);
        let separator = group(&[SEPARATOR], &[]);
        assert_eq!(
            (separator[0].0, text(&separator[0].1["type"])),
            (SEPARATOR, "separator".to_owned())
        );
        let quit = group(&[QUIT, 7], &["label"]);
        assert_eq!(quit.len(), 1);
        assert_eq!(
            (quit[0].0, text(&quit[0].1["label"])),
            (QUIT, "Quit".to_owned())
        );
        // AboutToShow asks for no update.
        let (reply, _) = call(&mut shown, MENU_PATH, MENU, "AboutToShow", &(ROOT,));
        assert_eq!(
            reply.unwrap().body().deserialize::<(bool,)>().unwrap(),
            (false,)
        );
    }

    // Exercises the commands that the icon hands to the main loop.
    // Simulates the extension, which provides an activation token before a
    // double click, a middle click and a click on a menu item, a click on
    // each item, About included, the events that only open and close the
    // menu, and a scroll over the icon.
    #[test]
    fn turns_clicks_into_commands() {
        let mut hidden = item(false);
        // A double click toggles the band, with the token provided before.
        let (reply, _) = call(
            &mut hidden,
            ITEM_PATH,
            ITEM,
            "ProvideXdgActivationToken",
            &("t",),
        );
        assert!(reply.is_ok());
        let (reply, request) = call(&mut hidden, ITEM_PATH, ITEM, "Activate", &(0, 0));
        assert!(reply.is_ok());
        assert_eq!(
            request,
            Some((Order::Request(Request::Toggle), Some("t".to_owned())))
        );
        // A token goes with one command only.
        let (_, request) = call(&mut hidden, ITEM_PATH, ITEM, "SecondaryActivate", &(0, 0));
        assert_eq!(request, Some((Order::Request(Request::Toggle), None)));
        // Show shows a hidden band, Hide hides a shown one, Quit quits.
        let _ = call(
            &mut hidden,
            ITEM_PATH,
            ITEM,
            "ProvideXdgActivationToken",
            &("u",),
        );
        let (_, request) = click(&mut hidden, SHOW_HIDE, "clicked");
        assert_eq!(
            request,
            Some((Order::Request(Request::Show), Some("u".to_owned())))
        );
        let (_, request) = click(&mut item(true), SHOW_HIDE, "clicked");
        assert_eq!(request, Some((Order::Request(Request::Hide), None)));
        let (_, request) = click(&mut hidden, QUIT, "clicked");
        assert_eq!(request, Some((Order::Request(Request::Quit), None)));
        // About asks for the About window, with the token provided before.
        let (reply, _) = call(
            &mut hidden,
            ITEM_PATH,
            ITEM,
            "ProvideXdgActivationToken",
            &("v",),
        );
        assert!(reply.is_ok());
        let (_, request) = click(&mut hidden, ABOUT, "clicked");
        assert_eq!(request, Some((Order::About, Some("v".to_owned()))));
        // Opening and closing the menu, and a click on its root or on the
        // separator, do nothing.
        let events = [
            (ROOT, "opened"),
            (ROOT, "closed"),
            (ROOT, "clicked"),
            (SEPARATOR, "clicked"),
        ];
        for (id, event) in events {
            let (reply, request) = click(&mut hidden, id, event);
            assert!(reply.is_ok());
            assert_eq!(request, None);
        }
        // A click on an item that the menu lacks fails.
        let (reply, request) = click(&mut hidden, 7, "clicked");
        assert!(matches!(reply, Err(fdo::Error::InvalidArgs(_))));
        assert_eq!(request, None);
        // A scroll over the icon does nothing, and does not fail.
        let (reply, request) = call(&mut hidden, ITEM_PATH, ITEM, "Scroll", &(1, "vertical"));
        assert!(reply.is_ok());
        assert_eq!(request, None);
    }
}
