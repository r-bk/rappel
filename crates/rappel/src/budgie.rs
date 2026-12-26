use std::process::{Command, Stdio};

const KEYS: &str = "org.buddiesofbudgie.settings-daemon.plugins.media-keys";
const CUSTOM: &str = "org.buddiesofbudgie.settings-daemon.plugins.media-keys.custom-keybinding";
const LIST: &str = "custom-keybindings";
const OWN: &str =
    "'/org/buddiesofbudgie/settings-daemon/plugins/media-keys/custom-keybindings/custom-rappel/'";
const FOLLOWED: [&str; 4] = [
    KEYS,
    "org.gnome.desktop.wm.keybindings",
    "org.gnome.mutter.keybindings",
    "com.solus-project.budgie-wm",
];
const F12: &str = "'F12'";
const TOGGLE: &str = "rappel toggle";

#[derive(Debug, PartialEq)]
pub enum Added {
    New,
    Kept,
    Taken,
}

#[derive(Debug, Default)]
pub struct Answer {
    text: String,
    warning: String,
}

pub fn gsettings(args: &[&str]) -> Result<Answer, String> {
    let output = Command::new("gsettings")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("cannot run gsettings: {error}"))?;
    let read = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
    let (text, warning) = (read(&output.stdout), read(&output.stderr));
    match output.status.success() {
        true => Ok(Answer { text, warning }),
        false => Err(format!("gsettings {} failed: {warning}", args.join(" "))),
    }
}

pub fn add_shortcut(
    gsettings: impl Fn(&[&str]) -> Result<Answer, String>,
    program: &str,
) -> Result<Added, String> {
    let list = gsettings(&["get", KEYS, LIST])?.text;
    let mut shortcuts = items(&list).ok_or_else(|| unreadable(&list))?;
    if shortcuts.contains(&OWN) {
        return Ok(Added::Kept);
    }
    let of = |shortcut: &str, key| {
        gsettings(&["get", &at(shortcut), key])
            .unwrap_or_default()
            .text
    };
    if shortcuts
        .iter()
        .any(|shortcut| of(shortcut, "command").contains(TOGGLE))
    {
        return Ok(Added::Kept);
    }
    let taken = shortcuts
        .iter()
        .any(|shortcut| of(shortcut, "binding") == F12)
        || FOLLOWED.iter().any(|schema| {
            gsettings(&["list-recursively", schema]).is_ok_and(|keys| keys.text.contains(F12))
        });
    if taken {
        return Ok(Added::Taken);
    }
    shortcuts.push(OWN);
    let own = at(OWN);
    let command = format!("'{program} toggle'");
    let set = [
        [&own, "name", "'rappel'"],
        [&own, "command", &command],
        [&own, "binding", F12],
        [KEYS, LIST, &format!("[{}]", shortcuts.join(", "))],
    ];
    let mut warning = String::new();
    for [schema, key, value] in set {
        warning = gsettings(&["set", schema, key, value])?.warning;
    }
    match has_shortcut(gsettings) {
        true => Ok(Added::New),
        false => Err(unchanged(warning)),
    }
}

pub fn has_shortcut(gsettings: impl Fn(&[&str]) -> Result<Answer, String>) -> bool {
    gsettings(&["get", KEYS, LIST])
        .is_ok_and(|list| items(&list.text).is_some_and(|shortcuts| shortcuts.contains(&OWN)))
}

pub fn remove_shortcut(
    gsettings: impl Fn(&[&str]) -> Result<Answer, String>,
) -> Result<(), String> {
    let list = gsettings(&["get", KEYS, LIST])?.text;
    let mut shortcuts = items(&list).ok_or_else(|| unreadable(&list))?;
    shortcuts.retain(|shortcut| *shortcut != OWN);
    let rest = format!("[{}]", shortcuts.join(", "));
    let warning = gsettings(&["set", KEYS, LIST, &rest])?.warning;
    gsettings(&["reset-recursively", &at(OWN)])?;
    match has_shortcut(gsettings) {
        true => Err(unchanged(warning)),
        false => Ok(()),
    }
}

fn unreadable(list: &str) -> String {
    format!("rappel cannot read the list of shortcuts {list}")
}

fn unchanged(warning: String) -> String {
    match warning.is_empty() {
        true => "gsettings changed nothing".to_owned(),
        false => warning,
    }
}

fn at(shortcut: &str) -> String {
    format!("{CUSTOM}:{}", shortcut.trim_matches(['\'', '"']))
}

fn items(list: &str) -> Option<Vec<&str>> {
    let list = list.strip_prefix("@as ").unwrap_or(list);
    let mut rest = list.strip_prefix('[')?.strip_suffix(']')?.trim();
    let mut items = Vec::new();
    while !rest.is_empty() {
        let quote = rest.chars().next().filter(|c| ['\'', '"'].contains(c))?;
        let mut escaped = false;
        let end = rest[1..].find(|c| {
            let ends = c == quote && !escaped;
            escaped = c == '\\' && !escaped;
            ends
        })? + 2;
        items.push(&rest[..end]);
        rest = rest[end..].trim_start();
        rest = match rest.strip_prefix(',') {
            Some(next) => Some(next.trim_start()).filter(|next| !next.is_empty())?,
            None if rest.is_empty() => rest,
            None => return None,
        };
    }
    Some(items)
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, collections::BTreeMap};

    use super::*;

    const PROGRAM: &str = "/home/u/.local/bin/rappel";
    const OTHER: &str =
        "'/org/buddiesofbudgie/settings-daemon/plugins/media-keys/custom-keybindings/custom0/'";

    // The settings of a user, which the gsettings command would read and
    // write, by schema and key.
    struct Store {
        keys: RefCell<BTreeMap<(String, String), String>>,
        read_only: bool,
        warning: &'static str,
    }

    impl Store {
        fn new(keys: &[(&str, &str, &str)]) -> Store {
            let list = [(KEYS, LIST, "@as []")];
            Store {
                keys: RefCell::new(
                    list.iter()
                        .chain(keys)
                        .map(|(schema, key, value)| {
                            ((schema.to_string(), key.to_string()), value.to_string())
                        })
                        .collect(),
                ),
                read_only: false,
                warning: "",
            }
        }

        fn get(&self, schema: &str, key: &str) -> Option<String> {
            let key = (schema.to_owned(), key.to_owned());
            self.keys.borrow().get(&key).cloned()
        }

        // What the gsettings command prints, or its error where it fails.
        fn run(&self, args: &[&str]) -> Result<Answer, String> {
            let text = match args {
                ["get", schema, key] => self.get(schema, key).ok_or("No such key")?,
                ["list-recursively", schema] => {
                    let keys = self.keys.borrow();
                    let of = keys.iter().filter(|((of, _), _)| of == schema);
                    of.map(|((of, key), value)| format!("{of} {key} {value}\n"))
                        .collect()
                }
                // dconf only warns when it cannot write.
                ["set" | "reset-recursively", ..] if self.read_only => {
                    return Ok(Answer {
                        warning: self.warning.to_owned(),
                        ..Answer::default()
                    });
                }
                ["set", schema, key, value] => {
                    let key = (schema.to_string(), key.to_string());
                    self.keys.borrow_mut().insert(key, value.to_string());
                    String::new()
                }
                ["reset-recursively", schema] => {
                    self.keys.borrow_mut().retain(|(of, _), _| of != schema);
                    String::new()
                }
                _ => panic!("{args:?}"),
            };
            Ok(Answer {
                text,
                ..Answer::default()
            })
        }

        fn add(&self) -> Result<Added, String> {
            add_shortcut(|args| self.run(args), PROGRAM)
        }

        fn remove(&self) -> Result<(), String> {
            remove_shortcut(|args| self.run(args))
        }
    }

    // Exercises the shortcut that an install adds to those of Budgie and
    // an uninstall removes.
    // Simulates a user without shortcuts, and one with a shortcut of their
    // own on another key.
    #[test]
    fn adds_f12_next_to_the_shortcuts_of_the_user() {
        let both = format!("[{OTHER}, {OWN}]");
        let alone = (format!("[{OWN}]"), "[]".to_owned());
        let next = (both, format!("[{OTHER}]"));
        for (list, (with, without)) in [("@as []", alone), (&format!("[{OTHER}]"), next)] {
            let store = Store::new(&[
                (KEYS, LIST, list),
                (&at(OTHER), "command", "'xterm'"),
                (&at(OTHER), "binding", "'<Super>F12'"),
            ]);
            // The install adds F12, which toggles rappel, and keeps the
            // other one.
            assert_eq!(store.add(), Ok(Added::New));
            assert_eq!(store.get(KEYS, LIST).unwrap(), with);
            let own = |key| store.get(&at(OWN), key).unwrap();
            assert_eq!(own("name"), "'rappel'");
            assert_eq!(own("command"), "'/home/u/.local/bin/rappel toggle'");
            assert_eq!(own("binding"), "'F12'");
            // The uninstall removes it alone, with its keys.
            assert!(has_shortcut(|args| store.run(args)));
            assert_eq!(store.remove(), Ok(()));
            assert_eq!(store.get(KEYS, LIST).unwrap(), without);
            assert_eq!(store.get(&at(OWN), "name"), None);
            assert_eq!(store.get(&at(OTHER), "command").unwrap(), "'xterm'");
            assert!(!has_shortcut(|args| store.run(args)));
        }
    }

    // Exercises an install where rappel has a shortcut already.
    // Simulates an upgrade after the user gave the shortcut another key,
    // and one where the user made a shortcut of their own for rappel.
    #[test]
    fn keeps_the_key_that_the_user_chose() {
        // The key of the shortcut that an install added stays.
        let store = Store::new(&[]);
        assert_eq!(store.add(), Ok(Added::New));
        store
            .run(&["set", &at(OWN), "binding", "'<Super>grave'"])
            .unwrap();
        assert_eq!(store.add(), Ok(Added::Kept));
        assert_eq!(store.get(&at(OWN), "binding").unwrap(), "'<Super>grave'");
        // Next to a shortcut of the user for rappel, none is added.
        let store = Store::new(&[
            (KEYS, LIST, &format!("[{OTHER}]")),
            (&at(OTHER), "command", "'rappel toggle'"),
        ]);
        assert_eq!(store.add(), Ok(Added::Kept));
        assert!(!has_shortcut(|args| store.run(args)));
    }

    // Exercises an install where F12 is taken.
    // Simulates a custom shortcut of the user on F12, and F12 on a shortcut
    // that Budgie offers itself, for which its key is one of a list.
    #[test]
    fn leaves_f12_to_another_shortcut() {
        let list = format!("[{OTHER}]");
        let own = [(KEYS, LIST, &*list), (&at(OTHER), "binding", "'F12'")];
        let offered = [(FOLLOWED[1], "minimize", "['<Super>h', 'F12']")];
        for keys in [&own[..], &offered] {
            let store = Store::new(keys);
            let before = store.keys.borrow().clone();
            assert_eq!(store.add(), Ok(Added::Taken));
            // Nothing changed.
            assert_eq!(*store.keys.borrow(), before);
        }
    }

    // Exercises settings that cannot be read or written.
    // Simulates a system without gsettings, a list in a form that rappel
    // does not know, and settings that keep no change, with and without a
    // warning of dconf.
    #[test]
    fn says_when_it_cannot_change_the_shortcuts() {
        // Without gsettings the cause is that it cannot run.
        let none = |_: &[&str]| Err("cannot run gsettings".to_owned());
        let cause = || "cannot run gsettings".to_owned();
        assert_eq!(add_shortcut(none, PROGRAM), Err(cause()));
        assert!(!has_shortcut(none));
        assert_eq!(remove_shortcut(none), Err(cause()));
        // An unknown list stays as it is.
        let store = Store::new(&[(KEYS, LIST, "['/a/' '/b/']")]);
        let cause = "rappel cannot read the list of shortcuts ['/a/' '/b/']";
        assert_eq!(store.add(), Err(cause.to_owned()));
        assert_eq!(store.remove(), Err(cause.to_owned()));
        assert_eq!(store.get(KEYS, LIST).unwrap(), "['/a/' '/b/']");
        // A change that does not last is a failure, though the command
        // that made it succeeds. Its warning is the cause.
        let denied = "failed to commit changes to dconf: Permission denied";
        for (warning, cause) in [(denied, denied), ("", "gsettings changed nothing")] {
            let read_only = |list: &str| Store {
                read_only: true,
                warning,
                ..Store::new(&[(KEYS, LIST, list)])
            };
            assert_eq!(read_only("@as []").add(), Err(cause.to_owned()));
            let own = format!("[{OWN}]");
            assert_eq!(read_only(&own).remove(), Err(cause.to_owned()));
        }
    }

    // Exercises reading a list of strings as gsettings prints it.
    // Simulates an empty list, lists of one and two paths, a text with an
    // apostrophe, which GLib prints in double quotes, one with both
    // quotes, and broken lists.
    #[test]
    fn reads_the_list_that_gsettings_prints() {
        assert_eq!(items("@as []").unwrap(), [""; 0]);
        assert_eq!(items("[]").unwrap(), [""; 0]);
        assert_eq!(items("['/a/']").unwrap(), ["'/a/'"]);
        assert_eq!(items("['/a/', '/b/']").unwrap(), ["'/a/'", "'/b/'"]);
        assert_eq!(
            items(r#"["/a's/", '/b/']"#).unwrap(),
            [r#""/a's/""#, "'/b/'"]
        );
        assert_eq!(items(r#"['/a\'"/']"#).unwrap(), [r#"'/a\'"/'"#]);
        for broken in ["", "'/a/'", "['/a/'", "['/a/]", "['/a/',]", "[/a/]"] {
            assert_eq!(items(broken), None, "{broken}");
        }
    }
}
