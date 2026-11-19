use crate::{Slant, Weight};

const MAX_SIZE: f64 = 1_000_000.0;

const WEIGHTS: [(&str, u16); 20] = [
    ("Thin", 100),
    ("Ultra-Light", 200),
    ("Extra-Light", 200),
    ("Light", 300),
    ("Semi-Light", 350),
    ("Demi-Light", 350),
    ("Book", 380),
    ("Regular", 400),
    ("Medium", 500),
    ("Semi-Bold", 600),
    ("Demi-Bold", 600),
    ("Bold", 700),
    ("Ultra-Bold", 800),
    ("Extra-Bold", 800),
    ("Heavy", 900),
    ("Black", 900),
    ("Ultra-Heavy", 1000),
    ("Extra-Heavy", 1000),
    ("Ultra-Black", 1000),
    ("Extra-Black", 1000),
];

const STYLES: [(&str, Slant); 3] = [
    ("Roman", Slant::Roman),
    ("Oblique", Slant::Italic),
    ("Italic", Slant::Italic),
];

const OTHERS: [(&str, &[&str]); 4] = [
    (
        "width",
        &[
            "Ultra-Condensed",
            "Extra-Condensed",
            "Condensed",
            "Semi-Condensed",
            "Semi-Expanded",
            "Expanded",
            "Extra-Expanded",
            "Ultra-Expanded",
        ],
    ),
    (
        "variant",
        &[
            "Small-Caps",
            "All-Small-Caps",
            "Petite-Caps",
            "All-Petite-Caps",
            "Unicase",
            "Title-Caps",
        ],
    ),
    (
        "gravity",
        &[
            "Not-Rotated",
            "South",
            "Upside-Down",
            "North",
            "Rotated-Left",
            "East",
            "Rotated-Right",
            "West",
        ],
    ),
    ("color", &["With-Color", "Without-Color"]),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FontSize {
    Points(f64),
    Pixels(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FontDescription {
    pub family: Option<String>,
    pub weight: Weight,
    pub slant: Slant,
    pub size: Option<FontSize>,
}

impl FontDescription {
    pub fn parse(text: &str) -> FontDescription {
        let mut description = FontDescription {
            family: None,
            weight: Weight::REGULAR,
            slant: Slant::Roman,
            size: None,
        };
        let mut rest = text;
        for stop in ["", ","] {
            let (head, word) = last_word(rest, stop);
            if word.starts_with('@') || word.starts_with('#') {
                rest = head;
            }
        }
        let (head, word) = last_word(rest, ",");
        if let Some(size) = size(word) {
            description.size = Some(size);
            rest = head;
        }
        loop {
            let (head, word) = last_word(rest, ",");
            if word.is_empty() || !description.take_style(word) {
                break;
            }
            rest = head;
        }
        let rest = rest.trim_end();
        let rest = rest.strip_suffix(',').unwrap_or(rest).trim();
        if !rest.is_empty() {
            let families: Vec<&str> = rest.split(',').map(str::trim).collect();
            description.family = Some(families.join(","));
        }
        description
    }

    fn take_style(&mut self, word: &str) -> bool {
        if matches_name("Normal", word) {
            return true;
        }
        if let Some(weight) = weight(word) {
            self.weight = weight;
            return true;
        }
        if let Some(slant) = slant(word) {
            self.slant = slant;
            return true;
        }
        OTHERS.iter().any(|(what, names)| other(word, what, names))
    }
}

fn last_word<'a>(text: &'a str, stop: &str) -> (&'a str, &'a str) {
    let text = text.trim_end_matches(|c: char| c.is_ascii_whitespace());
    let start = text
        .rfind(|c: char| c.is_ascii_whitespace() || stop.contains(c))
        .map_or(0, |at| at + 1);
    (&text[..start], &text[start..])
}

fn size(word: &str) -> Option<FontSize> {
    let (number, pixels) = match word.strip_suffix("px") {
        Some(number) => (number, true),
        None => (word, false),
    };
    let value: f64 = number.parse().ok()?;
    if !(0.0..=MAX_SIZE).contains(&value) {
        return None;
    }
    Some(if pixels {
        FontSize::Pixels(value)
    } else {
        FontSize::Points(value)
    })
}

fn weight(word: &str) -> Option<Weight> {
    let (word, prefixed) = without_prefix(word, "weight");
    let named = WEIGHTS
        .iter()
        .find(|(name, _)| matches_name(name, word))
        .map(|(_, weight)| *weight);
    let weight = named.or_else(|| {
        let number = prefixed.then(|| number(word)).flatten()?;
        Some(number.min(u32::from(Weight::MAX.0)) as u16)
    })?;
    Some(Weight(weight))
}

fn slant(word: &str) -> Option<Slant> {
    let (word, prefixed) = without_prefix(word, "style");
    let named = STYLES
        .iter()
        .find(|(name, _)| matches_name(name, word))
        .map(|(_, slant)| *slant);
    named.or_else(|| {
        let number = prefixed.then(|| number(word)).flatten()?;
        Some(if matches!(number, 1 | 2) {
            Slant::Italic
        } else {
            Slant::Roman
        })
    })
}

fn other(word: &str, what: &str, names: &[&str]) -> bool {
    let (word, prefixed) = without_prefix(word, what);
    names.iter().any(|name| matches_name(name, word)) || (prefixed && number(word).is_some())
}

fn without_prefix<'a>(word: &'a str, what: &str) -> (&'a str, bool) {
    match word
        .strip_prefix(what)
        .and_then(|rest| rest.strip_prefix('='))
    {
        Some(rest) if !rest.is_empty() => (rest, true),
        _ => (word, false),
    }
}

fn number(word: &str) -> Option<u32> {
    if word.is_empty() || !word.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    word.parse::<i32>().ok().map(|number| number as u32)
}

fn matches_name(name: &str, word: &str) -> bool {
    let mut name = name.bytes();
    for byte in word.bytes() {
        loop {
            match name.next() {
                Some(expected) if expected.eq_ignore_ascii_case(&byte) => break,
                Some(b'-') => continue,
                _ => return false,
            }
        }
    }
    name.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_as(
        text: &str,
        family: Option<&str>,
        weight: u16,
        slant: Slant,
        size: Option<FontSize>,
    ) {
        let expected = FontDescription {
            family: family.map(str::to_owned),
            weight: Weight(weight),
            slant,
            size,
        };
        assert_eq!(FontDescription::parse(text), expected, "{text:?}");
    }

    fn points(size: f64) -> Option<FontSize> {
        Some(FontSize::Points(size))
    }

    // Exercises the font names that GNOME's settings hold.
    // Simulates the defaults of GNOME and Ubuntu and names that GNOME
    // Tweaks writes for fonts with styles, read as Pango 1.58 reads them.
    #[test]
    fn reads_the_desktops_font_names() {
        // The defaults: a family and a size.
        read_as(
            "Adwaita Mono 11",
            Some("Adwaita Mono"),
            400,
            Slant::Roman,
            points(11.0),
        );
        read_as(
            "Ubuntu Sans Mono 11",
            Some("Ubuntu Sans Mono"),
            400,
            Slant::Roman,
            points(11.0),
        );
        // Style words after the family, in any case and with or without
        // their hyphen.
        read_as(
            "Monospace Bold Italic 10",
            Some("Monospace"),
            700,
            Slant::Italic,
            points(10.0),
        );
        read_as(
            "DejaVu Sans Mono book 10.5",
            Some("DejaVu Sans Mono"),
            380,
            Slant::Roman,
            points(10.5),
        );
        read_as(
            "JetBrains Mono SemiBold Oblique 12",
            Some("JetBrains Mono"),
            600,
            Slant::Italic,
            points(12.0),
        );
        // A word that names no style stays in the family.
        read_as(
            "Fira Code Retina 10",
            Some("Fira Code Retina"),
            400,
            Slant::Roman,
            points(10.0),
        );
        // A size in pixels.
        read_as(
            "Sans 12px",
            Some("Sans"),
            400,
            Slant::Roman,
            Some(FontSize::Pixels(12.0)),
        );
    }

    // Exercises the less common parts of a Pango font description.
    // Simulates lists of families, numeric fields, words that only Pango
    // uses, variations and features at the end, and names without a
    // family or a size.
    #[test]
    fn reads_every_part_of_a_description() {
        // A list of families keeps its order, trimmed around each name.
        read_as(
            "Ubuntu Mono , Noto Sans Mono, Bold 9",
            Some("Ubuntu Mono,Noto Sans Mono"),
            700,
            Slant::Roman,
            points(9.0),
        );
        // Numbers after the name of a field.
        read_as(
            "Mono weight=450 style=2 11",
            Some("Mono"),
            450,
            Slant::Italic,
            points(11.0),
        );
        // Width, variant and gravity words leave the family and change
        // nothing that rappel reads; Normal is no style at all.
        read_as(
            "Sans Condensed Small-Caps Normal 10",
            Some("Sans"),
            400,
            Slant::Roman,
            points(10.0),
        );
        // Variations and features at the end.
        read_as(
            "Ubuntu Mono Medium 12 @wght=500 #liga=0",
            Some("Ubuntu Mono"),
            500,
            Slant::Roman,
            points(12.0),
        );
        // No family, no size, or nothing at all.
        read_as("Bold 12", None, 700, Slant::Roman, points(12.0));
        read_as("Cantarell", Some("Cantarell"), 400, Slant::Roman, None);
        read_as("  ", None, 400, Slant::Roman, None);
        // A size past Pango's limit, or a number with a unit that Pango
        // does not know, stays in the family.
        read_as(
            "Sans 2000000",
            Some("Sans 2000000"),
            400,
            Slant::Roman,
            None,
        );
        read_as("Sans 12pt", Some("Sans 12pt"), 400, Slant::Roman, None);
    }
}
