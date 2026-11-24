#![allow(dead_code)]

use std::path::{Path, PathBuf};

use rappel_text::{
    Antialias, Discovery, Face, FontQuery, Format, HintStyle, LcdFilter, Rasterizer, RenderOptions,
    Shaper, Slant, SubpixelOrder, Weight,
};

pub const ADWAITA_MONO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/fixtures/fonts/AdwaitaMono-Regular.ttf"
);

pub const DPI: f64 = 96.0;

pub const NOTO_COLOR_EMOJI: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/fixtures/fonts/NotoColorEmoji-Subset.ttf"
);

pub const NOTO_COLRV1: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/fixtures/fonts/Noto-COLRv1-Subset.ttf"
);

pub const NOTO_COLRV0: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/fixtures/fonts/Noto-COLRv0-Subset.ttf"
);

pub fn adwaita_mono() -> Face {
    Face::load(Path::new(ADWAITA_MONO), 0).unwrap()
}

pub fn noto_color_emoji() -> Face {
    Face::load(Path::new(NOTO_COLOR_EMOJI), 0).unwrap()
}

pub fn noto_colrv1() -> Face {
    Face::load(Path::new(NOTO_COLRV1), 0).unwrap()
}

pub fn noto_colrv0() -> Face {
    Face::load(Path::new(NOTO_COLRV0), 0).unwrap()
}

pub fn pixels(points: f64, scale: f64) -> f64 {
    points * DPI / 72.0 * scale
}

pub fn options(pixels: f64, antialias: Antialias) -> RenderOptions {
    RenderOptions {
        pixels,
        antialias,
        hint_style: HintStyle::Slight,
        lcd_filter: LcdFilter::Default,
        autohint: false,
        bitmaps: true,
    }
}

pub fn system_face(family: &str, points: f64) -> Option<Face> {
    let Ok(discovery) = Discovery::new() else {
        eprintln!("skipped: fontconfig is not available");
        return None;
    };
    let query = FontQuery {
        family: family.to_owned(),
        weight: Weight::REGULAR,
        slant: Slant::Roman,
        points,
        dpi: DPI,
        hint_style: HintStyle::Slight,
    };
    let found = discovery.best(&query).unwrap();
    if found.candidate.family != family {
        eprintln!("skipped: {family} is not installed");
        return None;
    }
    Some(Face::load(&found.candidate.path, found.candidate.index).unwrap())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub width: u32,
    pub height: u32,
    pub ascent: u32,
}

pub struct Image {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub data: Vec<u8>,
}

impl Image {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = match self.channels {
            1 => format!("P5\n{} {}\n255\n", self.width, self.height),
            3 => format!("P6\n{} {}\n255\n", self.width, self.height),
            _ => format!(
                "P7\nWIDTH {}\nHEIGHT {}\nDEPTH {}\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
                self.width, self.height, self.channels
            ),
        }
        .into_bytes();
        out.extend_from_slice(&self.data);
        out
    }

    pub fn centroid_x(&self) -> f64 {
        let mut sum = 0.0;
        let mut weight = 0.0;
        for (i, &v) in self.data.iter().enumerate() {
            let x = (i / self.channels) % self.width;
            sum += x as f64 * f64::from(v);
            weight += f64::from(v);
        }
        sum / weight
    }

    pub fn ink(&self) -> u64 {
        self.data.iter().map(|&v| u64::from(v)).sum()
    }

    pub fn channel_centroid(&self, channel: usize) -> (f64, f64) {
        let (mut x_sum, mut y_sum, mut weight) = (0.0, 0.0, 0.0);
        for (i, pixel) in self.data.chunks_exact(self.channels).enumerate() {
            let v = f64::from(pixel[channel]);
            x_sum += (i % self.width) as f64 * v;
            y_sum += (i / self.width) as f64 * v;
            weight += v;
        }
        (x_sum / weight, y_sum / weight)
    }

    pub fn swapped(&self) -> Vec<u8> {
        let mut data = self.data.clone();
        for pixel in data.as_chunks_mut::<3>().0 {
            pixel.swap(0, 2);
        }
        data
    }
}

pub fn check_subpixel_orders(rasterizer: &mut dyn FnMut(SubpixelOrder) -> Image) {
    let rgb = rasterizer(SubpixelOrder::Rgb);
    let bgr = rasterizer(SubpixelOrder::Bgr);
    let vrgb = rasterizer(SubpixelOrder::Vrgb);
    let vbgr = rasterizer(SubpixelOrder::Vbgr);
    // The orders that start with blue swap the red and blue coverage of
    // those that start with red, and nothing else.
    assert_eq!(bgr.data, rgb.swapped());
    assert_eq!(vbgr.data, vrgb.swapped());
    assert_ne!(vrgb.data, rgb.data);
    // In RGB a pixel takes its red from its left third and its blue from
    // its right third, so the red coverage shows the line about two thirds
    // of a pixel right of the blue coverage. BGR turns that around.
    let (red, blue) = (rgb.channel_centroid(0), rgb.channel_centroid(2));
    assert!(red.0 - blue.0 > 0.3, "RGB red {red:?} blue {blue:?}");
    assert!(
        (red.1 - blue.1).abs() < 0.1,
        "RGB red {red:?} blue {blue:?}"
    );
    let (red, blue) = (bgr.channel_centroid(0), bgr.channel_centroid(2));
    assert!(blue.0 - red.0 > 0.3, "BGR red {red:?} blue {blue:?}");
    // In VRGB red comes from the top third and blue from the bottom one,
    // so the red coverage shows the line below the blue coverage. VBGR
    // turns that around.
    let (red, blue) = (vrgb.channel_centroid(0), vrgb.channel_centroid(2));
    assert!(red.1 - blue.1 > 0.3, "VRGB red {red:?} blue {blue:?}");
    assert!(
        (red.0 - blue.0).abs() < 0.1,
        "VRGB red {red:?} blue {blue:?}"
    );
    let (red, blue) = (vbgr.channel_centroid(0), vbgr.channel_centroid(2));
    assert!(blue.1 - red.1 > 0.3, "VBGR red {red:?} blue {blue:?}");
    // Every order draws about the ink of the others.
    let ratio = vrgb.ink() as f64 / rgb.ink() as f64;
    assert!((ratio - 1.0).abs() < 0.05, "ink ratio {ratio}");
}

pub fn sheet(
    grid: Grid,
    rasterizer: &mut dyn Rasterizer,
    text: &str,
    x_phase: u8,
    format: Format,
) -> Image {
    let face = rasterizer.face().clone();
    let channels = format.bytes_per_pixel();
    let columns = text.chars().count();
    let width = columns * grid.width as usize;
    let height = grid.height as usize;
    let mut data = vec![0u8; width * height * channels];
    let mut shaper = Shaper::default();
    for (column, ch) in text.chars().enumerate() {
        for glyph in shaper.shape(&face, &ch.to_string()).unwrap() {
            let bitmap = rasterizer.render(glyph.glyph, x_phase).unwrap();
            assert_eq!(bitmap.format, format);
            let x0 = (column * grid.width as usize) as i64 + i64::from(bitmap.left);
            let y0 = i64::from(grid.ascent) - i64::from(bitmap.top);
            for y in 0..i64::from(bitmap.height) {
                for x in 0..i64::from(bitmap.width) {
                    let (dx, dy) = (x0 + x, y0 + y);
                    if dx < 0 || dy < 0 || dx >= width as i64 || dy >= height as i64 {
                        continue;
                    }
                    for c in 0..channels {
                        let src = ((y * i64::from(bitmap.width) + x) as usize) * channels + c;
                        let dst = ((dy as usize) * width + dx as usize) * channels + c;
                        data[dst] = data[dst].max(bitmap.data[src]);
                    }
                }
            }
        }
    }
    Image {
        width,
        height,
        channels,
        data,
    }
}

pub fn check_snapshot(name: &str, image: &Image) {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "snapshots", name]
        .iter()
        .collect();
    let encoded = image.encode();
    if std::env::var_os("RAPPEL_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &encoded).unwrap();
        return;
    }
    let expected = std::fs::read(&path).unwrap_or_else(|_| {
        panic!(
            "{} is missing; run with RAPPEL_BLESS=1 to write it",
            path.display()
        )
    });
    assert!(
        expected == encoded,
        "{} differs; check the image and run with RAPPEL_BLESS=1 to accept it",
        path.display()
    );
}
