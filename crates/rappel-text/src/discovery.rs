use std::{
    ffi::{CStr, CString},
    path::PathBuf,
};

use fontconfig::{
    FC_ANTIALIAS, FC_AUTOHINT, FC_DPI, FC_EMBEDDED_BITMAP, FC_FAMILY, FC_FILE, FC_FONTFORMAT,
    FC_HINT_STYLE, FC_HINTING, FC_LCD_FILTER, FC_RGBA, FC_SIZE, FC_SLANT, FC_STYLE, FC_WEIGHT,
    FontFormat, Fontconfig, FontconfigError, Pattern, UnicodeCoverage,
};
use rappel_unsafe::{FontCharset, pattern_bool};

use crate::{Antialias, Error, RenderOptions, SubpixelOrder, errors::kind::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Weight(pub u16);

const FONTCONFIG_WEIGHTS: [(u16, u16); 13] = [
    (0, 0),
    (100, 0),
    (200, 40),
    (300, 50),
    (350, 55),
    (380, 75),
    (400, 80),
    (500, 100),
    (600, 180),
    (700, 200),
    (800, 205),
    (900, 210),
    (1000, 215),
];

impl Weight {
    pub const REGULAR: Weight = Weight(400);
    pub const BOLD: Weight = Weight(700);
    pub const MAX: Weight = Weight(1000);

    fn fontconfig(self) -> i32 {
        let weight = f64::from(self.min(Weight::MAX).0);
        let point = |(ot, fc): (u16, u16)| (f64::from(ot), f64::from(fc));
        let fc = FONTCONFIG_WEIGHTS
            .windows(2)
            .map(|pair| (point(pair[0]), point(pair[1])))
            .find(|(_, (ot, _))| weight <= *ot)
            .map_or(0.0, |((ot0, fc0), (ot1, fc1))| {
                fc0 + (weight - ot0) * (fc1 - fc0) / (ot1 - ot0)
            });
        (fc + 0.5) as i32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slant {
    Roman,
    Italic,
}

impl Slant {
    fn fontconfig(self) -> i32 {
        match self {
            Slant::Roman => 0,
            Slant::Italic => 100,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HintStyle {
    None,
    Slight,
    Medium,
    Full,
}

impl HintStyle {
    fn fontconfig(self) -> i32 {
        match self {
            HintStyle::None => 0,
            HintStyle::Slight => 1,
            HintStyle::Medium => 2,
            HintStyle::Full => 3,
        }
    }

    fn from_fontconfig(value: i32) -> Option<Self> {
        match value {
            0 => Some(HintStyle::None),
            1 => Some(HintStyle::Slight),
            2 => Some(HintStyle::Medium),
            3 => Some(HintStyle::Full),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LcdFilter {
    None,
    Default,
    Light,
    Legacy,
}

impl LcdFilter {
    fn from_fontconfig(value: i32) -> Option<Self> {
        match value {
            0 => Some(LcdFilter::None),
            1 => Some(LcdFilter::Default),
            2 => Some(LcdFilter::Light),
            3 => Some(LcdFilter::Legacy),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FontQuery {
    pub family: String,
    pub weight: Weight,
    pub slant: Slant,
    pub points: f64,
    pub dpi: f64,
    pub hint_style: HintStyle,
}

impl FontQuery {
    pub fn pixels(&self) -> f64 {
        self.points * self.dpi / 72.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub family: String,
    pub style: String,
    pub path: PathBuf,
    pub index: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontFlags {
    pub antialias: bool,
    pub hinting: bool,
    pub autohint: bool,
    pub embedded_bitmap: bool,
}

impl Default for FontFlags {
    fn default() -> Self {
        FontFlags {
            antialias: true,
            hinting: true,
            autohint: false,
            embedded_bitmap: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub candidate: Candidate,
    pub hint_style: Option<HintStyle>,
    pub subpixel_order: Option<SubpixelOrder>,
    pub lcd_filter: Option<LcdFilter>,
    pub flags: FontFlags,
}

impl Match {
    pub fn unmatched(candidate: Candidate) -> Match {
        Match {
            candidate,
            hint_style: None,
            subpixel_order: None,
            lcd_filter: None,
            flags: FontFlags::default(),
        }
    }

    pub fn render_options(
        &self,
        antialias: Antialias,
        hint_style: HintStyle,
        pixels: f64,
    ) -> RenderOptions {
        let flags = self.flags;
        let unhinted = !flags.hinting || matches!(self.hint_style, Some(HintStyle::None));
        RenderOptions {
            pixels,
            antialias: if flags.antialias {
                antialias
            } else {
                Antialias::None
            },
            hint_style: if flags.antialias && unhinted {
                HintStyle::None
            } else {
                hint_style
            },
            lcd_filter: self.lcd_filter.unwrap_or(LcdFilter::Default),
            autohint: flags.autohint,
            bitmaps: flags.embedded_bitmap || !flags.antialias,
        }
    }
}

pub(crate) struct Fallback {
    pub(crate) candidate: Candidate,
    charset: FontCharset,
}

impl Fallback {
    pub(crate) fn covers(&self, ch: char) -> bool {
        self.charset.has(ch)
    }
}

pub struct Discovery {
    fc: Fontconfig,
}

impl Discovery {
    pub fn new() -> Result<Self, Error> {
        Fontconfig::new()
            .map(|fc| Discovery { fc })
            .ok_or(FONTCONFIG_UNAVAILABLE.into())
    }

    pub fn best(&self, query: &FontQuery) -> Result<Match, Error> {
        let mut pattern = self.hinted(self.pattern(query)?, query)?;
        let found = pattern.font_match().map_err(fontconfig_failed)?;
        if !is_supported(&found) {
            tracing::warn!(
                path = found.filename().unwrap_or_default(),
                "unsupported font format"
            );
            return UNSUPPORTED_FORMAT.into();
        }
        read_match(&found)
    }

    pub(crate) fn fallbacks(&self, query: &FontQuery) -> Result<Vec<Fallback>, Error> {
        let mut pattern = self.hinted(self.styled(query)?, query)?;
        let sorted = pattern
            .sort_fonts(UnicodeCoverage::Trim)
            .map_err(fontconfig_failed)?;
        let fallbacks = sorted
            .iter()
            .filter(is_supported)
            .filter_map(|font| {
                Some(Fallback {
                    candidate: read_candidate(&font).ok()?,
                    charset: FontCharset::of(&font)?,
                })
            })
            .collect();
        Ok(fallbacks)
    }

    pub fn settle(&self, query: &FontQuery, candidate: &Candidate) -> Result<Match, Error> {
        let mut pattern = self.pattern(query)?;
        pattern
            .add_string(FC_FILE, &c_string(&candidate.path.to_string_lossy())?)
            .map_err(fontconfig_failed)?;
        if !candidate.style.is_empty() {
            pattern
                .add_string(FC_STYLE, &c_string(&candidate.style)?)
                .map_err(fontconfig_failed)?;
        }
        let mut pattern = self.hinted(pattern, query)?;
        let found = read_match(&pattern.font_match().map_err(fontconfig_failed)?)?;
        if found.candidate.path == candidate.path {
            Ok(Match {
                candidate: candidate.clone(),
                ..found
            })
        } else {
            Ok(Match::unmatched(candidate.clone()))
        }
    }

    fn pattern(&self, query: &FontQuery) -> Result<Pattern<'_>, Error> {
        let mut pattern = self.styled(query)?;
        pattern
            .add_string(FC_FONTFORMAT, c"TrueType")
            .map_err(fontconfig_failed)?;
        pattern
            .add_string(FC_FONTFORMAT, c"CFF")
            .map_err(fontconfig_failed)?;
        Ok(pattern)
    }

    fn hinted<'a>(
        &self,
        mut pattern: Pattern<'a>,
        query: &FontQuery,
    ) -> Result<Pattern<'a>, Error> {
        let mut substituted = pattern.clone();
        substituted.config_substitute().map_err(fontconfig_failed)?;
        if let Err(FontconfigError::NoMatch) = substituted.get_int(FC_HINT_STYLE) {
            pattern
                .add_integer(FC_HINT_STYLE, query.hint_style.fontconfig())
                .map_err(fontconfig_failed)?;
        }
        Ok(pattern)
    }

    fn styled(&self, query: &FontQuery) -> Result<Pattern<'_>, Error> {
        let mut pattern = Pattern::new(&self.fc).map_err(fontconfig_failed)?;
        for family in query.family.split(',') {
            pattern
                .add_string(FC_FAMILY, &c_string(family.trim())?)
                .map_err(fontconfig_failed)?;
        }
        pattern
            .add_integer(FC_WEIGHT, query.weight.fontconfig())
            .map_err(fontconfig_failed)?;
        pattern
            .add_integer(FC_SLANT, query.slant.fontconfig())
            .map_err(fontconfig_failed)?;
        pattern
            .add_integer(FC_SIZE, query.points.round() as i32)
            .map_err(fontconfig_failed)?;
        pattern
            .add_integer(FC_DPI, query.dpi.round() as i32)
            .map_err(fontconfig_failed)?;
        Ok(pattern)
    }
}

fn is_supported(pattern: &Pattern) -> bool {
    matches!(pattern.format(), Ok(FontFormat::TrueType | FontFormat::CFF))
}

fn c_string(text: &str) -> Result<CString, Error> {
    CString::new(text).map_err(|_| NUL_BYTE.into())
}

fn fontconfig_failed(error: FontconfigError) -> Error {
    tracing::warn!(%error, "fontconfig failed");
    FONTCONFIG_FAILED.into()
}

fn text(pattern: &Pattern, name: &CStr) -> String {
    pattern.get_string(name).unwrap_or_default().to_owned()
}

fn read_candidate(pattern: &Pattern) -> Result<Candidate, Error> {
    Ok(Candidate {
        family: text(pattern, FC_FAMILY),
        style: text(pattern, FC_STYLE),
        path: PathBuf::from(pattern.filename().map_err(fontconfig_failed)?),
        index: pattern
            .face_index()
            .ok()
            .and_then(|index| u32::try_from(index).ok())
            .unwrap_or(0),
    })
}

fn read_match(pattern: &Pattern) -> Result<Match, Error> {
    Ok(Match {
        candidate: read_candidate(pattern)?,
        hint_style: pattern
            .get_int(FC_HINT_STYLE)
            .ok()
            .and_then(HintStyle::from_fontconfig),
        subpixel_order: pattern
            .get_int(FC_RGBA)
            .ok()
            .and_then(SubpixelOrder::from_fontconfig),
        lcd_filter: pattern
            .get_int(FC_LCD_FILTER)
            .ok()
            .and_then(LcdFilter::from_fontconfig),
        flags: read_flags(pattern),
    })
}

fn read_flags(pattern: &Pattern) -> FontFlags {
    let flag = |name, absent| pattern_bool(pattern, name).unwrap_or(absent);
    let absent = FontFlags::default();
    FontFlags {
        antialias: flag(FC_ANTIALIAS, absent.antialias),
        hinting: flag(FC_HINTING, absent.hinting),
        autohint: flag(FC_AUTOHINT, absent.autohint),
        embedded_bitmap: flag(FC_EMBEDDED_BITMAP, absent.embedded_bitmap),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SubpixelOrder;

    fn ubuntu_mono(weight: Weight) -> FontQuery {
        FontQuery {
            family: "Ubuntu Mono".to_owned(),
            weight,
            slant: Slant::Roman,
            points: 13.0,
            dpi: 96.0,
            hint_style: HintStyle::Slight,
        }
    }

    fn discovery() -> Option<Discovery> {
        let found = Discovery::new().ok();
        if found.is_none() {
            eprintln!("skipped: fontconfig is not available");
        }
        found
    }

    // Exercises how the desktop's options meet those of the matched font.
    // Simulates cairo's _get_pattern_ft_options and _cairo_ft_options_merge
    // for GTK 3's options, which always name the antialiasing and the hint
    // style and never the LCD filter.
    #[test]
    fn merges_the_options_as_cairo_does() {
        let found = |hint_style, lcd_filter| Match {
            candidate: Candidate {
                family: "Adwaita Mono".to_owned(),
                style: "Regular".to_owned(),
                path: PathBuf::from("/fonts/AdwaitaMono-Regular.ttf"),
                index: 0,
            },
            hint_style,
            subpixel_order: None,
            lcd_filter,
            flags: FontFlags::default(),
        };
        let gray = Antialias::Gray;
        // The desktop's hint style wins over the font's, whatever it is.
        let options =
            found(Some(HintStyle::Slight), None).render_options(gray, HintStyle::Full, 17.0);
        assert_eq!(options.hint_style, HintStyle::Full);
        assert_eq!(options.pixels, 17.0);
        let options = found(None, None).render_options(gray, HintStyle::Medium, 17.0);
        assert_eq!(options.hint_style, HintStyle::Medium);
        // A font without hinting turns it off.
        let options =
            found(Some(HintStyle::None), None).render_options(gray, HintStyle::Full, 17.0);
        assert_eq!(options.hint_style, HintStyle::None);
        // The antialiasing is the desktop's.
        let options = found(None, None).render_options(Antialias::None, HintStyle::Slight, 17.0);
        assert_eq!(options.antialias, Antialias::None);
        // The LCD filter is the font's, or FreeType's default without one.
        let options =
            found(None, Some(LcdFilter::Light)).render_options(gray, HintStyle::Slight, 17.0);
        assert_eq!(options.lcd_filter, LcdFilter::Light);
        let options = found(None, None).render_options(gray, HintStyle::Slight, 17.0);
        assert_eq!(options.lcd_filter, LcdFilter::Default);
        // A font that fontconfig's rules leave alone takes the desktop's
        // options and keeps its embedded bitmaps.
        let flagged = |flags| Match {
            flags,
            ..found(None, None)
        };
        let rgb = Antialias::Subpixel(SubpixelOrder::Rgb);
        let defaults = FontFlags::default();
        let options = flagged(defaults).render_options(rgb, HintStyle::Full, 17.0);
        assert_eq!(
            (
                options.antialias,
                options.hint_style,
                options.autohint,
                options.bitmaps
            ),
            (rgb, HintStyle::Full, false, true)
        );
        // A font denied antialiasing goes without, whatever the desktop
        // asks. It keeps the desktop's hint style and its embedded bitmaps,
        // even where the rules also deny them.
        let aliased = FontFlags {
            antialias: false,
            hinting: false,
            embedded_bitmap: false,
            ..defaults
        };
        let options = flagged(aliased).render_options(rgb, HintStyle::Full, 17.0);
        assert_eq!(
            (options.antialias, options.hint_style, options.bitmaps),
            (Antialias::None, HintStyle::Full, true)
        );
        // An aliased font whose hint style is none keeps the desktop's.
        let options = Match {
            flags: FontFlags {
                antialias: false,
                ..defaults
            },
            ..found(Some(HintStyle::None), None)
        }
        .render_options(rgb, HintStyle::Slight, 17.0);
        assert_eq!(options.hint_style, HintStyle::Slight);
        // An antialiased font denied hinting goes without.
        let unhinted = FontFlags {
            hinting: false,
            ..defaults
        };
        let options = flagged(unhinted).render_options(rgb, HintStyle::Full, 17.0);
        assert_eq!(options.hint_style, HintStyle::None);
        // A font given the autohinter says so to the rasterizer, and one
        // denied embedded bitmaps leaves them out.
        let autohinted = FontFlags {
            autohint: true,
            embedded_bitmap: false,
            ..defaults
        };
        let options = flagged(autohinted).render_options(rgb, HintStyle::Full, 17.0);
        assert_eq!((options.autohint, options.bitmaps), (true, false));
        // A font denied embedded bitmaps leaves them out also where the
        // desktop turns antialiasing off.
        let bare = FontFlags {
            embedded_bitmap: false,
            ..defaults
        };
        let options = flagged(bare).render_options(Antialias::None, HintStyle::Slight, 17.0);
        assert_eq!(
            (options.antialias, options.bitmaps),
            (Antialias::None, false)
        );
    }

    // Exercises the conversion from points to pixels.
    // Simulates Guake's Ubuntu Mono 13 at GNOME's 96 dpi.
    #[test]
    fn converts_points_to_pixels() {
        // 13 pt at 96 dpi is 17 1/3 px.
        let pixels = ubuntu_mono(Weight::REGULAR).pixels();
        assert!((pixels - 52.0 / 3.0).abs() < 1e-9);
    }

    // Exercises the fontconfig values of weights, slants and hint styles.
    // Simulates the constants in fontconfig.h.
    #[test]
    fn maps_query_values_to_fontconfig() {
        // Check the named weights against FC_WEIGHT_*, as
        // FcWeightFromOpenType converts them.
        for (weight, fontconfig) in [
            (100, 0),
            (200, 40),
            (300, 50),
            (350, 55),
            (380, 75),
            (400, 80),
            (500, 100),
            (600, 180),
            (700, 200),
            (800, 205),
            (900, 210),
            (1000, 215),
        ] {
            assert_eq!(Weight(weight).fontconfig(), fontconfig, "{weight}");
        }
        // A weight between two of them takes the line between their values,
        // rounded, and one past the heaviest takes the heaviest.
        assert_eq!(Weight(450).fontconfig(), 90);
        assert_eq!(Weight(650).fontconfig(), 190);
        assert_eq!(Weight(50).fontconfig(), 0);
        assert_eq!(Weight(1200).fontconfig(), 215);
        // Check each slant against FC_SLANT_*.
        assert_eq!(Slant::Roman.fontconfig(), 0);
        assert_eq!(Slant::Italic.fontconfig(), 100);
        // Check that each hint style survives the round trip.
        for style in [
            HintStyle::None,
            HintStyle::Slight,
            HintStyle::Medium,
            HintStyle::Full,
        ] {
            assert_eq!(HintStyle::from_fontconfig(style.fontconfig()), Some(style));
        }
    }

    // Exercises reading hint styles, subpixel orders and LCD filters from
    // fontconfig values.
    // Simulates the four known values of each and those that name none.
    #[test]
    fn reads_hint_styles_subpixel_orders_and_lcd_filters() {
        // Check an unknown hint style.
        assert_eq!(HintStyle::from_fontconfig(4), None);
        // Check the known subpixel orders, and the values of a rule that
        // leaves the order unknown and of one that turns subpixels off.
        let order = SubpixelOrder::from_fontconfig;
        assert_eq!(order(1), Some(SubpixelOrder::Rgb));
        assert_eq!(order(2), Some(SubpixelOrder::Bgr));
        assert_eq!(order(3), Some(SubpixelOrder::Vrgb));
        assert_eq!(order(4), Some(SubpixelOrder::Vbgr));
        assert_eq!(order(0), None);
        assert_eq!(order(5), None);
        // Check the known LCD filters and an unknown value.
        assert_eq!(LcdFilter::from_fontconfig(0), Some(LcdFilter::None));
        assert_eq!(LcdFilter::from_fontconfig(1), Some(LcdFilter::Default));
        assert_eq!(LcdFilter::from_fontconfig(2), Some(LcdFilter::Light));
        assert_eq!(LcdFilter::from_fontconfig(3), Some(LcdFilter::Legacy));
        assert_eq!(LcdFilter::from_fontconfig(-1), None);
    }

    // Exercises text that cannot reach fontconfig.
    // Simulates a configured family name with a NUL byte in it.
    #[test]
    fn rejects_text_with_a_nul_byte() {
        // Convert a name with an embedded NUL.
        let err = c_string("Ubuntu\0Mono").err().unwrap();
        // Check that the error is the one for a NUL byte.
        assert_eq!(err.kind(), NUL_BYTE);
    }

    // Exercises matching against the system's fontconfig.
    // Simulates Guake's font, Ubuntu Mono 13, in regular and bold; skipped
    // when fontconfig or the font is missing.
    #[test]
    fn matches_ubuntu_mono_in_regular_and_bold() {
        let Some(discovery) = discovery() else {
            return;
        };
        // Match the regular weight, or skip when the family is missing.
        let regular = discovery.best(&ubuntu_mono(Weight::REGULAR)).unwrap();
        if regular.candidate.family != "Ubuntu Mono" {
            eprintln!("skipped: Ubuntu Mono is not installed");
            return;
        }
        // The bold weight matches a bold face of the same family.
        let bold = discovery.best(&ubuntu_mono(Weight::BOLD)).unwrap();
        assert_eq!(bold.candidate.family, "Ubuntu Mono");
        assert!(bold.candidate.style.contains("Bold"));
        assert_ne!(bold.candidate, regular.candidate);
    }

    // Exercises settling the render settings of a font found earlier.
    // Simulates settling the best match for Ubuntu Mono, which must give
    // the settings the match itself carried; skipped when fontconfig or the
    // font is missing.
    #[test]
    fn settles_the_same_render_settings_as_the_match() {
        let Some(discovery) = discovery() else {
            return;
        };
        // Match the font, or skip when the family is missing.
        let query = ubuntu_mono(Weight::REGULAR);
        let best = discovery.best(&query).unwrap();
        if best.candidate.family != "Ubuntu Mono" {
            eprintln!("skipped: Ubuntu Mono is not installed");
            return;
        }
        // Settle the matched font again by its file.
        let settled = discovery.settle(&query, &best.candidate).unwrap();
        assert_eq!(settled, best);
    }

    // Exercises the sorted list of fallback fonts, which keeps every font:
    // fontconfig 0.11 sends UnicodeCoverage::Trim to FcFontSort as FcFalse.
    // Simulates a letter that the requested font covers and a Powerline
    // separator that only a symbol font covers; skipped when fontconfig or
    // the fonts are missing.
    #[test]
    fn sorts_the_fallback_fonts() {
        let Some(discovery) = discovery() else {
            return;
        };
        // The requested family comes first, and covers a letter.
        let fallbacks = discovery.fallbacks(&ubuntu_mono(Weight::REGULAR)).unwrap();
        let Some(first) = fallbacks
            .first()
            .filter(|first| first.candidate.family == "Ubuntu Mono")
        else {
            eprintln!("skipped: Ubuntu Mono is not installed");
            return;
        };
        assert!(first.covers('A'));
        // The other styles of the family add no character, and stay in the
        // list.
        let family = fallbacks
            .iter()
            .filter(|font| font.candidate.family == "Ubuntu Mono")
            .count();
        assert!(family > 1);
        // A Powerline separator comes from a later font, which covers it.
        let Some(symbol) = fallbacks.iter().find(|font| font.covers('\u{e0b0}')) else {
            eprintln!("skipped: no font covers U+E0B0");
            return;
        };
        assert_ne!(symbol.candidate.path, first.candidate.path);
    }

    // Exercises the sorted list of fallback fonts against a trimmed sort: the
    // list holds more fonts than a trimmed sort does, whichever value of
    // UnicodeCoverage asks FcFontSort to trim. fontconfig 0.11 sends Trim as
    // FcFalse, so a version that sends it as FcTrue fails this test until
    // fallbacks asks for NoTrim.
    // Simulates the fonts of any machine; skipped when fontconfig is missing
    // or when every font adds characters, so that trimming drops none.
    #[test]
    fn keeps_the_fonts_that_trimming_drops() {
        let Some(discovery) = discovery() else {
            return;
        };
        let query = ubuntu_mono(Weight::REGULAR);
        // Count the fonts in formats that rappel loads, sorted with each
        // value of UnicodeCoverage.
        let sort = |coverage| {
            let mut pattern = discovery.styled(&query).unwrap();
            let sorted = pattern.sort_fonts(coverage).unwrap();
            sorted.iter().filter(is_supported).count()
        };
        let (with_trim, with_no_trim) =
            (sort(UnicodeCoverage::Trim), sort(UnicodeCoverage::NoTrim));
        let trimmed = with_trim.min(with_no_trim);
        // Skip when both sorts hold the same fonts, since then the test
        // cannot tell them apart.
        if with_trim == with_no_trim {
            eprintln!("skipped: trimming drops no font");
            return;
        }
        // The fallback list holds more fonts than the trimmed sort.
        let fallbacks = discovery.fallbacks(&query).unwrap();
        assert!(
            fallbacks.len() > trimmed,
            "{} fallback fonts, {trimmed} in a trimmed sort: if fontconfig now \
             sends Trim as FcTrue, fallbacks must ask for NoTrim",
            fallbacks.len()
        );
    }
}
