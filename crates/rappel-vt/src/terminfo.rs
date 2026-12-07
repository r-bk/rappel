use std::{borrow::Cow, fmt::Write};

const NAME: &str = "xterm-rappel";
const DESCRIPTION: &str = "rappel drop-down terminal";

pub(crate) const MAX_QUERY: usize = 4 << 10;

const MAX_REPLIES: usize = 32 << 10;

const DIGITS: &[u8; 16] = b"0123456789ABCDEF";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Value {
    Flag,
    Number(u32),
    Text(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Capability {
    name: &'static str,
    value: Value,
}

const fn flag(name: &'static str) -> Capability {
    Capability {
        name,
        value: Value::Flag,
    }
}

const fn number(name: &'static str, value: u32) -> Capability {
    Capability {
        name,
        value: Value::Number(value),
    }
}

const fn text(name: &'static str, value: &'static str) -> Capability {
    Capability {
        name,
        value: Value::Text(value),
    }
}

const CAPABILITIES: &[Capability] = &[
    flag("OTbs"),
    flag("am"),
    flag("bce"),
    flag("hs"),
    flag("mir"),
    flag("msgr"),
    flag("npc"),
    flag("xenl"),
    flag("AX"),
    flag("Tc"),
    flag("XF"),
    flag("XT"),
    number("colors", 256),
    number("cols", 80),
    number("it", 8),
    number("lines", 24),
    number("pairs", 65536),
    text(
        "acsc",
        r"``aaffggiijjkkllmmnnooppqqrrssttuuvvwwxxyyzz{{||}}~~",
    ),
    text("bel", r"^G"),
    text("blink", r"\E[5m"),
    text("bold", r"\E[1m"),
    text("cbt", r"\E[Z"),
    text("civis", r"\E[?25l"),
    text("clear", r"\E[H\E[2J"),
    text("cnorm", r"\E[?12l\E[?25h"),
    text("cr", r"\r"),
    text("csr", r"\E[%i%p1%d;%p2%dr"),
    text("cub", r"\E[%p1%dD"),
    text("cub1", r"^H"),
    text("cud", r"\E[%p1%dB"),
    text("cud1", r"\n"),
    text("cuf", r"\E[%p1%dC"),
    text("cuf1", r"\E[C"),
    text("cup", r"\E[%i%p1%d;%p2%dH"),
    text("cuu", r"\E[%p1%dA"),
    text("cuu1", r"\E[A"),
    text("cvvis", r"\E[?12;25h"),
    text("dch", r"\E[%p1%dP"),
    text("dch1", r"\E[P"),
    text("dim", r"\E[2m"),
    text("dl", r"\E[%p1%dM"),
    text("dl1", r"\E[M"),
    text("dsl", r"\E]2;\007"),
    text("ech", r"\E[%p1%dX"),
    text("ed", r"\E[J"),
    text("el", r"\E[K"),
    text("el1", r"\E[1K"),
    text("flash", r"\E[?5h$<100/>\E[?5l"),
    text("fsl", r"^G"),
    text("home", r"\E[H"),
    text("hpa", r"\E[%i%p1%dG"),
    text("ht", r"^I"),
    text("hts", r"\EH"),
    text("ich", r"\E[%p1%d@"),
    text("il", r"\E[%p1%dL"),
    text("il1", r"\E[L"),
    text("ind", r"\n"),
    text("indn", r"\E[%p1%dS"),
    text("invis", r"\E[8m"),
    text("is2", r"\E[!p\E[?3;4l\E[4l\E>"),
    text("kDC", r"\E[3;2~"),
    text("kEND", r"\E[1;2F"),
    text("kHOM", r"\E[1;2H"),
    text("kIC", r"\E[2;2~"),
    text("kLFT", r"\E[1;2D"),
    text("kNXT", r"\E[6;2~"),
    text("kPRV", r"\E[5;2~"),
    text("kRIT", r"\E[1;2C"),
    text("ka1", r"\EOw"),
    text("ka3", r"\EOy"),
    text("kb2", r"\EOu"),
    text("kbeg", r"\EOE"),
    text("kbs", r"^?"),
    text("kc1", r"\EOq"),
    text("kc3", r"\EOs"),
    text("kcbt", r"\E[Z"),
    text("kcub1", r"\EOD"),
    text("kcud1", r"\EOB"),
    text("kcuf1", r"\EOC"),
    text("kcuu1", r"\EOA"),
    text("kdch1", r"\E[3~"),
    text("kend", r"\EOF"),
    text("kent", r"\EOM"),
    text("kf1", r"\EOP"),
    text("kf10", r"\E[21~"),
    text("kf11", r"\E[23~"),
    text("kf12", r"\E[24~"),
    text("kf13", r"\E[1;2P"),
    text("kf14", r"\E[1;2Q"),
    text("kf15", r"\E[13;2~"),
    text("kf16", r"\E[1;2S"),
    text("kf17", r"\E[15;2~"),
    text("kf18", r"\E[17;2~"),
    text("kf19", r"\E[18;2~"),
    text("kf2", r"\EOQ"),
    text("kf20", r"\E[19;2~"),
    text("kf21", r"\E[20;2~"),
    text("kf22", r"\E[21;2~"),
    text("kf23", r"\E[23;2~"),
    text("kf24", r"\E[24;2~"),
    text("kf25", r"\E[1;5P"),
    text("kf26", r"\E[1;5Q"),
    text("kf27", r"\E[13;5~"),
    text("kf28", r"\E[1;5S"),
    text("kf29", r"\E[15;5~"),
    text("kf3", r"\EOR"),
    text("kf30", r"\E[17;5~"),
    text("kf31", r"\E[18;5~"),
    text("kf32", r"\E[19;5~"),
    text("kf33", r"\E[20;5~"),
    text("kf34", r"\E[21;5~"),
    text("kf35", r"\E[23;5~"),
    text("kf36", r"\E[24;5~"),
    text("kf37", r"\E[1;6P"),
    text("kf38", r"\E[1;6Q"),
    text("kf39", r"\E[13;6~"),
    text("kf4", r"\EOS"),
    text("kf40", r"\E[1;6S"),
    text("kf41", r"\E[15;6~"),
    text("kf42", r"\E[17;6~"),
    text("kf43", r"\E[18;6~"),
    text("kf44", r"\E[19;6~"),
    text("kf45", r"\E[20;6~"),
    text("kf46", r"\E[21;6~"),
    text("kf47", r"\E[23;6~"),
    text("kf48", r"\E[24;6~"),
    text("kf49", r"\E[1;3P"),
    text("kf5", r"\E[15~"),
    text("kf50", r"\E[1;3Q"),
    text("kf51", r"\E[13;3~"),
    text("kf52", r"\E[1;3S"),
    text("kf53", r"\E[15;3~"),
    text("kf54", r"\E[17;3~"),
    text("kf55", r"\E[18;3~"),
    text("kf56", r"\E[19;3~"),
    text("kf57", r"\E[20;3~"),
    text("kf58", r"\E[21;3~"),
    text("kf59", r"\E[23;3~"),
    text("kf6", r"\E[17~"),
    text("kf60", r"\E[24;3~"),
    text("kf61", r"\E[1;4P"),
    text("kf62", r"\E[1;4Q"),
    text("kf63", r"\E[13;4~"),
    text("kf7", r"\E[18~"),
    text("kf8", r"\E[19~"),
    text("kf9", r"\E[20~"),
    text("khome", r"\EOH"),
    text("kich1", r"\E[2~"),
    text("kind", r"\E[1;2B"),
    text("kmous", r"\E[<"),
    text("knp", r"\E[6~"),
    text("kpp", r"\E[5~"),
    text("kri", r"\E[1;2A"),
    text("nel", r"\EE"),
    text("op", r"\E[39;49m"),
    text("rc", r"\E8"),
    text("rep", r"%p1%c\E[%p2%{1}%-%db"),
    text("rev", r"\E[7m"),
    text("ri", r"\EM"),
    text("rin", r"\E[%p1%dT"),
    text("ritm", r"\E[23m"),
    text("rmacs", r"\E(B"),
    text("rmam", r"\E[?7l"),
    text("rmcup", r"\E[?1049l\E[23;0;0t"),
    text("rmir", r"\E[4l"),
    text("rmkx", r"\E[?1l\E>"),
    text("rmso", r"\E[27m"),
    text("rmul", r"\E[24m"),
    text("rs1", r"\Ec\E]104\007"),
    text("rs2", r"\E[!p\E[?3;4l\E[4l\E>"),
    text("sc", r"\E7"),
    text(
        "setab",
        r"\E[%?%p1%'\010'%<%t4%p1%d%e%p1%'\020'%<%t10%p1%'\010'%-%d%e48;5;%p1%d%;m",
    ),
    text(
        "setaf",
        r"\E[%?%p1%'\010'%<%t3%p1%d%e%p1%'\020'%<%t9%p1%'\010'%-%d%e38;5;%p1%d%;m",
    ),
    text(
        "sgr",
        r"%?%p9%t\E(0%e\E(B%;\E[0%?%p6%t;1%;%?%p5%t;2%;%?%p2%t;4%;%?%p1%p3%|%t;7%;%?%p4%t;5%;%?%p7%t;8%;m",
    ),
    text("sgr0", r"\E(B\E[m"),
    text("sitm", r"\E[3m"),
    text("smacs", r"\E(0"),
    text("smam", r"\E[?7h"),
    text("smcup", r"\E[?1049h\E[22;0;0t"),
    text("smir", r"\E[4h"),
    text("smkx", r"\E[?1h\E="),
    text("smso", r"\E[7m"),
    text("smul", r"\E[4m"),
    text("tbc", r"\E[3g"),
    text("tsl", r"\E]2;"),
    text("u6", r"\E[%i%d;%dR"),
    text("u7", r"\E[6n"),
    text("u8", r"\E[?%[;0123456789]c"),
    text("u9", r"\E[c"),
    text("vpa", r"\E[%i%p1%dd"),
    text("BD", r"\E[?2004l"),
    text("BE", r"\E[?2004h"),
    text("E3", r"\E[3J"),
    text("Ms", r"\E]52;%p1%s;%p2%s\007"),
    text("PE", r"\E[201~"),
    text("PS", r"\E[200~"),
    text("RV", r"\E[>c"),
    text("Rmol", r"\E[55m"),
    text("Se", r"\E[2 q"),
    text(
        "Setulc",
        r"\E[58:2::%p1%{65536}%/%d:%p1%{256}%/%{255}%&%d:%p1%{255}%&%dm",
    ),
    text("Smol", r"\E[53m"),
    text("Smulx", r"\E[4:%p1%dm"),
    text("Ss", r"\E[%p1%d q"),
    text("Sync", r"\E[?2026%?%p1%{1}%-%tl%eh%;"),
    text("TS", r"\E]2;"),
    text("XM", r"\E[?1006;1000%?%p1%{1}%=%th%el%;"),
    text("XR", r"\E[>0q"),
    text("fd", r"\E[?1004l"),
    text("fe", r"\E[?1004h"),
    text("kDC3", r"\E[3;3~"),
    text("kDC4", r"\E[3;4~"),
    text("kDC5", r"\E[3;5~"),
    text("kDC6", r"\E[3;6~"),
    text("kDC7", r"\E[3;7~"),
    text("kDN", r"\E[1;2B"),
    text("kDN3", r"\E[1;3B"),
    text("kDN4", r"\E[1;4B"),
    text("kDN5", r"\E[1;5B"),
    text("kDN6", r"\E[1;6B"),
    text("kDN7", r"\E[1;7B"),
    text("kEND3", r"\E[1;3F"),
    text("kEND4", r"\E[1;4F"),
    text("kEND5", r"\E[1;5F"),
    text("kEND6", r"\E[1;6F"),
    text("kEND7", r"\E[1;7F"),
    text("kHOM3", r"\E[1;3H"),
    text("kHOM4", r"\E[1;4H"),
    text("kHOM5", r"\E[1;5H"),
    text("kHOM6", r"\E[1;6H"),
    text("kHOM7", r"\E[1;7H"),
    text("kIC3", r"\E[2;3~"),
    text("kIC4", r"\E[2;4~"),
    text("kIC5", r"\E[2;5~"),
    text("kIC6", r"\E[2;6~"),
    text("kIC7", r"\E[2;7~"),
    text("kLFT3", r"\E[1;3D"),
    text("kLFT4", r"\E[1;4D"),
    text("kLFT5", r"\E[1;5D"),
    text("kLFT6", r"\E[1;6D"),
    text("kLFT7", r"\E[1;7D"),
    text("kNXT3", r"\E[6;3~"),
    text("kNXT4", r"\E[6;4~"),
    text("kNXT5", r"\E[6;5~"),
    text("kNXT6", r"\E[6;6~"),
    text("kNXT7", r"\E[6;7~"),
    text("kPRV3", r"\E[5;3~"),
    text("kPRV4", r"\E[5;4~"),
    text("kPRV5", r"\E[5;5~"),
    text("kPRV6", r"\E[5;6~"),
    text("kPRV7", r"\E[5;7~"),
    text("kPause", r"\E[26;2~"),
    text("kPrint", r"\E[25~"),
    text("kPrint2", r"\E[25;2~"),
    text("kPrint3", r"\E[25;3~"),
    text("kPrint4", r"\E[25;4~"),
    text("kPrint5", r"\E[25;5~"),
    text("kPrint6", r"\E[25;6~"),
    text("kPrint7", r"\E[25;7~"),
    text("kRIT3", r"\E[1;3C"),
    text("kRIT4", r"\E[1;4C"),
    text("kRIT5", r"\E[1;5C"),
    text("kRIT6", r"\E[1;6C"),
    text("kRIT7", r"\E[1;7C"),
    text("kScroll", r"\E[28;2~"),
    text("kUP", r"\E[1;2A"),
    text("kUP3", r"\E[1;3A"),
    text("kUP4", r"\E[1;4A"),
    text("kUP5", r"\E[1;5A"),
    text("kUP6", r"\E[1;6A"),
    text("kUP7", r"\E[1;7A"),
    text("ka2", r"\EOx"),
    text("kb1", r"\EOt"),
    text("kb3", r"\EOv"),
    text("kc2", r"\EOr"),
    text("kp5", r"\EOE"),
    text("kpADD", r"\EOk"),
    text("kpCMA", r"\EOl"),
    text("kpDIV", r"\EOo"),
    text("kpDOT", r"\EOn"),
    text("kpMUL", r"\EOj"),
    text("kpSUB", r"\EOm"),
    text("kpZRO", r"\EOp"),
    text("kxIN", r"\E[I"),
    text("kxOUT", r"\E[O"),
    text("rmxx", r"\E[29m"),
    text("rv", r"\E\\[>1;0;0c"),
    text("smxx", r"\E[9m"),
    text("xm", r"\E[<%i%p3%d;%p1%d;%p2%d;%?%p4%tM%em%;"),
    text("xr", r"\EP>\\|rappel ([0-9]+\\.[0-9]+\\.[0-9]+)\E\\\\"),
];

pub fn terminfo() -> String {
    let mut source = format!("{NAME}|{DESCRIPTION},\n");
    for Capability { name, value } in CAPABILITIES {
        let _ = match value {
            Value::Flag => writeln!(source, "\t{name},"),
            Value::Number(number) => writeln!(source, "\t{name}#{number},"),
            Value::Text(text) => writeln!(source, "\t{name}={text},"),
        };
    }
    source
}

pub(crate) fn answer(query: &[u8], out: &mut String) {
    for hex in query.split(|&byte| byte == b';') {
        if out.len() >= MAX_REPLIES {
            return;
        }
        let Some(name) = unhex(hex) else {
            continue;
        };
        let hex = str::from_utf8(hex).unwrap_or_default();
        let Some(value) = find(&name) else {
            let _ = write!(out, "\x1bP0+r{hex}\x1b\\");
            continue;
        };
        let _ = write!(out, "\x1bP1+r{hex}");
        match value {
            Value::Flag => {}
            Value::Number(number) => {
                out.push('=');
                push_hex(out, number.to_string().as_bytes());
            }
            Value::Text(text) => {
                out.push('=');
                push_hex(out, &bytes(text));
            }
        }
        out.push_str("\x1b\\");
    }
}

fn find(name: &[u8]) -> Option<Value> {
    match name {
        b"TN" | b"name" => Some(Value::Text(NAME)),
        b"Co" => find(b"colors"),
        _ => CAPABILITIES
            .iter()
            .find(|capability| capability.name.as_bytes() == name)
            .map(|capability| capability.value),
    }
}

fn bytes(text: &str) -> Cow<'_, [u8]> {
    if text.contains('%') || text.contains("$<") {
        return Cow::Borrowed(text.as_bytes());
    }
    decode(text).map_or(Cow::Borrowed(text.as_bytes()), Cow::Owned)
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        rest = after;
        let decoded = match byte {
            b'\\' => {
                let (&escape, after) = rest.split_first()?;
                rest = after;
                match escape {
                    b'E' | b'e' => 0x1b,
                    b'n' | b'l' => b'\n',
                    b'r' => b'\r',
                    b't' => b'\t',
                    b'b' => 0x08,
                    b'f' => 0x0c,
                    b's' => b' ',
                    b'^' | b'\\' | b',' | b':' => escape,
                    b'0'..=b'3' => {
                        let (digits, after) = rest.split_first_chunk::<2>()?;
                        rest = after;
                        let [high, low] = digits.map(|digit| digit.wrapping_sub(b'0'));
                        if high > 7 || low > 7 {
                            return None;
                        }
                        let value = ((escape - b'0') << 6) | (high << 3) | low;
                        if value == 0 {
                            return None;
                        }
                        value
                    }
                    _ => return None,
                }
            }
            b'^' => {
                let (&control, after) = rest.split_first()?;
                rest = after;
                match control {
                    b'?' => 0x7f,
                    0x21..=0x7e => control & 0x1f,
                    _ => return None,
                }
            }
            _ => byte,
        };
        bytes.push(decoded);
    }
    Some(bytes)
}

fn unhex(hex: &[u8]) -> Option<Vec<u8>> {
    let (pairs, []) = hex.as_chunks::<2>() else {
        return None;
    };
    pairs
        .iter()
        .map(|&[high, low]| Some((nibble(high)? << 4) | nibble(low)?))
        .collect()
}

fn nibble(digit: u8) -> Option<u8> {
    char::from(digit)
        .to_digit(16)
        .and_then(|value| u8::try_from(value).ok())
}

fn push_hex(out: &mut String, bytes: &[u8]) {
    for &byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    // Exercises the source text of rappel's terminfo entry.
    // Simulates tic reading it: the names come first, and every capability
    // follows on a line of its own, indented by a tab and ended by a comma,
    // in the form of its kind.
    #[test]
    fn renders_one_capability_per_line() {
        let source = terminfo();
        let lines: Vec<&str> = source.lines().collect();
        // The first line names the entry and describes it.
        assert_eq!(lines[0], "xterm-rappel|rappel drop-down terminal,");
        // Each capability takes one line, in the order of the table.
        assert_eq!(lines.len(), 1 + CAPABILITIES.len());
        assert!(source.ends_with(",\n"), "{source}");
        // A flag is its name, a number follows a hash, and a string
        // follows an equals sign, in source notation.
        assert!(lines.contains(&"\tam,"));
        assert!(lines.contains(&"\tcolors#256,"));
        assert!(lines.contains(&"\tcup=\\E[%i%p1%d;%p2%dH,"));
        // Backspace is DEL, as rappel sends it.
        assert!(lines.contains(&"\tkbs=^?,"));
    }

    // Exercises the decoding of terminfo source notation into the bytes
    // that a string stands for, as XTGETTCAP answers it.
    // Simulates the escapes of terminfo(5): \E, the letters, the escaped
    // punctuation, three octal digits and ^X, and escapes it does not
    // define, which leave the string in source form.
    #[test]
    fn decodes_source_notation() {
        // ESC, the letters and the escaped punctuation.
        assert_eq!(decode(r"\E[A\e"), Some(b"\x1b[A\x1b".to_vec()));
        assert_eq!(
            decode(r"\n\l\r\t\b\f\s"),
            Some(b"\n\n\r\t\x08\x0c ".to_vec())
        );
        assert_eq!(decode(r"\^\\\,\:"), Some(b"^\\,:".to_vec()));
        // Three octal digits, and a control letter or DEL after a caret.
        assert_eq!(decode(r"\E]104\007"), Some(b"\x1b]104\x07".to_vec()));
        assert_eq!(decode(r"\200\377"), Some(vec![0x80, 0xff]));
        assert_eq!(decode("^G^h^?"), Some(vec![0x07, 0x08, 0x7f]));
        // An unknown escape, a null, a short octal number and a string
        // cut after a backslash or a caret are not decoded.
        assert_eq!(decode(r"\q"), None);
        assert_eq!(decode(r"\000"), None);
        assert_eq!(decode(r"\07"), None);
        assert_eq!(decode(r"\08a"), None);
        assert_eq!(decode("a\\"), None);
        assert_eq!(decode("a^"), None);
        assert_eq!(decode("^ "), None);
    }

    // Exercises the strings of the table that XTGETTCAP decodes.
    // Simulates a query for each of them: every string without parameters
    // and without a delay decodes, so none goes out in source form by
    // accident.
    #[test]
    fn decodes_every_plain_string() {
        for Capability { name, value } in CAPABILITIES {
            let Value::Text(text) = value else {
                continue;
            };
            if text.contains('%') || text.contains("$<") {
                assert_eq!(bytes(text), text.as_bytes(), "{name}");
            } else {
                assert!(decode(text).is_some(), "{name}");
            }
        }
    }

    // Exercises the table that the entry is rendered from.
    // Simulates the rules of terminfo source that tic applies: names that
    // are unique and plain, and strings without a line break and without a
    // comma that is not escaped, since a comma ends a capability.
    #[test]
    fn keeps_capabilities_that_tic_reads() {
        let mut names = HashSet::new();
        for Capability { name, value } in CAPABILITIES {
            // Each name appears once and holds letters and digits alone.
            assert!(names.insert(name), "{name}");
            assert!(
                !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric()),
                "{name}"
            );
            // A string is printable ASCII, and escapes each comma.
            let Value::Text(text) = value else {
                continue;
            };
            assert!(!text.is_empty(), "{name}");
            assert!(
                text.bytes()
                    .all(|byte| byte == b' ' || byte.is_ascii_graphic()),
                "{name}"
            );
            let bytes = text.as_bytes();
            for (at, byte) in bytes.iter().enumerate() {
                assert!(
                    *byte != b',' || (at > 0 && bytes[at - 1] == b'\\'),
                    "{name}"
                );
            }
        }
    }
}
