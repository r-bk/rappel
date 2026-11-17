mod common;

use common::{APP_ID, Band, logged, logs, run, session};
use rappel_harness::{Session, StatusItem, Watcher};

const SHOW_HIDE: i32 = 1;
const QUIT: i32 = 2;
const ABOUT: i32 = 3;

fn registered(session: &mut Session, watcher: &Watcher) -> StatusItem {
    session
        .wait_for("the icon to register", |_| Ok(watcher.items().pop()))
        .unwrap()
}

fn menu(label: &str) -> Vec<(i32, String)> {
    vec![
        (SHOW_HIDE, label.to_owned()),
        (ABOUT, "About".to_owned()),
        (QUIT, "Quit".to_owned()),
    ]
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
// before rappel starts, reads the item and its menu, provides an
// activation token before a double click, and sends a click on each item
// of the menu.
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
    // The band shows, so the menu offers Hide, and About and Quit.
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
