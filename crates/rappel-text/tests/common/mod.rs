#![allow(dead_code)]

use std::path::{Path, PathBuf};

use rappel_text::{
    Antialias, Discovery, Face, FontQuery, Format, HintStyle, LcdFilter, Rasterizer, RenderOptions,
    Shaper, Slant, Weight,
};

pub const ADWAITA_MONO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/fixtures/fonts/AdwaitaMono-Regular.ttf"
);

pub const DPI: f64 = 96.0;

pub fn adwaita_mono() -> Face {
    Face::load(Path::new(ADWAITA_MONO), 0).unwrap()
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
    }
}

pub fn system_face(family: &str, points: f64) -> Option<Face> {
    let Ok(discovery) = Discovery::new() else {
        eprintln!("skipped: fontconfig is not available");
        return None;
    };
    let query = FontQuery {
        family: family.to_owned(),
        weight: Weight::Regular,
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
        let magic = if self.channels == 1 { "P5" } else { "P6" };
        let mut out = format!("{magic}\n{} {}\n255\n", self.width, self.height).into_bytes();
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
