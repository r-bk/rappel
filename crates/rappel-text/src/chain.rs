use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use crate::{Candidate, Discovery, Face, FontQuery, discovery::Fallback};

pub struct FontChain {
    query: FontQuery,
    primary: Face,
    fallbacks: Vec<Face>,
    sorted: Option<Vec<Fallback>>,
    by_char: HashMap<char, Option<usize>>,
    broken: HashSet<(PathBuf, u32)>,
}

impl FontChain {
    pub fn new(query: FontQuery, primary: Face) -> Self {
        FontChain {
            query,
            primary,
            fallbacks: Vec::new(),
            sorted: None,
            by_char: HashMap::new(),
            broken: HashSet::new(),
        }
    }

    pub fn primary(&self) -> &Face {
        &self.primary
    }

    pub fn face_for(&mut self, discovery: &Discovery, ch: char) -> &Face {
        if self.primary.covers(ch) {
            return &self.primary;
        }
        let slot = match self.by_char.get(&ch) {
            Some(&slot) => slot,
            None => {
                let slot = self.find(discovery, ch);
                self.by_char.insert(ch, slot);
                slot
            }
        };
        slot.and_then(|i| self.fallbacks.get(i))
            .unwrap_or(&self.primary)
    }

    fn find(&mut self, discovery: &Discovery, ch: char) -> Option<usize> {
        let sorted = match self.sorted.take() {
            Some(sorted) => sorted,
            None => discovery.fallbacks(&self.query).ok()?,
        };
        let found = sorted
            .iter()
            .filter(|fallback| fallback.covers(ch))
            .find_map(|fallback| self.adopt(fallback.candidate.clone(), ch));
        self.sorted = Some(sorted);
        found
    }

    fn adopt(&mut self, candidate: Candidate, ch: char) -> Option<usize> {
        let font = (candidate.path, candidate.index);
        if self.broken.contains(&font) {
            return None;
        }
        let known = self
            .fallbacks
            .iter()
            .position(|f| f.path() == font.0 && f.index() == font.1);
        let i = match known {
            Some(i) => i,
            None => {
                let Ok(face) = Face::load(&font.0, font.1) else {
                    self.broken.insert(font);
                    return None;
                };
                self.fallbacks.push(face);
                self.fallbacks.len() - 1
            }
        };
        self.fallbacks.get(i)?.covers(ch).then_some(i)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::{HintStyle, Slant, Weight};

    const ADWAITA_MONO: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fixtures/fonts/AdwaitaMono-Regular.ttf"
    );

    fn chain() -> FontChain {
        let query = FontQuery {
            family: "Adwaita Mono".to_owned(),
            weight: Weight::REGULAR,
            slant: Slant::Roman,
            points: 13.0,
            dpi: 96.0,
            hint_style: HintStyle::Slight,
        };
        FontChain::new(query, Face::load(Path::new(ADWAITA_MONO), 0).unwrap())
    }

    fn discovery() -> Option<Discovery> {
        let found = Discovery::new().ok();
        if found.is_none() {
            eprintln!("skipped: fontconfig is not available");
        }
        found
    }

    // Exercises a character the primary font covers.
    // Simulates plain ASCII text in Adwaita Mono, which needs no fallback;
    // skipped when fontconfig is missing.
    #[test]
    fn uses_the_primary_font_when_it_covers_the_character() {
        let Some(discovery) = discovery() else {
            return;
        };
        // A covered character comes from the primary font without asking
        // fontconfig.
        let mut chain = chain();
        assert_eq!(
            chain.face_for(&discovery, 'A').path(),
            Path::new(ADWAITA_MONO)
        );
        assert!(chain.by_char.is_empty());
    }

    // Exercises characters that no font covers.
    // Simulates two private-use code points of plane 16; skipped when
    // fontconfig is missing or a system font covers the first.
    #[test]
    fn falls_back_to_the_primary_font_when_nothing_covers_the_character() {
        let Some(discovery) = discovery() else {
            return;
        };
        // Look the character up, or skip when some font covers it.
        let mut chain = chain();
        let ch = '\u{10fffd}';
        if chain.face_for(&discovery, ch).path() != Path::new(ADWAITA_MONO) {
            eprintln!("skipped: a system font covers U+10FFFD");
            return;
        }
        // The answer is remembered, and no font kept as a fallback covers
        // the character.
        assert_eq!(chain.by_char.get(&ch), Some(&None));
        assert!(chain.fallbacks.iter().all(|f| !f.covers(ch)));
        // The fonts were sorted for this first character that the primary
        // font lacks, and a second one takes the same list instead of
        // sorting again.
        let sorted = chain.sorted.as_ref().map(|sorted| sorted.as_ptr());
        assert!(sorted.is_some());
        chain.face_for(&discovery, '\u{10fffc}');
        assert_eq!(chain.sorted.as_ref().map(|sorted| sorted.as_ptr()), sorted);
    }

    // Exercises fallback to a system font and its reuse.
    // Simulates two CJK characters after Adwaita Mono; skipped when
    // fontconfig is missing or no system font covers them.
    #[test]
    fn loads_a_fallback_font_once_for_the_characters_it_covers() {
        let Some(discovery) = discovery() else {
            return;
        };
        // Look up a CJK character that Adwaita Mono lacks.
        let mut chain = chain();
        let (first, second) = ('\u{4e2d}', '\u{6587}');
        assert!(!chain.primary().covers(first));
        let path = chain.face_for(&discovery, first).path().to_owned();
        if path == Path::new(ADWAITA_MONO) {
            eprintln!("skipped: no system font covers U+4E2D");
            return;
        }
        // The fallback covers the character.
        assert!(chain.fallbacks[0].covers(first));
        // When the same font covers a second character, it is not loaded
        // again.
        if chain.face_for(&discovery, second).path() == path {
            assert_eq!(chain.fallbacks.len(), 1);
        }
    }

    // Exercises a fallback font that fails to load.
    // Simulates a font that fontconfig still lists after its file was
    // removed, and that is installed again later.
    #[test]
    fn does_not_load_a_broken_fallback_font_again() {
        // Point a candidate at a file that does not exist.
        let path = std::env::temp_dir().join(format!(
            "rappel-chain-{}-AdwaitaMono-Regular.ttf",
            std::process::id()
        ));
        let candidate = Candidate {
            family: "Adwaita Mono".to_owned(),
            style: "Regular".to_owned(),
            path: path.clone(),
            index: 0,
        };
        let mut chain = chain();
        // The font fails to load, so the character gets no fallback.
        assert_eq!(chain.adopt(candidate.clone(), 'A'), None);
        // Put a valid font at the same path.
        std::fs::copy(ADWAITA_MONO, &path).unwrap();
        // The font is remembered as broken and not loaded again.
        let again = chain.adopt(candidate, 'B');
        std::fs::remove_file(&path).unwrap();
        assert_eq!(again, None);
        assert!(chain.fallbacks.is_empty());
    }
}
