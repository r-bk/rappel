use crate::Error;
use crate::errors::kind;

const RATIOS: [[f32; 4]; 13] = [
    [0.0000, 0.0000, 0.0000, 0.0000],
    [0.0166, -0.0807, 0.2227, -0.0751],
    [0.0350, -0.1760, 0.4325, -0.1370],
    [0.0543, -0.2821, 0.6302, -0.1876],
    [0.0739, -0.3963, 0.8167, -0.2287],
    [0.0933, -0.5161, 0.9926, -0.2616],
    [0.1121, -0.6395, 1.1588, -0.2877],
    [0.1300, -0.7649, 1.3159, -0.3080],
    [0.1469, -0.8911, 1.4644, -0.3234],
    [0.1627, -1.0170, 1.6051, -0.3347],
    [0.1773, -1.1420, 1.7385, -0.3426],
    [0.1908, -1.2652, 1.8650, -0.3476],
    [0.2031, -1.3864, 1.9851, -0.3501],
];
const SCALE: [f32; 4] = [
    65536.0 / 65025.0,
    256.0 / 255.0,
    65536.0 / 65025.0,
    256.0 / 255.0,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Correction {
    pub gamma: f32,
    pub contrast: f32,
}

impl Correction {
    pub const NONE: Correction = Correction {
        gamma: 1.0,
        contrast: 0.0,
    };

    pub(crate) fn check(self) -> Result<Self, Error> {
        if (1.0..=2.2).contains(&self.gamma) && (0.0..=f32::MAX).contains(&self.contrast) {
            return Ok(self);
        }
        tracing::warn!(
            gamma = self.gamma,
            contrast = self.contrast,
            "the text correction is out of range"
        );
        Err(kind::BAD_CORRECTION.into())
    }

    pub(crate) fn ratios(self) -> [f32; 4] {
        let at = (self.gamma - 1.0) * 10.0;
        let row = (at.floor() as usize).min(RATIOS.len() - 2);
        let fraction = at - row as f32;
        let (low, high) = (RATIOS[row], RATIOS[row + 1]);
        std::array::from_fn(|i| (low[i] + (high[i] - low[i]) * fraction) * SCALE[i])
    }
}

impl Default for Correction {
    fn default() -> Self {
        Correction::NONE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_near(actual: [f32; 4], expected: [f32; 4]) {
        for (a, e) in actual.iter().zip(expected) {
            assert!((a - e).abs() < 1e-5, "{actual:?} is not {expected:?}");
        }
    }

    // Exercises the gamma ratios at the ends of the table and at a row.
    // Simulates no correction, the largest gamma, and DirectWrite's
    // default gamma of 1.8, whose ratios Windows Terminal publishes.
    #[test]
    fn takes_gamma_ratios_from_the_table() {
        // Gamma 1.0 corrects nothing.
        assert_eq!(Correction::NONE.ratios(), [0.0; 4]);
        // Gamma 1.8 gives the ratios Windows Terminal lists for it.
        let default = Correction {
            gamma: 1.8,
            contrast: 0.0,
        };
        assert_near(
            default.ratios(),
            [0.148_054_42, -0.894_594_55, 1.475_908, -0.324_668_26],
        );
        // Gamma 2.2 takes the last row.
        let last = Correction {
            gamma: 2.2,
            contrast: 0.0,
        };
        assert_near(
            last.ratios(),
            [
                0.2031 * SCALE[0],
                -1.3864 * SCALE[1],
                1.9851 * SCALE[2],
                -0.3501 * SCALE[3],
            ],
        );
    }

    // Exercises a gamma between two rows of the table.
    // Simulates gamma 1.85, which lies halfway between 1.8 and 1.9.
    #[test]
    fn interpolates_between_rows() {
        // The ratios lie halfway between those of the two rows.
        let half = Correction {
            gamma: 1.85,
            contrast: 0.0,
        };
        let expected = std::array::from_fn(|i| (RATIOS[8][i] + RATIOS[9][i]) / 2.0 * SCALE[i]);
        assert_near(half.ratios(), expected);
    }

    // Exercises the range check.
    // Simulates settings a config file could hold: in range, a gamma past
    // the table, a negative contrast and values that are not numbers.
    #[test]
    fn refuses_values_out_of_range() {
        // The ends of the range are accepted.
        let edge = Correction {
            gamma: 2.2,
            contrast: 0.0,
        };
        assert!(edge.check().is_ok());
        // Anything past them is refused.
        for (gamma, contrast) in [
            (0.9, 0.0),
            (2.3, 0.0),
            (1.8, -0.5),
            (f32::NAN, 0.0),
            (1.8, f32::INFINITY),
        ] {
            let bad = Correction { gamma, contrast };
            assert_eq!(bad.check().unwrap_err().kind(), kind::BAD_CORRECTION);
        }
    }
}
