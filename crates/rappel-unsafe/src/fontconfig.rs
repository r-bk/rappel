use std::{
    ffi::CStr,
    ptr::{self, NonNull},
};

use fontconfig::Pattern;
use fontconfig_sys::{
    FcBool, FcCharSet, FcResultMatch, constants::FC_CHARSET, ffi_dispatch, statics::LIB,
};

pub fn pattern_bool(pattern: &Pattern<'_>, object: &CStr) -> Option<bool> {
    let mut value: FcBool = 0;
    // SAFETY: `pattern` holds a reference to a live `FcPattern`, which
    // FcPatternGetBool only reads, and `object` is a C string that outlives
    // the call. It writes one `FcBool` into `value`, and only on a match.
    let result = unsafe {
        ffi_dispatch!(
            LIB,
            FcPatternGetBool,
            pattern.as_ptr().cast_mut(),
            object.as_ptr(),
            0,
            &mut value
        )
    };
    (result == FcResultMatch).then_some(value != 0)
}

pub struct FontCharset {
    charset: NonNull<FcCharSet>,
}

impl FontCharset {
    pub fn of(pattern: &Pattern<'_>) -> Option<FontCharset> {
        let mut charset: *mut FcCharSet = ptr::null_mut();
        // SAFETY: `pattern` holds a reference to a live `FcPattern`, which
        // FcPatternGetCharSet only reads, and FC_CHARSET is a C string. It
        // stores into `charset` a pointer to a charset that the pattern owns,
        // valid while the pattern lives.
        let result = unsafe {
            ffi_dispatch!(
                LIB,
                FcPatternGetCharSet,
                pattern.as_ptr().cast_mut(),
                FC_CHARSET.as_ptr(),
                0,
                &mut charset
            )
        };
        if result != FcResultMatch {
            return None;
        }
        let charset = NonNull::new(charset)?;
        // SAFETY: `charset` belongs to `pattern`, which the borrow keeps
        // alive. FcCharSetCopy takes a reference to it, or to the cache that
        // holds it, which `Drop` gives back, so the charset outlives the
        // pattern for as long as this value lives.
        let copy = unsafe { ffi_dispatch!(LIB, FcCharSetCopy, charset.as_ptr()) };
        NonNull::new(copy).map(|charset| FontCharset { charset })
    }

    pub fn has(&self, c: char) -> bool {
        // SAFETY: `self` holds a reference to the charset, so it is alive,
        // and FcCharSetHasChar only reads it.
        unsafe { ffi_dispatch!(LIB, FcCharSetHasChar, self.charset.as_ptr(), u32::from(c)) != 0 }
    }
}

impl Drop for FontCharset {
    fn drop(&mut self) {
        // SAFETY: `self` holds one reference to the charset, taken by
        // FcCharSetCopy, and gives it back here once.
        unsafe { ffi_dispatch!(LIB, FcCharSetDestroy, self.charset.as_ptr()) }
    }
}

#[cfg(test)]
mod tests {
    use fontconfig::{
        CharSet, FC_ANTIALIAS, FC_AUTOHINT, FC_FAMILY, FC_HINTING, Fontconfig, Pattern,
    };
    use fontconfig_sys::{ffi_dispatch, statics::LIB};

    use super::{FontCharset, pattern_bool};

    // Exercises the yes/no values of a pattern: one that the pattern holds
    // reads back, false or true, and one that it lacks or holds as another
    // type reads as none.
    // Simulates the render settings that fontconfig's rules leave in the
    // match of a font, with a pattern parsed from a font name.
    #[test]
    fn reads_the_boolean_values_of_a_pattern() {
        let Some(fc) = Fontconfig::new() else {
            eprintln!("skipped: fontconfig is not available");
            return;
        };
        // Parse a name that turns antialiasing off and hinting on.
        let name = c"sans:antialias=false:hinting=true";
        // SAFETY: `name` is a C string, which FcNameParse only reads; it
        // returns a new pattern, or null when it runs out of memory.
        let parsed = unsafe { ffi_dispatch!(LIB, FcNameParse, name.as_ptr().cast()) };
        assert!(!parsed.is_null());
        // SAFETY: `parsed` is a live pattern. `from_pattern` takes a
        // reference of its own, so the one that FcNameParse gave goes back.
        let pattern = unsafe { Pattern::from_pattern(&fc, parsed) };
        // SAFETY: this gives back the reference that FcNameParse returned,
        // once; `pattern` holds its own.
        unsafe { ffi_dispatch!(LIB, FcPatternDestroy, parsed) };
        // Read the two values back, and two that are no yes/no values.
        assert_eq!(pattern_bool(&pattern, FC_ANTIALIAS), Some(false));
        assert_eq!(pattern_bool(&pattern, FC_HINTING), Some(true));
        assert_eq!(pattern_bool(&pattern, FC_AUTOHINT), None);
        assert_eq!(pattern_bool(&pattern, FC_FAMILY), None);
    }

    // Exercises the charset of a matched font: it covers a letter and not
    // a code point that Unicode leaves unassigned, also after the pattern
    // and the font it came from are gone. A pattern that names no font has
    // no charset.
    // Simulates rappel-text asking whether a fallback font covers a
    // character; skipped when fontconfig or the fonts are missing.
    #[test]
    fn reads_the_charset_of_a_font() {
        let Some(fc) = Fontconfig::new() else {
            eprintln!("skipped: fontconfig is not available");
            return;
        };
        // Match a monospace font and take its charset.
        let mut pattern = Pattern::new(&fc).unwrap();
        pattern.add_string(FC_FAMILY, c"monospace").unwrap();
        let charset = {
            let Ok(font) = pattern.font_match() else {
                eprintln!("skipped: no font is installed");
                return;
            };
            let Some(charset) = FontCharset::of(&font) else {
                eprintln!("skipped: no font is installed");
                return;
            };
            charset
        };
        // The font is gone, and its charset still answers.
        assert!(charset.has('a'));
        assert!(!charset.has('\u{378}'));
        // The query pattern names a family, not a font, so it has none.
        assert!(FontCharset::of(&pattern).is_none());
    }

    // Exercises a charset that a pattern holds in memory, not in the cache
    // of fontconfig: it still answers after the pattern is gone.
    // Simulates a pattern built by hand, as no cached font gives one.
    #[test]
    fn keeps_a_charset_that_outlives_its_pattern() {
        let Some(fc) = Fontconfig::new() else {
            eprintln!("skipped: fontconfig is not available");
            return;
        };
        // Give a new pattern a charset of one letter, and take it back.
        let mut letters = CharSet::new(&fc).unwrap();
        letters.add_char('a').unwrap();
        let mut pattern = Pattern::new(&fc).unwrap();
        pattern.add_charset(letters).unwrap();
        let charset = FontCharset::of(&pattern).unwrap();
        // The pattern is gone, and the charset still has the letter alone.
        drop(pattern);
        assert!(charset.has('a'));
        assert!(!charset.has('b'));
    }
}
