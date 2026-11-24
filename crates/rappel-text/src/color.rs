use std::io::Cursor;

use skrifa::font::glyph::bitmap::{BitmapGlyph, Origin, Pixels};

use crate::{Bitmap, Error, Format, errors::kind::*, raster::Room};

const PNG_BYTES: usize = 16 * 1024 * 1024;
const PNG_SIDE: u32 = 2048;
pub(crate) const MAX_SIDE: u32 = 1024;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Image {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

pub(crate) fn is_color(glyph: &BitmapGlyph) -> bool {
    matches!(glyph.pixels(), Pixels::Png(_) | Pixels::Bgra(_))
}

pub(crate) fn render(
    glyph: &BitmapGlyph,
    units_per_em: u16,
    pixels: f64,
    room: Option<Room>,
) -> Result<Bitmap, Error> {
    let image = match glyph.pixels() {
        Pixels::Png(bytes) => decode_png(bytes).map_err(|error| {
            let glyph = glyph.glyph().to_u32();
            tracing::trace!(%error, glyph, "a color bitmap cannot be decoded");
            BAD_BITMAP
        })?,
        Pixels::Bgra(bgra) => from_bgra(bgra.data(), bgra.width(), bgra.height()),
        Pixels::Mask(_) => return UNSUPPORTED_BITMAP.into(),
    };
    let ppem = f64::from(glyph.ppem().max(1));
    let units = f64::from(glyph.ppem_y().max(1)) / f64::from(units_per_em.max(1));
    let strike = corner(
        glyph.origin(),
        [glyph.inner_x_bearing(), glyph.inner_y_bearing()],
        [glyph.x_bearing(), glyph.y_bearing()],
        glyph.height(),
        units,
    );
    Ok(fit(&image, strike, pixels / ppem, room))
}

fn corner(origin: Origin, inner: [i32; 2], outer: [i32; 2], height: u32, units: f64) -> Strike {
    let top = match origin {
        Origin::TopLeft => inner[1],
        Origin::BottomLeft => inner[1].saturating_add_unsigned(height),
    };
    Strike {
        left: f64::from(inner[0]) + f64::from(outer[0]) * units,
        top: f64::from(top) + f64::from(outer[1]) * units,
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Strike {
    pub(crate) left: f64,
    pub(crate) top: f64,
}

pub(crate) fn fit(image: &Image, strike: Strike, scale: f64, room: Option<Room>) -> Bitmap {
    let empty = room.is_some_and(|room| room.width == 0 || room.height == 0);
    if image.width == 0 || image.height == 0 || empty || !scale.is_finite() || scale <= 0.0 {
        return Bitmap::empty(Format::Color);
    }
    let scale = room.map_or(scale, |room| {
        scale
            .min(f64::from(room.width) / f64::from(image.width))
            .min(f64::from(room.height) / f64::from(image.height))
    });
    let size = |pixels: u32| ((f64::from(pixels) * scale).round() as u32).clamp(1, MAX_SIDE);
    let (mut width, mut height) = (size(image.width), size(image.height));
    let mut left = (strike.left * scale).round() as i64;
    let mut top = (strike.top * scale).round() as i64;
    if let Some(room) = room {
        width = width.min(room.width);
        height = height.min(room.height);
        (left, top) = within(width, height, left, top, room);
    }
    Bitmap {
        format: Format::Color,
        width,
        height,
        left: left as i32,
        top: top as i32,
        data: resample(image, width, height),
    }
}

pub(crate) fn within(width: u32, height: u32, left: i64, top: i64, room: Room) -> (i64, i64) {
    let left = left.clamp(0, i64::from(room.width.saturating_sub(width)));
    let below = i64::from(room.height) - i64::from(room.ascent);
    let lowest = i64::from(height) - below;
    let top = top.clamp(lowest, i64::from(room.ascent).max(lowest));
    (left, top)
}

pub(crate) fn decode_png(bytes: &[u8]) -> Result<Image, String> {
    let limits = png::Limits { bytes: PNG_BYTES };
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(bytes), limits);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    let (width, height) = reader.info().size();
    let size = reader
        .output_buffer_size()
        .filter(|&size| size <= PNG_BYTES);
    let Some(size) = size.filter(|_| width <= PNG_SIDE && height <= PNG_SIDE) else {
        return Err(format!(
            "an image of {width} by {height} pixels is too large"
        ));
    };
    let mut buffer = vec![0; size];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|error| error.to_string())?;
    let channels = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err("a palette was left".to_owned()),
    };
    let (width, height) = (info.width, info.height);
    let mut data = Vec::with_capacity(width as usize * height as usize * 4);
    for row in buffer.chunks_exact(info.line_size).take(height as usize) {
        let row = row.get(..width as usize * channels).unwrap_or_default();
        for pixel in row.chunks_exact(channels) {
            let [r, g, b, a] = match *pixel {
                [gray] => [gray, gray, gray, u8::MAX],
                [gray, alpha] => [gray, gray, gray, alpha],
                [r, g, b] => [r, g, b, u8::MAX],
                [r, g, b, a] => [r, g, b, a],
                _ => [0; 4],
            };
            data.extend([r, g, b].map(|c| premultiply(c, a)));
            data.push(a);
        }
    }
    if data.len() != width as usize * height as usize * 4 {
        return Err("the rows are shorter than the image".to_owned());
    }
    Ok(Image {
        width,
        height,
        data,
    })
}

pub(crate) fn from_bgra(bytes: &[u8], width: u32, height: u32) -> Image {
    let mut data = bytes.to_vec();
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Image {
        width,
        height,
        data,
    }
}

fn premultiply(channel: u8, alpha: u8) -> u8 {
    ((u32::from(channel) * u32::from(alpha) + 127) / 255) as u8
}

fn resample(image: &Image, width: u32, height: u32) -> Vec<u8> {
    let step_x = f64::from(image.width) / f64::from(width);
    let step_y = f64::from(image.height) / f64::from(height);
    let mut data = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        let (top, bottom) = (f64::from(y) * step_y, f64::from(y + 1) * step_y);
        for x in 0..width {
            let (left, right) = (f64::from(x) * step_x, f64::from(x + 1) * step_x);
            let mut sum = [0.0; 4];
            let mut area = 0.0;
            for row in top.floor() as u32..(bottom.ceil() as u32).min(image.height) {
                let cover_y = bottom.min(f64::from(row + 1)) - top.max(f64::from(row));
                for col in left.floor() as u32..(right.ceil() as u32).min(image.width) {
                    let cover_x = right.min(f64::from(col + 1)) - left.max(f64::from(col));
                    let weight = cover_x * cover_y;
                    let at = (row as usize * image.width as usize + col as usize) * 4;
                    for (total, &value) in sum.iter_mut().zip(&image.data[at..at + 4]) {
                        *total += f64::from(value) * weight;
                    }
                    area += weight;
                }
            }
            data.extend(sum.map(|total| {
                if area > 0.0 {
                    (total / area).round().clamp(0.0, 255.0) as u8
                } else {
                    0
                }
            }));
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use skrifa::font::glyph::bitmap::Origin;

    use super::{Image, Strike, corner, decode_png, fit, from_bgra};
    use crate::{Format, raster::Room};

    fn image(width: u32, height: u32, pixel: [u8; 4]) -> Image {
        Image {
            width,
            height,
            data: pixel.repeat(width as usize * height as usize),
        }
    }

    fn png(width: u32, height: u32, color: png::ColorType, data: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(data).unwrap();
        writer.finish().unwrap();
        bytes
    }

    fn crc(bytes: &[u8]) -> u32 {
        let mut crc = !0u32;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut chunk = (data.len() as u32).to_be_bytes().to_vec();
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        chunk.extend_from_slice(&body);
        chunk.extend_from_slice(&crc(&body).to_be_bytes());
        chunk
    }

    // Exercises the decoding of the PNG bitmaps of a color font: color and
    // gray images, with and without alpha, come out as premultiplied RGBA,
    // and bytes that are no PNG give nothing.
    // Simulates the images that CBDT and sbix tables hold.
    #[test]
    fn decodes_png_bitmaps_into_premultiplied_rgba() {
        // A half transparent red pixel and an opaque green one.
        let rgba = png(
            2,
            1,
            png::ColorType::Rgba,
            &[255, 0, 0, 128, 0, 255, 0, 255],
        );
        let decoded = decode_png(&rgba).unwrap();
        assert_eq!((decoded.width, decoded.height), (2, 1));
        assert_eq!(decoded.data, [128, 0, 0, 128, 0, 255, 0, 255]);
        // An opaque color pixel gains full alpha.
        let rgb = png(1, 1, png::ColorType::Rgb, &[10, 20, 30]);
        assert_eq!(decode_png(&rgb).unwrap().data, [10, 20, 30, 255]);
        // A gray pixel with alpha spreads to the three channels.
        let gray = png(1, 1, png::ColorType::GrayscaleAlpha, &[200, 51]);
        assert_eq!(decode_png(&gray).unwrap().data, [40, 40, 40, 51]);
        // Bytes that are no PNG decode to nothing.
        assert!(decode_png(b"not a png").is_err());
    }

    // Exercises a PNG whose header claims a huge image: it is refused
    // before any buffer is made for it, whatever its data holds.
    // Simulates a font crafted to make rappel allocate gigabytes, with an
    // image of 30000 by 30000 pixels in RGBA and a few bytes of data.
    #[test]
    fn refuses_a_png_too_large_before_reading_it() {
        // Write the signature, the header, a short data chunk and the end.
        let mut header = Vec::new();
        header.extend_from_slice(&30_000u32.to_be_bytes());
        header.extend_from_slice(&30_000u32.to_be_bytes());
        header.extend_from_slice(&[8, 6, 0, 0, 0]);
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.extend(chunk(b"IHDR", &header));
        bytes.extend(chunk(
            b"IDAT",
            &[0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
        ));
        bytes.extend(chunk(b"IEND", &[]));
        // The decoder names the size it refuses.
        let error = decode_png(&bytes).err().unwrap();
        assert!(error.contains("30000 by 30000"), "{error}");
    }

    // Exercises where the corner of a bitmap lies before it is scaled: a
    // CBDT bitmap gives its top left corner in pixels of the strike, an
    // sbix one its bottom left corner, moved by the bearings of the font
    // in font units.
    // Simulates the grinning face of Noto Color Emoji, and an sbix image
    // of 128 px placed 2 px right and 10 px below the origin of a glyph
    // whose outline starts 100 units right and 200 units below it, at
    // 0.05 px a unit.
    #[test]
    fn places_the_corner_of_cbdt_and_sbix_bitmaps() {
        // CBDT: the top left corner, 101 px above the baseline.
        let cbdt = corner(Origin::TopLeft, [0, 101], [0, 0], 128, 0.05);
        assert_eq!((cbdt.left, cbdt.top), (0.0, 101.0));
        // sbix: the bottom left corner, 10 px down, lifts by the height,
        // and the outline moves it 5 px right and 10 px down.
        let sbix = corner(Origin::BottomLeft, [2, -10], [100, -200], 128, 0.05);
        assert_eq!((sbix.left, sbix.top), (7.0, 108.0));
    }

    // Exercises the BGRA bitmaps of a color font: they are premultiplied
    // already, so only blue and red trade places.
    // Simulates an uncompressed CBDT bitmap of two pixels.
    #[test]
    fn swaps_bgra_bitmaps_into_rgba() {
        let image = from_bgra(&[1, 2, 3, 4, 5, 6, 7, 8], 2, 1);
        assert_eq!(image.data, [3, 2, 1, 4, 7, 6, 5, 8]);
    }

    // Exercises the fit of a bitmap to the text: it is scaled by the size
    // of the text over the size of its strike, at most to the room of its
    // cells, averaged over the pixels it covers, and moved inside the room.
    // Without a room it keeps that scale and its bearings.
    // Simulates an emoji of a 128 px strike, as Noto Color Emoji holds
    // them, drawn at 16 px into two cells of 10 px by 20 px.
    #[test]
    fn fits_a_bitmap_to_its_cells() {
        let room = Room {
            width: 20,
            height: 20,
            ascent: 16,
        };
        let strike = Strike {
            left: 0.0,
            top: 100.0,
        };
        // At 16 px the 128 px square shrinks to 16 px and stays on the
        // baseline where its strike puts it.
        let drawn = fit(
            &image(128, 128, [0, 0, 255, 255]),
            strike,
            16.0 / 128.0,
            Some(room),
        );
        assert_eq!(drawn.format, Format::Color);
        assert_eq!((drawn.width, drawn.height), (16, 16));
        assert_eq!((drawn.left, drawn.top), (0, 13));
        assert_eq!(drawn.data.len(), 16 * 16 * 4);
        assert!(
            drawn
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [0, 0, 255, 255])
        );
        // At 32 px it would pass its cells, so it shrinks to the room, and
        // its top moves down to the top of the cells.
        let drawn = fit(
            &image(128, 128, [0, 0, 255, 255]),
            strike,
            32.0 / 128.0,
            Some(room),
        );
        assert_eq!((drawn.width, drawn.height), (20, 20));
        assert_eq!((drawn.left, drawn.top), (0, 16));
        // A bearing that would push it past the right edge is cut back.
        let right = Strike {
            left: 64.0,
            top: 100.0,
        };
        let drawn = fit(
            &image(128, 128, [0, 0, 255, 255]),
            right,
            16.0 / 128.0,
            Some(room),
        );
        assert_eq!(drawn.left, 4);
        // Two columns, one transparent and one opaque, average into half
        // coverage when they shrink into one pixel.
        let mut halves = image(2, 1, [0, 0, 0, 0]);
        halves.data[4..].copy_from_slice(&[200, 100, 0, 255]);
        let flat = Room {
            width: 1,
            height: 1,
            ascent: 1,
        };
        let drawn = fit(&halves, strike, 1.0, Some(flat));
        assert_eq!(drawn.data, [100, 50, 0, 128]);
        // No room draws nothing.
        let none = Room {
            width: 0,
            height: 20,
            ascent: 16,
        };
        assert_eq!(fit(&halves, strike, 1.0, Some(none)).width, 0);
        // Without a room the bitmap keeps its scale and its bearings.
        let drawn = fit(
            &image(128, 128, [0, 0, 255, 255]),
            right,
            32.0 / 128.0,
            None,
        );
        assert_eq!((drawn.width, drawn.height), (32, 32));
        assert_eq!((drawn.left, drawn.top), (16, 25));
    }
}
