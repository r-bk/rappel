mod common;

use std::{
    fs,
    path::Path,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use common::{
    APP_ID, Band, close, close_to, configure, logged, logs, rgb, run, session, shadow, theme,
};
use jiff::Timestamp;
use rappel_harness::{Session, StatusItem, Watcher, Window};
use rappel_ui::{Rgba, StripView};

const ABOUT_TITLE: &str = "About rappel";
const KEY_ESC: u32 = 1;
const BTN_LEFT: u32 = 0x110;
const STRIP: [u8; 3] = [0x2e, 0x2e, 0x32];
const SHOW_HIDE: i32 = 1;
const QUIT: i32 = 2;
const ABOUT: i32 = 3;
const SEPARATOR: i32 = 4;

fn registered(session: &mut Session, watcher: &Watcher) -> StatusItem {
    session
        .wait_for("the icon to register", |_| Ok(watcher.items().pop()))
        .unwrap()
}

fn menu(label: &str) -> Vec<(i32, String)> {
    vec![
        (SHOW_HIDE, label.to_owned()),
        (ABOUT, "About".to_owned()),
        (SEPARATOR, "separator".to_owned()),
        (QUIT, "Quit".to_owned()),
    ]
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("--no-optional-locks")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

fn about_window(session: &Session) -> Option<Window> {
    session
        .windows()
        .unwrap()
        .into_iter()
        .find(|window| window.title == ABOUT_TITLE)
}

fn open_about(session: &mut Session, item: &StatusItem) -> Window {
    let token = session.activation_token(APP_ID).unwrap();
    session.click_item_menu(item, ABOUT, Some(&token)).unwrap();
    let background = theme().palette.background;
    let body = [background.r, background.g, background.b];
    session
        .wait_for("the About window to show", |session| {
            let Some(window) = about_window(session).filter(|window| window.focused) else {
                return Ok(None);
            };
            let frame = session.frame()?;
            let strip = rgb(frame.pixel(window.x as u32 + 8, window.y as u32 + 8));
            let below = rgb(frame.pixel(window.x as u32 + 8, window.y as u32 + 37 + 8));
            Ok((strip == STRIP && below == body).then_some(window))
        })
        .unwrap()
}

fn wait_about_closed(session: &mut Session) {
    session
        .wait_for("the About window to close", |session| {
            Ok(about_window(session).is_none().then_some(()))
        })
        .unwrap();
}

fn wait_band_hidden(session: &mut Session, band: &Band) {
    session
        .wait_for("the band to hide", |session| {
            let windows = session.windows()?;
            let shown = windows
                .iter()
                .any(|window| window.app_id == APP_ID && window.title != ABOUT_TITLE);
            let pixel = rgb(session.frame()?.pixel(band.block.0, band.block.1));
            Ok((!shown && close(pixel, band.desktop)).then_some(()))
        })
        .unwrap();
}

fn logged_about(session: &Session) -> String {
    let log = fs::read_to_string(session.dir().join("log/rappel")).unwrap();
    log.lines()
        .find(|line| line.contains("rappel opens its About window"))
        .unwrap()
        .to_owned()
}

fn check_about(about: &[String]) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sha = &git(&root, &["rev-parse", "HEAD"])[..10];
    let dirty = match git(&root, &["status", "--porcelain"]).is_empty() {
        true => "",
        false => "-dirty",
    };
    let license = fs::read_to_string(root.join("LICENSE-MIT")).unwrap();
    let copyright = license
        .lines()
        .find_map(|line| line.strip_prefix("Copyright "))
        .unwrap();
    assert_eq!(about.len(), 5, "{about:?}");
    assert_eq!(about[0], format!("rappel {}", env!("CARGO_PKG_VERSION")));
    assert_eq!(about[1], format!("commit {sha}{dirty}"));
    let built: u64 = about[2].strip_prefix("built ").unwrap().parse().unwrap();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    assert!(built <= now.as_secs(), "{built}");
    let date = about[3].strip_prefix("date ").unwrap();
    let at = Timestamp::strptime("%Y-%m-%d %H:%M:%S %:z", date).unwrap();
    assert_eq!(at.as_second(), i64::try_from(built).unwrap(), "{date}");
    assert_eq!(about[4], copyright);
}

fn wait_label(session: &mut Session, watcher: &Watcher, item: &StatusItem, label: &str) {
    session
        .wait_for("the menu to follow the band", |session| {
            let told = watcher.labels().last() == Some(&(SHOW_HIDE, label.to_owned()));
            Ok((told && session.item_menu(item)? == menu(label)).then_some(()))
        })
        .unwrap();
}

// Exercises the top-bar icon and its menu.
// Simulates the AppIndicator extension of Ubuntu, which owns the watcher
// before rappel starts, reads the item and its menu, provides an activation
// token before a double click, and sends a click on Show, Hide and Quit.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn serves_its_icon_to_the_top_bar() {
    logs();
    let mut session = session(1);
    let watcher = session.start_watcher().unwrap();
    let mut band = Band::start(&mut session);
    // rappel registers its item, which names its symbolic icon and offers
    // Activate, which the extension looks for before it sends a double
    // click.
    let item = registered(&mut session, &watcher);
    let property = |name| session.item_property(&item, name).unwrap();
    assert_eq!(property("IconName"), "io.rbk.rappel-symbolic");
    assert_eq!(property("Id"), APP_ID);
    assert_eq!(property("Status"), "Active");
    let xml = session.introspect(&item.name, &item.path).unwrap();
    assert!(xml.contains("<method name=\"Activate\">"), "{xml}");
    // The band shows, so the menu offers Hide, and About and, below a
    // separator, Quit.
    assert_eq!(session.item_menu(&item).unwrap(), menu("Hide"));
    // Hide hides the band, and the menu then offers Show.
    session.click_item_menu(&item, SHOW_HIDE, None).unwrap();
    band.wait_hidden(&mut session);
    wait_label(&mut session, &watcher, &item, "Show");
    // Show shows the band with the focus, and the menu offers Hide again.
    session.click_item_menu(&item, SHOW_HIDE, None).unwrap();
    band.wait_shown(&mut session);
    wait_label(&mut session, &watcher, &item, "Hide");
    // A middle click hides the band, which has the focus.
    session
        .activate_item(&item, "SecondaryActivate", None)
        .unwrap();
    band.wait_hidden(&mut session);
    wait_label(&mut session, &watcher, &item, "Show");
    // A double click, with the token that the extension provides, shows
    // the band with the focus.
    let token = session.activation_token(APP_ID).unwrap();
    session
        .activate_item(&item, "Activate", Some(&token))
        .unwrap();
    band.wait_shown(&mut session);
    wait_label(&mut session, &watcher, &item, "Hide");
    // The menu follows a hide from rappel toggle too.
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    band.wait_hidden(&mut session);
    wait_label(&mut session, &watcher, &item, "Show");
    // Quit ends rappel, which exits with success.
    session.click_item_menu(&item, QUIT, None).unwrap();
    let status = session
        .wait_for("rappel to exit", |_| Ok(band.rappel.exit_status()))
        .unwrap();
    assert!(status.success());
}

// Exercises the registration of the icon with a watcher that starts after
// rappel.
// Simulates a session without the AppIndicator extension, in which the
// user turns it on, and then off and on again.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn registers_its_icon_when_a_watcher_starts() {
    logs();
    let mut session = session(1);
    let _band = Band::start(&mut session);
    // Without a watcher rappel says that the top bar shows no icon.
    session
        .wait_for("rappel to find no watcher", |session| {
            Ok(logged(session.dir(), "no StatusNotifierWatcher runs").then_some(()))
        })
        .unwrap();
    // A watcher that starts gets the item.
    let watcher = session.start_watcher().unwrap();
    let item = registered(&mut session, &watcher);
    assert_eq!(session.item_menu(&item).unwrap(), menu("Hide"));
    // A watcher that starts after another stopped gets the item again.
    drop(watcher);
    let watcher = session.start_watcher().unwrap();
    assert_eq!(registered(&mut session, &watcher), item);
}

// Exercises the About window.
// Simulates a click on About in the extension's menu, with the token that
// the extension provides, the window over the desktop once the band hides
// with hide-on-focus-loss on, a larger interface font while the window
// shows, the pointer over the close button, off it and back with the
// button held, and the three ways to close the window: Escape, its close
// button, and the close request that Alt+F4 or the dock send.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_about_in_a_window_of_its_own() {
    logs();
    let mut session = session(1);
    configure(&session, "hide-on-focus-loss #true\n");
    let desktop = session.frame().unwrap();
    let watcher = session.start_watcher().unwrap();
    let mut band = Band::start(&mut session);
    let item = registered(&mut session, &watcher);
    // About opens a window of its own with the focus, under a strip, with
    // rappel's background below it, and the band hides as it loses the
    // focus.
    let window = open_about(&mut session, &item);
    wait_band_hidden(&mut session, &band);
    // The window takes the frame of a libadwaita window: its corner lies
    // outside its rounded corner, 4 px out from its arc, where the shadow
    // covers the desktop.
    let theme = theme();
    let frame = session.frame().unwrap();
    let (x, y) = (window.x, window.y);
    let middle = y + window.height / 2;
    let at = |x: i32, y: i32| rgb(frame.pixel(x as u32, y as u32));
    let under = |x: i32, y: i32| rgb(desktop.pixel(x as u32, y as u32)).map(f64::from);
    let out = 15.0 - 13.5_f64.hypot(13.5);
    let wanted = under(x + 1, y + 1).map(|c| c * (1.0 - shadow(-out)));
    let got = at(x + 1, y + 1);
    assert!(close_to(got, wanted, 3.0), "corner: {got:?} {wanted:?}");
    // Inside the top and the left edge runs a line of white at 7% over the
    // strip and over the background.
    let over = |color: [u8; 3]| color.map(|c| f64::from(c) + (255.0 - f64::from(c)) * 0.07);
    let background = theme.palette.background;
    let body = [background.r, background.g, background.b];
    assert!(
        close_to(at(x + 100, y), over(STRIP), 1.5),
        "{:?}",
        at(x + 100, y)
    );
    assert!(
        close_to(at(x, middle), over(body), 1.5),
        "{:?}",
        at(x, middle)
    );
    // Out from the left edge the shadows darken the desktop, by less the
    // farther out.
    for out in [0, 4, 10, 20] {
        let wanted = under(x - 1 - out, middle).map(|c| c * (1.0 - shadow(f64::from(out) + 0.5)));
        let got = at(x - 1 - out, middle);
        assert!(
            close_to(got, wanted, 2.0),
            "{out} px out: {got:?} {wanted:?}"
        );
    }
    // The window takes the pointer, and its margin lets it through to what
    // lies below, since the window cannot be resized. The pick mode 1 is
    // Clutter's reactive mode.
    let picked = |x: i32, y: i32| -> String {
        session
            .eval(&format!(
                "let a = global.stage.get_actor_at_pos(1, {x}, {y});
                while (a && !a.meta_window) a = a.get_parent();
                a ? a.meta_window.get_wm_class() ?? '' : ''"
            ))
            .unwrap()
    };
    assert_eq!(picked(x + 6, middle), APP_ID);
    assert_ne!(picked(x - 6, middle), APP_ID);
    // rappel shows the version, the first 10 characters of the commit of
    // this tree with its dirty flag, the build time as seconds and as a
    // date, and the copyright line of LICENSE-MIT, and logs them as it opens
    // the window.
    let logged = logged_about(&session);
    let lines: Vec<String> = logged
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect();
    check_about(&lines);
    // A second click on About keeps one window.
    session.click_item_menu(&item, ABOUT, None).unwrap();
    let count = |session: &Session| {
        let windows = session.windows().unwrap();
        windows
            .iter()
            .filter(|window| window.title == ABOUT_TITLE)
            .count()
    };
    assert_eq!(count(&session), 1);
    // A larger interface font makes the open window wider and taller, and
    // the first font gives it its first size again. GNOME Shell draws its
    // top bar in that font too, so the font goes back before the band
    // shows again.
    let before = about_window(&session).unwrap();
    let resized = |session: &mut Session, font: &str, what: &str, grown: bool| {
        session
            .set_setting("org.gnome.desktop.interface", "font-name", font)
            .unwrap();
        session
            .wait_for(what, |session| {
                let window = about_window(session).filter(|window| {
                    let larger = window.width > before.width && window.height > before.height;
                    let first = window.width == before.width && window.height == before.height;
                    if grown { larger } else { first }
                });
                Ok(window.map(|_| ()))
            })
            .unwrap();
    };
    resized(
        &mut session,
        "Ubuntu Sans 22",
        "the About window to grow",
        true,
    );
    resized(
        &mut session,
        "Ubuntu Sans 11",
        "the About window to shrink",
        false,
    );
    // Escape closes the window.
    session.press_key(KEY_ESC).unwrap();
    wait_about_closed(&mut session);
    // The close button lights up under the pointer and goes dark again when
    // the pointer moves on into the window. A press shows only while the
    // pointer stays over the button, and its release there closes the
    // window. A pixel of the disc of the button, 8 px left of its middle and
    // off its cross, takes the foreground at 10% over the strip, 15% under
    // the pointer and 30% while pressed. Captures leave the pointer out.
    let window = open_about(&mut session, &item);
    let button = StripView::close_button(1.0, window.width as u32);
    let x = window.x + button.x + button.width as i32 / 2;
    let y = window.y + button.y + button.height as i32 / 2;
    let buttons = theme.strip.buttons;
    let disc = |session: &mut Session, fill: Rgba, what: &str| {
        let bottom = theme.strip.background;
        let a = u32::from(fill.a);
        let mix = |top: u8, under: u8| {
            ((u32::from(top) * a + u32::from(under) * (255 - a) + 127) / 255) as u8
        };
        let wanted = [
            mix(fill.r, bottom.r),
            mix(fill.g, bottom.g),
            mix(fill.b, bottom.b),
        ];
        session
            .wait_for(what, |session| {
                let pixel = rgb(session.frame()?.pixel((x - 8) as u32, y as u32));
                let near = pixel.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 2);
                Ok(near.then_some(()))
            })
            .unwrap();
    };
    let inside = (f64::from(x - 100), f64::from(y + 100));
    let on = (f64::from(x), f64::from(y));
    session.move_pointer(inside.0, inside.1).unwrap();
    disc(&mut session, buttons.rest, "the close button at rest");
    session.move_pointer(on.0, on.1).unwrap();
    disc(
        &mut session,
        buttons.hover,
        "the close button under the pointer",
    );
    session.move_pointer(inside.0, inside.1).unwrap();
    disc(&mut session, buttons.rest, "the close button at rest again");
    session.move_pointer(on.0, on.1).unwrap();
    session.hold_button(BTN_LEFT).unwrap();
    disc(&mut session, buttons.active, "the close button pressed");
    session.move_pointer(inside.0, inside.1).unwrap();
    disc(&mut session, buttons.rest, "the press off the close button");
    session.move_pointer(on.0, on.1).unwrap();
    disc(
        &mut session,
        buttons.active,
        "the press back on the close button",
    );
    session.release_button(BTN_LEFT).unwrap();
    wait_about_closed(&mut session);
    // A close request from GNOME Shell closes it.
    open_about(&mut session, &item);
    let closed: bool = session
        .eval(&format!(
            "const w = global.get_window_actors().map(a => a.meta_window)
                .find(w => w.get_title() === '{ABOUT_TITLE}');
            w.delete(global.get_current_time()); true"
        ))
        .unwrap();
    assert!(closed);
    wait_about_closed(&mut session);
    // rappel still runs, and the band still shows and hides.
    assert!(!band.rappel.has_exited());
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    band.wait_shown(&mut session);
}

// Exercises copying from the About window on GNOME Shell.
// Simulates the pointer over the commit and a click on it, which copies
// the commit to the clipboard of the session and shows a toast at the
// bottom of the window until 5 s are over.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn copies_the_commit_from_the_about_window() {
    logs();
    let mut session = session(1);
    let watcher = session.start_watcher().unwrap();
    let mut band = Band::start(&mut session);
    let item = registered(&mut session, &watcher);
    let window = open_about(&mut session, &item);
    let logged = logged_about(&session);
    let commit = logged
        .split('"')
        .find_map(|line| line.strip_prefix("commit "))
        .unwrap()
        .to_owned();
    // Find the lines of About by their text, which stands out from the
    // background: the version, the commit, the build time, its date and
    // the copyright line. Each band of rows keeps the right end of its text.
    // The search stays off the rounded corners, where the desktop shows.
    let theme = theme();
    let background = theme.palette.background;
    let body = [background.r, background.g, background.b];
    let frame = session.frame().unwrap();
    let inked = |x: i32, y: i32| {
        let pixel = rgb(frame.pixel(x as u32, y as u32));
        pixel.iter().zip(body).any(|(a, b)| a.abs_diff(b) > 64)
    };
    let mut lines: Vec<(i32, i32, i32)> = Vec::new();
    for y in window.y + 37..window.y + window.height - 1 {
        let end = (window.x + 15..window.x + window.width - 15)
            .rev()
            .find(|&x| inked(x, y));
        match (end, lines.last_mut()) {
            (Some(x), Some((_, bottom, right))) if *bottom == y - 1 => {
                *bottom = y;
                *right = (*right).max(x);
            }
            (Some(x), _) => lines.push((y, y, x)),
            (None, _) => {}
        }
    }
    assert_eq!(lines.len(), 5, "{lines:?}");
    // Under the pointer the commit fills with the foreground at 7% over
    // the background, which reaches past the end of its text.
    let (top, bottom, right) = lines[1];
    let on = (f64::from(right - 2), f64::from((top + bottom) / 2));
    session.move_pointer(on.0, on.1).unwrap();
    let hover = theme.about.hover;
    let mix = |top: u8, under: u8| {
        let a = u32::from(hover.a);
        ((u32::from(top) * a + u32::from(under) * (255 - a) + 127) / 255) as u8
    };
    let fill = [
        mix(hover.r, background.r),
        mix(hover.g, background.g),
        mix(hover.b, background.b),
    ];
    session
        .wait_for("the fill of the commit", |session| {
            let pixel = rgb(session.frame()?.pixel((right + 3) as u32, on.1 as u32));
            let near = pixel.iter().zip(fill).all(|(a, b)| a.abs_diff(b) <= 1);
            Ok(near.then_some(()))
        })
        .unwrap();
    // A click on the commit copies it, without its label, and shows the
    // toast of libadwaita's color in the bottom middle of the window.
    session.click(on.0, on.1).unwrap();
    session
        .wait_for("the commit in the clipboard", |session| {
            assert!(!band.rappel.has_exited(), "rappel exited");
            let copied = session.clipboard().is_ok_and(|text| text == commit);
            Ok(copied.then_some(()))
        })
        .unwrap();
    let toast = (
        (window.x + window.width / 2) as u32,
        (window.y + window.height - 24 - 4) as u32,
    );
    session
        .wait_for("the toast", |session| {
            let pixel = rgb(session.frame()?.pixel(toast.0, toast.1));
            Ok((pixel == [0x50, 0x50, 0x53]).then_some(()))
        })
        .unwrap();
    // The toast goes once its 5 s are over.
    session
        .wait_for("the toast to go", |session| {
            let pixel = rgb(session.frame()?.pixel(toast.0, toast.1));
            Ok((pixel != [0x50, 0x50, 0x53]).then_some(()))
        })
        .unwrap();
}
