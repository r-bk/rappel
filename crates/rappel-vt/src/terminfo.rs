use std::fmt::Write;

const NAMES: &str = "xterm-rappel|rappel drop-down terminal";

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
    text("ech", r"\E[%p1%dX"),
    text("ed", r"\E[J"),
    text("el", r"\E[K"),
    text("el1", r"\E[1K"),
    text("flash", r"\E[?5h$<100/>\E[?5l"),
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
    text("Se", r"\E[2 q"),
    text(
        "Setulc",
        r"\E[58:2::%p1%{65536}%/%d:%p1%{256}%/%{255}%&%d:%p1%{255}%&%dm",
    ),
    text("Smol", r"\E[53m"),
    text("Smulx", r"\E[4:%p1%dm"),
    text("Ss", r"\E[%p1%d q"),
    text("Sync", r"\E[?2026%?%p1%{1}%-%tl%eh%;"),
    text("XM", r"\E[?1006;1000%?%p1%{1}%=%th%el%;"),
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
    text("smxx", r"\E[9m"),
    text("xm", r"\E[<%i%p3%d;%p1%d;%p2%d;%?%p4%tM%em%;"),
];

pub fn terminfo() -> String {
    let mut source = format!("{NAMES},\n");
    for Capability { name, value } in CAPABILITIES {
        let _ = match value {
            Value::Flag => writeln!(source, "\t{name},"),
            Value::Number(number) => writeln!(source, "\t{name}#{number},"),
            Value::Text(text) => writeln!(source, "\t{name}={text},"),
        };
    }
    source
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
