use std::{
    collections::HashMap,
    fs,
    io::pipe,
    ops::RangeInclusive,
    os::fd::OwnedFd,
    path::PathBuf,
    pin::Pin,
    sync::atomic::{AtomicU32, Ordering},
};

use zbus::export::futures_core::Stream;

use crate::{
    App, Error, Frame,
    errors::kind::*,
    input::Input,
    session::{READY_TIMEOUT, bad_reply, block_on_timeout, call, read_to_end},
};

pub(crate) const NAME: &str = "org.kde.KWin";
pub(crate) const PORTAL_SERVICES: [&str; 2] = [
    "org.freedesktop.portal.Desktop",
    "org.freedesktop.impl.portal.desktop.kde",
];
pub(crate) const ENV: [&str; 2] = ["NODEVICE_SELECT", "KWIN_SCREENSHOT_NO_PERMISSION_CHECKS"];
pub(crate) const PORTALS: &str = "[preferred]\ndefault=kde\n";
pub(crate) const SETTINGS: &str = "[KDE]\nAnimationDurationFactor=0\n";
pub(crate) const WINDOWS_SCRIPT: &str = "\
workspace.stackingOrder.map(window => {
    const rect = window.frameGeometry;
    return {
        id: parseInt(String(window.internalId).replace(/[{}-]/g, '').slice(0, 13), 16),
        app_id: String(window.resourceClass),
        title: window.caption,
        x: Math.round(rect.x),
        y: Math.round(rect.y),
        width: Math.round(rect.width),
        height: Math.round(rect.height),
        focused: window.active,
        minimized: window.minimized,
    };
})";
const SCRIPTING: &str = "org.kde.kwin.Scripting";
const SCRIPTING_PATH: &str = "/Scripting";
const SCRIPT: &str = "org.kde.kwin.Script";
const SCREENSHOT: &str = "org.kde.KWin.ScreenShot2";
const SCREENSHOT_PATH: &str = "/org/kde/KWin/ScreenShot2";
const BLUE_FIRST: RangeInclusive<u32> = 4..=6;
const REPLY: &str = "io.rbk.rappel.Harness";
const REPLY_PATH: &str = "/io/rbk/rappel/Harness";

static SCRIPTS: AtomicU32 = AtomicU32::new(0);

pub(crate) struct Kwin {
    pub(crate) input: Input,
    scripts: PathBuf,
}

impl Kwin {
    pub(crate) fn connect(bus: &zbus::Connection, scripts: PathBuf) -> Result<Kwin, Error> {
        let input = Input::connect(bus)?;
        Ok(Kwin { input, scripts })
    }

    pub(crate) fn eval(&self, bus: &zbus::Connection, script: &str) -> Result<String, Error> {
        let name = format!("rappel-{}", SCRIPTS.fetch_add(1, Ordering::Relaxed));
        let file = self.scripts.join(format!("{name}.js"));
        let own = bus.unique_name().ok_or(BUS_FAILED)?.to_string();
        fs::write(&file, wrap(&own, &name, script)).map_err(|error| {
            tracing::warn!(%error, file = %file.display(), "cannot write a script for KWin");
            DIR_FAILED
        })?;
        let mut messages = zbus::MessageStream::from(bus);
        let file = file.to_string_lossy();
        let reply = call(
            bus,
            NAME,
            SCRIPTING_PATH,
            SCRIPTING,
            "loadScript",
            &(file.as_ref(), name.as_str()),
        )?;
        let id: i32 = reply.body().deserialize().map_err(bad_reply)?;
        let path = format!("{SCRIPTING_PATH}/Script{id}");
        call(bus, NAME, &path, SCRIPT, "run", &())?;
        let answer = block_on_timeout(
            async {
                loop {
                    let message =
                        std::future::poll_fn(|cx| Pin::new(&mut messages).poll_next(cx)).await?;
                    let Ok(message) = message else { continue };
                    if let Some(answer) = answer(&message, &name) {
                        bus.reply(&message.header(), &()).await.ok()?;
                        return Some(answer);
                    }
                }
            },
            READY_TIMEOUT,
        );
        call(
            bus,
            NAME,
            SCRIPTING_PATH,
            SCRIPTING,
            "unloadScript",
            &(name.as_str(),),
        )?;
        match answer.flatten() {
            Some((true, result)) => Ok(result),
            Some((false, result)) => {
                tracing::info!(script, result, "KWin cannot evaluate the script");
                EVAL_FAILED.into()
            }
            None => {
                tracing::info!(script, "KWin did not answer the script, see its log");
                EVAL_FAILED.into()
            }
        }
    }
}

pub(crate) fn frame(bus: &zbus::Connection, screen: &str) -> Result<Frame, Error> {
    let (reader, writer) = pipe().map_err(|error| {
        tracing::warn!(%error, "cannot make a pipe for the screenshot");
        CAPTURE_FAILED
    })?;
    let options = HashMap::from([
        ("native-resolution", zbus::Variant::from(true)),
        ("hide-caller-windows", zbus::Variant::from(false)),
    ]);
    let reply = call(
        bus,
        NAME,
        SCREENSHOT_PATH,
        SCREENSHOT,
        "CaptureScreen",
        &(screen, options, zbus::Fd::from(OwnedFd::from(writer))),
    )?;
    let body = reply.body();
    let shot: HashMap<String, zbus::Variant> = body.deserialize().map_err(bad_reply)?;
    let field = |name: &str| {
        shot.get(name)
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| {
                tracing::info!(name, "the screenshot has no such number");
                BAD_REPLY
            })
    };
    let (width, height, stride) = (field("width")?, field("height")?, field("stride")?);
    let bytes = read_to_end(OwnedFd::from(reader), READY_TIMEOUT)?;
    let pixels = rgba(&bytes, field("format")?, width, height, stride).ok_or_else(|| {
        tracing::info!(
            size = bytes.len(),
            width,
            height,
            stride,
            "the screenshot cannot be read"
        );
        CAPTURE_FAILED
    })?;
    Ok(Frame {
        width,
        height,
        pts: 0,
        pixels,
    })
}

pub(crate) fn shortcuts(apps: &[App]) -> String {
    apps.iter()
        .filter(|app| !app.shortcuts.is_empty())
        .map(|app| {
            let keys: String = app
                .shortcuts
                .iter()
                .map(|(id, trigger)| format!("{id}={trigger},{trigger},{id}\n"))
                .collect();
            format!("[{id}]\n_k_friendly_name={id}\n{keys}\n", id = app.id)
        })
        .collect()
}

fn wrap(own: &str, name: &str, script: &str) -> String {
    let script = serde_json::Value::from(script);
    format!(
        "(() => {{
            let done = true;
            let result;
            try {{
                result = JSON.stringify(eval({script})) ?? 'null';
            }} catch (error) {{
                done = false;
                result = String(error);
            }}
            callDBus('{own}', '{REPLY_PATH}', '{REPLY}', 'Reply', '{name}', done, result);
        }})();"
    )
}

fn answer(message: &zbus::Message, name: &str) -> Option<(bool, String)> {
    let header = message.header();
    if header
        .interface()
        .is_none_or(|interface| interface != REPLY)
    {
        return None;
    }
    let (script, done, result): (String, bool, String) = message.body().deserialize().ok()?;
    (script == name).then_some((done, result))
}

fn rgba(bytes: &[u8], format: u32, width: u32, height: u32, stride: u32) -> Option<Vec<u8>> {
    let (row, stride) = (width as usize * 4, stride as usize);
    if !BLUE_FIRST.contains(&format)
        || row == 0
        || stride < row
        || bytes.len() < stride * height as usize
    {
        return None;
    }
    let mut pixels: Vec<u8> = bytes
        .chunks(stride)
        .take(height as usize)
        .flat_map(|line| &line[..row])
        .copied()
        .collect();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Some(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the shortcuts that a KWin session starts with.
    // Simulates an app whose shortcut Plasma already confirmed, so that no
    // dialog asks for it, and one without shortcuts.
    #[test]
    fn grants_the_shortcuts_of_apps() {
        let app = |shortcuts: &[(&str, &str)]| App {
            id: "io.rbk.rappel".to_owned(),
            exec: "/bin/rappel".into(),
            shortcuts: shortcuts
                .iter()
                .map(|(id, trigger)| (id.to_string(), trigger.to_string()))
                .collect(),
        };
        // The app gets a group with the current and the default keys of its
        // shortcut and its name.
        assert_eq!(
            shortcuts(&[app(&[("toggle", "F12")])]),
            "[io.rbk.rappel]\n_k_friendly_name=io.rbk.rappel\ntoggle=F12,F12,toggle\n\n"
        );
        // An app without shortcuts gets none.
        assert_eq!(shortcuts(&[app(&[])]), "");
    }

    // Exercises reading a screenshot of KWin.
    // Simulates one with rows that are longer than their pixels, and replies
    // that do not fit.
    #[test]
    fn reads_the_pixels_of_a_screenshot() {
        let bytes = [
            [1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 0],
            [9, 10, 11, 12, 13, 14, 15, 16, 0, 0, 0, 0],
        ]
        .concat();
        // KWin sends blue first, which is swapped with red.
        assert_eq!(
            rgba(&bytes, 6, 2, 2, 12).unwrap(),
            [3, 2, 1, 4, 7, 6, 5, 8, 11, 10, 9, 12, 15, 14, 13, 16]
        );
        // Another format, too few bytes and a stride below the width fail.
        assert!(rgba(&bytes, 18, 2, 2, 12).is_none());
        assert!(rgba(&bytes[1..], 6, 2, 2, 12).is_none());
        assert!(rgba(&bytes, 6, 2, 2, 4).is_none());
    }
}
