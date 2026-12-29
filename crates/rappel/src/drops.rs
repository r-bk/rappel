use rappel_linux::Dropped;

use crate::tab;

const PLAIN: &str = "%+,-./:=@_";
const NUSHELL_HISTORY: &str = " !";
const BREAK_SINGLE: [char; 2] = ['\'', '\\'];
const EXPAND_IN_DOUBLE: [char; 3] = ['$', '`', '!'];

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
    let bare = text.chars().all(plain) && !text.split('/').any(is_parents);
    Some(match bare {
        true => text.to_owned(),
        false => quoted(text),
    })
}

fn quoted(text: &str) -> String {
    let expands = text.contains(EXPAND_IN_DOUBLE) || text.split('/').any(is_parents);
    if text.contains(BREAK_SINGLE) && !expands {
        return in_double_quotes(text);
    }
    let mut quoted = String::new();
    let mut open = None;
    for (at, character) in text.char_indices() {
        let quote = quote(text, at, character);
        if open != Some(quote) {
            quoted.extend(open);
            quoted.push(quote);
            open = Some(quote);
        }
        if character == '\\' {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    quoted.extend(open);
    if open == Some('"') {
        quoted += "''";
    }
    quoted
}

fn quote(text: &str, at: usize, character: char) -> char {
    let double = BREAK_SINGLE.contains(&character)
        || text[at..].starts_with(NUSHELL_HISTORY)
        || is_third_dot(text, at);
    if double { '"' } else { '\'' }
}

fn is_third_dot(text: &str, at: usize) -> bool {
    let start = text[..at].rfind('/').map_or(0, |slash| slash + 1);
    let name = text[start..].split('/').next();
    at - start == 2 && name.is_some_and(is_parents)
}

fn is_parents(name: &str) -> bool {
    name.len() > 2 && name.bytes().all(|byte| byte == b'.')
}

fn in_double_quotes(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', r"\\").replace('"', r#"\""#))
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
    // Simulates files with a plain name, with a space and with characters
    // that a shell expands, files of this machine under each of its names,
    // one of another host, and a link.
    #[test]
    fn writes_the_files_as_words_of_the_shell() {
        // A plain path stays as it is, and a space ends each word.
        assert_eq!(dropped(&["file:///tmp/a.txt"]), "/tmp/a.txt ");
        assert_eq!(dropped(&["file:///a", "file:///b"]), "/a /b ");
        // Any other path is quoted.
        assert_eq!(dropped(&["file:///tmp/a%20b"]), "'/tmp/a b' ");
        assert_eq!(dropped(&["file:///$(id)"]), "'/$(id)' ");
        assert_eq!(dropped(&["file:///%D7%90"]), "'/\u{5d0}' ");
        // This machine may be named.
        assert_eq!(dropped(&["file://localhost/a"]), "/a ");
        assert_eq!(dropped(&["file://box/a"]), "/a ");
        // A file of another host and a link stay URIs.
        assert_eq!(dropped(&["file://other/a"]), "file://other/a ");
        assert_eq!(dropped(&["https://x.org/?a&b"]), "'https://x.org/?a&b' ");
    }

    // Exercises the quoting that sh and Nushell read alike. Nushell has no
    // escape between single quotes, as in '\'', and would run what follows.
    // Simulates files with a quote or a backslash, alone and next to what a
    // shell expands between double quotes.
    #[test]
    fn quotes_alike_for_sh_and_nushell() {
        // Between double quotes a backslash and a double quote are escaped.
        assert_eq!(dropped(&["file:///it's"]), "\"/it's\" ");
        assert_eq!(dropped(&["file:///a' (id) '"]), "\"/a' (id) '\" ");
        assert_eq!(dropped(&["file:///a\\b\""]), r#""/a\\b\"" "#);
        // What a shell expands there stays between single quotes, and only
        // the quotes and backslashes of the name go between double quotes.
        assert_eq!(dropped(&["file:///it's $(id)"]), r#"'/it'"'"'s $(id)' "#);
        assert_eq!(dropped(&["file:///it's!!"]), r#"'/it'"'"'s!!' "#);
        // Nushell expands dots and wildcards in a word that starts with one
        // kind of quote and ends with the other, so it ends with the first.
        assert_eq!(dropped(&["file:///`a`\\'"]), r#"'/`a`'"\\'"'' "#);
    }

    // Exercises the quoting of what Nushell expands between quotes too.
    // Simulates a directory named with three dots, which its own commands
    // read as two directories up, and a space with a `!` after it, which its
    // prompt replaces with an earlier command.
    #[test]
    fn splits_what_nushell_expands_between_quotes() {
        // The third dot has quotes of its own, next to a quote too.
        assert_eq!(dropped(&["file:///a/.../b"]), r#"'/a/..'"."'/b' "#);
        assert_eq!(dropped(&["file:///it's/..."]), r#"'/it'"'"'s/..'"."'' "#);
        assert_eq!(dropped(&["file:///..../b"]), r#"'/..'"."'./b' "#);
        // Dots that are only a part of a name, and two dots, are plain.
        assert_eq!(dropped(&["file:///a...b/.."]), "/a...b/.. ");
        assert_eq!(dropped(&["file:///...and.txt"]), "/...and.txt ");
        assert_eq!(dropped(&["file:///...it's"]), "\"/...it's\" ");
        // The space before a `!` has quotes of its own.
        assert_eq!(dropped(&["file:///a !$;b"]), r#"'/a'" "'!$;b' "#);
        assert_eq!(dropped(&["file:///a! b"]), "'/a! b' ");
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
            "/a b",
            "/it's",
            "/$(id)",
            "/`id`",
            "/a;b",
            "/*",
            r"/a\b",
            "/~",
            "/it's $(id)",
            r"/`id`\'",
            r#"/a'\"$HOME"#,
            "/.../a !$",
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
