#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    Regular,
    Bold,
    Italic,
}

pub const FULL_BLOCK: char = '\u{2588}';

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    pub columns: usize,
    pub rows: Vec<Vec<(char, Style)>>,
}

impl Sample {
    pub fn parse(text: &str) -> Sample {
        let rows: Vec<Vec<(char, Style)>> = text
            .lines()
            .map(|line| {
                let (style, body) = if let Some(body) = line.strip_prefix("@b ") {
                    (Style::Bold, body)
                } else if let Some(body) = line.strip_prefix("@i ") {
                    (Style::Italic, body)
                } else {
                    (Style::Regular, line)
                };
                body.chars().map(|ch| (ch, style)).collect()
            })
            .collect();
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        Sample { columns, rows }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises reading the sample format.
    // Simulates a plain line, a bold line and an italic line, as
    // sample.sh prints them with SGR 1 and SGR 3.
    #[test]
    fn reads_styles_and_columns() {
        let sample = Sample::parse("ab\n@b cde\n@i f\n");
        // Three rows, as wide as the widest one.
        assert_eq!(sample.rows.len(), 3);
        assert_eq!(sample.columns, 3);
        // Each row carries its style, without the marker.
        assert_eq!(
            sample.rows[0],
            vec![('a', Style::Regular), ('b', Style::Regular)]
        );
        assert_eq!(sample.rows[1][0], ('c', Style::Bold));
        assert_eq!(sample.rows[2], vec![('f', Style::Italic)]);
    }

    // Exercises the bundled sample.
    // Simulates the file the maintainer prints in Guake and Ptyxis.
    #[test]
    fn bundled_sample_has_its_registration_marks() {
        let text = include_str!("../fixtures/sample.txt");
        let sample = Sample::parse(text);
        // A full block starts and ends the first and the last row.
        for row in [sample.rows.first().unwrap(), sample.rows.last().unwrap()] {
            assert_eq!(row.first().unwrap().0, FULL_BLOCK);
            assert_eq!(row.len(), sample.columns);
            assert_eq!(row.last().unwrap().0, FULL_BLOCK);
        }
    }
}
