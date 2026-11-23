const TEXT_PRESENTATION: char = '\u{fe0e}';
const EMOJI_PRESENTATION: char = '\u{fe0f}';
const KEYCAP: char = '\u{20e3}';
const SKIN_TONES: std::ops::RangeInclusive<char> = '\u{1f3fb}'..='\u{1f3ff}';

const PRESENTED_AS_EMOJI: [(char, char); 81] = [
    ('\u{231a}', '\u{231b}'),
    ('\u{23e9}', '\u{23ec}'),
    ('\u{23f0}', '\u{23f0}'),
    ('\u{23f3}', '\u{23f3}'),
    ('\u{25fd}', '\u{25fe}'),
    ('\u{2614}', '\u{2615}'),
    ('\u{2648}', '\u{2653}'),
    ('\u{267f}', '\u{267f}'),
    ('\u{2693}', '\u{2693}'),
    ('\u{26a1}', '\u{26a1}'),
    ('\u{26aa}', '\u{26ab}'),
    ('\u{26bd}', '\u{26be}'),
    ('\u{26c4}', '\u{26c5}'),
    ('\u{26ce}', '\u{26ce}'),
    ('\u{26d4}', '\u{26d4}'),
    ('\u{26ea}', '\u{26ea}'),
    ('\u{26f2}', '\u{26f3}'),
    ('\u{26f5}', '\u{26f5}'),
    ('\u{26fa}', '\u{26fa}'),
    ('\u{26fd}', '\u{26fd}'),
    ('\u{2705}', '\u{2705}'),
    ('\u{270a}', '\u{270b}'),
    ('\u{2728}', '\u{2728}'),
    ('\u{274c}', '\u{274c}'),
    ('\u{274e}', '\u{274e}'),
    ('\u{2753}', '\u{2755}'),
    ('\u{2757}', '\u{2757}'),
    ('\u{2795}', '\u{2797}'),
    ('\u{27b0}', '\u{27b0}'),
    ('\u{27bf}', '\u{27bf}'),
    ('\u{2b1b}', '\u{2b1c}'),
    ('\u{2b50}', '\u{2b50}'),
    ('\u{2b55}', '\u{2b55}'),
    ('\u{1f004}', '\u{1f004}'),
    ('\u{1f0cf}', '\u{1f0cf}'),
    ('\u{1f18e}', '\u{1f18e}'),
    ('\u{1f191}', '\u{1f19a}'),
    ('\u{1f1e6}', '\u{1f1ff}'),
    ('\u{1f201}', '\u{1f201}'),
    ('\u{1f21a}', '\u{1f21a}'),
    ('\u{1f22f}', '\u{1f22f}'),
    ('\u{1f232}', '\u{1f236}'),
    ('\u{1f238}', '\u{1f23a}'),
    ('\u{1f250}', '\u{1f251}'),
    ('\u{1f300}', '\u{1f320}'),
    ('\u{1f32d}', '\u{1f335}'),
    ('\u{1f337}', '\u{1f37c}'),
    ('\u{1f37e}', '\u{1f393}'),
    ('\u{1f3a0}', '\u{1f3ca}'),
    ('\u{1f3cf}', '\u{1f3d3}'),
    ('\u{1f3e0}', '\u{1f3f0}'),
    ('\u{1f3f4}', '\u{1f3f4}'),
    ('\u{1f3f8}', '\u{1f43e}'),
    ('\u{1f440}', '\u{1f440}'),
    ('\u{1f442}', '\u{1f4fc}'),
    ('\u{1f4ff}', '\u{1f53d}'),
    ('\u{1f54b}', '\u{1f54e}'),
    ('\u{1f550}', '\u{1f567}'),
    ('\u{1f57a}', '\u{1f57a}'),
    ('\u{1f595}', '\u{1f596}'),
    ('\u{1f5a4}', '\u{1f5a4}'),
    ('\u{1f5fb}', '\u{1f64f}'),
    ('\u{1f680}', '\u{1f6c5}'),
    ('\u{1f6cc}', '\u{1f6cc}'),
    ('\u{1f6d0}', '\u{1f6d2}'),
    ('\u{1f6d5}', '\u{1f6d8}'),
    ('\u{1f6dc}', '\u{1f6df}'),
    ('\u{1f6eb}', '\u{1f6ec}'),
    ('\u{1f6f4}', '\u{1f6fc}'),
    ('\u{1f7e0}', '\u{1f7eb}'),
    ('\u{1f7f0}', '\u{1f7f0}'),
    ('\u{1f90c}', '\u{1f93a}'),
    ('\u{1f93c}', '\u{1f945}'),
    ('\u{1f947}', '\u{1f9ff}'),
    ('\u{1fa70}', '\u{1fa7c}'),
    ('\u{1fa80}', '\u{1fa8a}'),
    ('\u{1fa8e}', '\u{1fac6}'),
    ('\u{1fac8}', '\u{1fac8}'),
    ('\u{1facd}', '\u{1fadc}'),
    ('\u{1fadf}', '\u{1faea}'),
    ('\u{1faef}', '\u{1faf8}'),
];

pub fn is_emoji(cluster: &str) -> bool {
    if cluster.is_ascii() {
        return false;
    }
    let mut chars = cluster.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if cluster.contains(TEXT_PRESENTATION) {
        return false;
    }
    if cluster.contains(EMOJI_PRESENTATION)
        || cluster.contains(KEYCAP)
        || chars.any(|ch| SKIN_TONES.contains(&ch))
    {
        return true;
    }
    PRESENTED_AS_EMOJI
        .binary_search_by(|&(start, end)| {
            if end < first {
                std::cmp::Ordering::Less
            } else if start > first {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::{PRESENTED_AS_EMOJI, is_emoji};

    // Exercises the choice between the emoji font and the text fonts for a
    // cluster: characters presented as emoji by default, the variation
    // selectors that ask for either presentation, keycaps, skin tones,
    // flags and sequences joined by ZWJ.
    // Simulates clusters as a terminal cell holds them.
    #[test]
    fn tells_clusters_presented_as_emoji() {
        // A grinning face and a flag are emoji by default.
        assert!(is_emoji("\u{1f600}"));
        assert!(is_emoji("\u{1f1e9}\u{1f1ea}"));
        // A heart is text by default and emoji with VS16.
        assert!(!is_emoji("\u{2764}"));
        assert!(is_emoji("\u{2764}\u{fe0f}"));
        // VS15 asks for text even for a face that is emoji by default.
        assert!(!is_emoji("\u{1f600}\u{fe0e}"));
        // A keycap is emoji with or without VS16.
        assert!(is_emoji("1\u{20e3}"));
        assert!(is_emoji("1\u{fe0f}\u{20e3}"));
        // A skin tone makes a hand that is text by default an emoji.
        assert!(!is_emoji("\u{261d}"));
        assert!(is_emoji("\u{261d}\u{1f3fd}"));
        // A family joined by ZWJ is emoji, from its first face.
        assert!(is_emoji("\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}"));
        // Letters, digits, box drawing and the empty cell are text.
        assert!(!is_emoji("a"));
        assert!(!is_emoji("1"));
        assert!(!is_emoji("\u{2500}"));
        assert!(!is_emoji(""));
    }

    // Exercises the table of the characters presented as emoji by default:
    // its ranges are sorted and apart, as the binary search needs.
    // Simulates nothing; it checks the table as written.
    #[test]
    fn keeps_the_table_sorted() {
        for pair in PRESENTED_AS_EMOJI.windows(2) {
            assert!(pair[0].0 <= pair[0].1);
            assert!(pair[0].1 < pair[1].0);
        }
    }
}
