use std::fmt::Display;
use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;

use crate::errors::{Error, failed, kind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Image {
    pub fn new(width: u32, height: u32, fill: [u8; 4]) -> Self {
        Image {
            width,
            height,
            pixels: fill.repeat((width * height) as usize),
        }
    }

    pub fn get(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ]
    }

    pub fn set(&mut self, x: u32, y: u32, value: [u8; 4]) {
        let i = ((y * self.width + x) * 4) as usize;
        self.pixels[i..i + 4].copy_from_slice(&value);
    }

    pub fn crop(&self, x: u32, y: u32, width: u32, height: u32) -> Image {
        let width = width.min(self.width.saturating_sub(x));
        let height = height.min(self.height.saturating_sub(y));
        let mut out = Image::new(width, height, [0; 4]);
        for row in 0..height {
            for col in 0..width {
                out.set(col, row, self.get(x + col, y + row));
            }
        }
        out
    }

    pub fn read_png(path: &Path) -> Result<Image, Error> {
        let file = File::open(path).map_err(|error| {
            failed(
                kind::READ_FAILED,
                format_args!("cannot open {}: {error}", path.display()),
            )
        })?;
        let bad = |error: &dyn Display| {
            failed(
                kind::BAD_PNG,
                format_args!("cannot decode {}: {error}", path.display()),
            )
        };
        let mut decoder = png::Decoder::new(BufReader::new(file));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().map_err(|e| bad(&e))?;
        let size = reader
            .output_buffer_size()
            .ok_or_else(|| bad(&"the image is too large"))?;
        let mut buffer = vec![0; size];
        let info = reader.next_frame(&mut buffer).map_err(|e| bad(&e))?;
        let data = &buffer[..info.buffer_size()];
        let pixels = match info.color_type {
            png::ColorType::Rgba => data.to_vec(),
            png::ColorType::Rgb => data
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|&[r, g, b]| [r, g, b, 255])
                .collect(),
            png::ColorType::GrayscaleAlpha => data
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|&[v, a]| [v, v, v, a])
                .collect(),
            png::ColorType::Grayscale => data.iter().flat_map(|&v| [v, v, v, 255]).collect(),
            png::ColorType::Indexed => return Err(bad(&"it is still indexed after expansion")),
        };
        Ok(Image {
            width: info.width,
            height: info.height,
            pixels,
        })
    }

    pub fn write_png(&self, path: &Path) -> Result<(), Error> {
        let unwritten = |error: &dyn Display| {
            failed(
                kind::WRITE_FAILED,
                format_args!("cannot write {}: {error}", path.display()),
            )
        };
        let file = File::create(path).map_err(|e| unwritten(&e))?;
        let mut encoder = png::Encoder::new(BufWriter::new(file), self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| unwritten(&e))?;
        writer
            .write_image_data(&self.pixels)
            .map_err(|e| unwritten(&e))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises a PNG round trip and cropping.
    // Simulates writing a small image to a temporary file, reading it back
    // and cutting a corner out of it.
    #[test]
    fn writes_reads_and_crops_png() {
        // A 3x2 image with one marked pixel.
        let mut image = Image::new(3, 2, [10, 20, 30, 255]);
        image.set(2, 1, [200, 100, 50, 128]);
        // Write it and read it back unchanged.
        let path = std::env::temp_dir().join(format!("rappel-textlab-{}.png", std::process::id()));
        image.write_png(&path).unwrap();
        let back = Image::read_png(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(back, image);
        // A crop that reaches past the edge stops at it.
        let corner = image.crop(2, 1, 5, 5);
        assert_eq!((corner.width, corner.height), (1, 1));
        assert_eq!(corner.get(0, 0), [200, 100, 50, 128]);
    }
}
