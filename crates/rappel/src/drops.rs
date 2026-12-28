use rappel_linux::Dropped;

use crate::{claude, tab};

const PLAIN: &str = "%+,-./:=@_";

pub fn text(dropped: Dropped, hostname: &str) -> String {
    match dropped {
        Dropped::Text(text) => text,
        Dropped::Uris(uris) => uris
            .iter()
            .filter_map(|uri| word(uri, hostname))
            .map(|word| word + " ")
            .collect(),
    }
}

fn word(uri: &str, hostname: &str) -> Option<String> {
    let file = rappel_vt::file_uri(uri.as_bytes());
    let path = file.filter(|(host, _)| tab::is_local(host, hostname));
    let text = match &path {
        Some((_, path)) => path.to_str(),
        None => Some(uri),
    };
    let Some(text) = text.filter(|text| !text.contains(char::is_control)) else {
        tracing::warn!(
            "the name of a dropped file holds a control character or is not UTF-8, so rappel leaves it out"
        );
        return None;
    };
    let plain = |character: char| character.is_ascii_alphanumeric() || PLAIN.contains(character);
    Some(match text.chars().all(plain) {
        true => text.to_owned(),
        false => claude::quoted(text),
    })
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn dropped(uris: &[&str]) -> String {
        let uris = uris.iter().map(|uri| uri.to_string()).collect();
        text(Dropped::Uris(uris), "box")
    }

    // Exercises the text that a drop of files pastes.
    // Simulates files with a plain name, with a space, with a quote and with
    // characters that a shell expands, files of this machine under each of
    // its names, one of another host, and a link.
    #[test]
    fn writes_the_files_as_words_of_the_shell() {
        // A plain path stays as it is, and a space ends each word.
        assert_eq!(dropped(&["file:///tmp/a.txt"]), "/tmp/a.txt ");
        assert_eq!(dropped(&["file:///a", "file:///b"]), "/a /b ");
        // Any other path is quoted.
        assert_eq!(dropped(&["file:///tmp/a%20b"]), "'/tmp/a b' ");
        assert_eq!(dropped(&["file:///it's"]), r"'/it'\''s' ");
        assert_eq!(dropped(&["file:///$(id)"]), "'/$(id)' ");
        assert_eq!(dropped(&["file:///%D7%90"]), "'/\u{5d0}' ");
        // This machine may be named.
        assert_eq!(dropped(&["file://localhost/a"]), "/a ");
        assert_eq!(dropped(&["file://box/a"]), "/a ");
        // A file of another host and a link stay URIs.
        assert_eq!(dropped(&["file://other/a"]), "file://other/a ");
        assert_eq!(dropped(&["https://x.org/?a&b"]), "'https://x.org/?a&b' ");
    }

    // Exercises the names that rappel does not paste.
    // Simulates files whose names hold a line break, an escape and a byte
    // that is not UTF-8, dropped with a file that has a plain name.
    #[test]
    fn leaves_out_names_that_cannot_be_typed() {
        for uri in ["file:///a%0Ab", "file:///a%1B%5B201~", "file:///a%FFb"] {
            assert_eq!(dropped(&[uri, "file:///c"]), "/c ", "{uri}");
            assert_eq!(dropped(&[uri]), "", "{uri}");
        }
    }

    // Exercises dropped text, which goes on as it is.
    // Simulates text of two lines that a shell would expand.
    #[test]
    fn keeps_dropped_text() {
        let lines = "echo $HOME\nls";
        assert_eq!(text(Dropped::Text(lines.to_owned()), "box"), lines);
    }

    // Exercises the quoting against a real shell.
    // Simulates names that a shell would split, expand or run.
    #[test]
    fn gives_the_shell_the_names_back() {
        let names = [
            "/a b", "/it's", "/$(id)", "/`id`", "/a;b", "/*", r"/a\b", "/~",
        ];
        let uris: Vec<_> = names.iter().map(|name| format!("file://{name}")).collect();
        let words = dropped(&uris.iter().map(String::as_str).collect::<Vec<_>>());
        // The shell prints each word that it reads on a line of its own.
        let script = format!("printf '%s\\n' {words}");
        let output = Command::new("sh").args(["-c", &script]).output().unwrap();
        let read = String::from_utf8(output.stdout).unwrap();
        assert_eq!(read.lines().collect::<Vec<_>>(), names);
    }
}
