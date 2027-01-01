use std::{env, path::Path};

use rustix::system::uname;

const OWN_NAME: &str = "rappel";
const LOCAL: &str = "localhost";
const GENERIC: &str = "user";
const HOST: &str = "<host>";
const USER: &str = "<user>";

pub struct Private {
    names: Vec<(String, &'static str)>,
}

impl Private {
    pub fn from_env(public: &[&str]) -> Private {
        let var = |name| env::var(name).unwrap_or_default();
        Private::new(
            &var("HOME"),
            &[&var("USER"), &var("LOGNAME")],
            &uname().nodename().to_string_lossy(),
            public,
        )
    }

    fn new(home: &str, users: &[&str], host: &str, public: &[&str]) -> Private {
        let home = home.trim_end_matches('/');
        let short = host.split('.').next().unwrap_or_default();
        let last = Path::new(home)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let mut names = Vec::new();
        let mut add = |name: &str, with| {
            let known = names.iter().any(|(known, _)| known == name);
            let public = [OWN_NAME, LOCAL, GENERIC].contains(&name) || public.contains(&name);
            if !(name.is_empty() || public || known) {
                names.push((name.to_owned(), with));
            }
        };
        add(home, "~");
        add(host, HOST);
        add(short, HOST);
        for user in users {
            add(user, USER);
        }
        add(last, USER);
        Private { names }
    }

    pub fn hide(&self, text: &str) -> String {
        self.names
            .iter()
            .fold(printable(text), |text, (name, with)| {
                replace(&text, name, with)
            })
    }
}

pub fn printable(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for c in text.chars() {
        match c.is_control() && c != '\n' && c != '\t' {
            true => plain.extend(c.escape_default()),
            false => plain.push(c),
        }
    }
    plain
}

fn replace(text: &str, name: &str, with: &str) -> String {
    let in_word = |c: char| c.is_alphanumeric() || c == '_' || with == HOST && c == '-';
    let mut hidden = String::with_capacity(text.len());
    let mut from = 0;
    for (at, _) in text.match_indices(name) {
        let end = at + name.len();
        let before = text[..at].chars().next_back().is_some_and(in_word);
        let after = text[end..].chars().next().is_some_and(in_word);
        if !(before || after) {
            hidden.push_str(&text[from..at]);
            hidden.push_str(with);
            from = end;
        }
    }
    hidden.push_str(&text[from..]);
    hidden
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises what rappel report hides in the texts that it collects.
    // Simulates the log and the processes of a user whose name is in the
    // home, in the name of the computer and inside other words.
    #[test]
    fn hides_the_home_the_user_and_the_computer() {
        let private = Private::new("/home/ann", &["ann", "ann"], "ann-laptop.example.org", &[]);
        // The home becomes a tilde, with and without a path in it, but the
        // home of another user stays.
        let hidden = private.hide("/home/ann/.config and HOME=/home/ann, not /home/anna");
        assert_eq!(hidden, "~/.config and HOME=~, not /home/anna");
        // The computer goes by its full and by its short name.
        let hidden = private.hide("ann-laptop.example.org ann-laptop: up");
        assert_eq!(hidden, "<host> <host>: up");
        // A longer name that begins with the one of the computer stays.
        let budgie = Private::new("", &[], "budgie", &[]);
        let hidden = budgie.hide("budgie: budgie-desktop 10.10.2");
        assert_eq!(hidden, "<host>: budgie-desktop 10.10.2");
        // The user goes as a word alone, so that other words stay whole.
        let hidden = private.hide("user=ann can use the channel of ann");
        assert_eq!(hidden, "user=<user> can use the channel of <user>");
    }

    // Exercises names that say nothing about the user or would garble the
    // report.
    // Simulates a user named as the program on a computer without a name, a
    // user named user, as in a virtual machine, a computer with the default
    // name of Fedora, and a home that is not set.
    #[test]
    fn leaves_names_that_tell_nothing() {
        // The home goes, and the name stays, which every line holds.
        let private = Private::new("/home/rappel", &["rappel", ""], "localhost", &[]);
        let hidden = private.hide("rappel.service on localhost reads /home/rappel/x");
        assert_eq!(hidden, "rappel.service on localhost reads ~/x");
        // The commands that the report shows stay as they are.
        let private = Private::new("/home/user", &["user"], "box", &[]);
        assert_eq!(private.hide("$ journalctl --user"), "$ journalctl --user");
        // The names of the distribution stay, and the user goes.
        let private = Private::new("/home/ann", &["ann"], "fedora", &["fedora"]);
        assert_eq!(private.hide("ID=fedora of ann"), "ID=fedora of <user>");
        // Empty names hide nothing.
        let private = Private::new("", &[], "", &[]);
        assert_eq!(private.hide("as it was"), "as it was");
    }

    // Exercises the control characters in a collected text.
    // Simulates a log line that would clear the screen of its reader.
    #[test]
    fn escapes_control_characters() {
        // Line breaks and tabs stay, and the rest becomes text.
        assert_eq!(
            printable("one\n\ttwo \x1b[2J\r"),
            "one\n\ttwo \\u{1b}[2J\\r"
        );
    }
}
