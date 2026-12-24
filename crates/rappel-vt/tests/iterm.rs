mod common;

use std::io::Cursor;

use common::{base64, png, png_of};
use rappel_vt::{ImageRect, Snapshot, Terminal};
use tiff::{
    encoder::{TiffEncoder, colortype},
    tags::{CompressionMethod, PhotometricInterpretation, Tag},
};

fn file(args: &str, data: &[u8]) -> String {
    format!("\x1b]1337;File={args}:{}\x07", base64(data))
}

fn red(width: u32, height: u32) -> Vec<u8> {
    png(
        width,
        height,
        &[255, 0, 0, 255].repeat((width * height) as usize),
    )
}

fn noise(width: u32, height: u32) -> Vec<u8> {
    let mut state = 1_u32;
    let pixels: Vec<u8> = (0..width * height * 4)
        .map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 16) as u8
        })
        .collect();
    png(width, height, &pixels)
}

fn gif(width: u16, height: u16, frames: &[(u16, u16, u16, u16, u8)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let palette = [0, 0, 0, 255, 0, 0, 0, 0, 255];
    let mut encoder = gif::Encoder::new(&mut bytes, width, height, &palette).unwrap();
    for &(left, top, frame_width, frame_height, index) in frames {
        let pixels = vec![index; usize::from(frame_width) * usize::from(frame_height)];
        let mut frame = gif::Frame::from_indexed_pixels(frame_width, frame_height, pixels, None);
        (frame.left, frame.top) = (left, top);
        encoder.write_frame(&frame).unwrap();
    }
    drop(encoder);
    bytes
}

fn tiff<C: colortype::ColorType>(width: u32, height: u32, data: &[C::Inner]) -> Vec<u8>
where
    [C::Inner]: tiff::encoder::TiffValue,
{
    let mut bytes = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut bytes).unwrap();
    encoder.write_image::<C>(width, height, data).unwrap();
    bytes.into_inner()
}

fn sized_jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut jpeg = include_bytes!("fixtures/red.jpg").to_vec();
    let frame = jpeg.windows(2).position(|pair| pair == [0xff, 0xc0]);
    let at = frame.unwrap() + 5;
    jpeg[at..at + 2].copy_from_slice(&height.to_be_bytes());
    jpeg[at + 2..at + 4].copy_from_slice(&width.to_be_bytes());
    jpeg
}

fn split_tables(jpeg: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let (mut tables, mut rest) = (vec![0xff, 0xd8], vec![0xff, 0xd8]);
    let mut at = 2;
    loop {
        let marker = jpeg[at + 1];
        if marker == 0xda {
            rest.extend(&jpeg[at..]);
            tables.extend([0xff, 0xd9]);
            return (tables, rest);
        }
        let end = at + 2 + usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        match marker {
            0xdb | 0xc4 => tables.extend(&jpeg[at..end]),
            _ => rest.extend(&jpeg[at..end]),
        }
        at = end;
    }
}

struct Tiff<'a> {
    size: (u32, u32),
    samples: u16,
    compression: CompressionMethod,
    tile: Option<(u32, u32)>,
    rows: u32,
    tables: Option<&'a [u8]>,
    parts: &'a [Vec<u8>],
    copies: usize,
}

impl Tiff<'_> {
    fn bytes(&self) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        let mut encoder = TiffEncoder::new(&mut bytes).unwrap();
        let mut dir = encoder.image_directory().unwrap();
        let mut offsets = Vec::new();
        let mut lengths = Vec::new();
        for part in self.parts {
            let offset = dir.write_data(&part[..]).unwrap() as u32;
            offsets.extend(vec![offset; self.copies]);
            lengths.extend(vec![part.len() as u32; self.copies]);
        }
        dir.write_tag(Tag::ImageWidth, self.size.0).unwrap();
        dir.write_tag(Tag::ImageLength, self.size.1).unwrap();
        dir.write_tag(Tag::BitsPerSample, 8_u16).unwrap();
        dir.write_tag(Tag::SamplesPerPixel, self.samples).unwrap();
        let extra = vec![0_u16; usize::from(self.samples) - 3];
        if !extra.is_empty() {
            dir.write_tag(Tag::ExtraSamples, &extra[..]).unwrap();
        }
        dir.write_tag(Tag::Compression, self.compression).unwrap();
        dir.write_tag(
            Tag::PhotometricInterpretation,
            PhotometricInterpretation::RGB,
        )
        .unwrap();
        if let Some(tables) = self.tables {
            dir.write_tag(Tag::JPEGTables, tables).unwrap();
        }
        if let Some((width, height)) = self.tile {
            dir.write_tag(Tag::TileWidth, width).unwrap();
            dir.write_tag(Tag::TileLength, height).unwrap();
            dir.write_tag(Tag::TileOffsets, &offsets[..]).unwrap();
            dir.write_tag(Tag::TileByteCounts, &lengths[..]).unwrap();
        } else {
            dir.write_tag(Tag::RowsPerStrip, self.rows).unwrap();
            dir.write_tag(Tag::StripOffsets, &offsets[..]).unwrap();
            dir.write_tag(Tag::StripByteCounts, &lengths[..]).unwrap();
        }
        dir.finish().unwrap();
        bytes.into_inner()
    }
}

fn screen(cols: u16, rows: u16) -> Terminal {
    let mut term = Terminal::new(cols, rows);
    term.set_cell_size(10, 20);
    term
}

fn decode(term: &mut Terminal) -> usize {
    let mut pending = Vec::new();
    term.take_pending_images(&mut pending);
    let count = pending.len();
    for image in pending {
        term.put_decoded_image(image.decode());
    }
    count
}

fn snapshot(term: &mut Terminal) -> Snapshot {
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    snap
}

fn cells(term: &mut Terminal) -> Vec<ImageRect> {
    snapshot(term)
        .images()
        .iter()
        .map(|image| image.cells)
        .collect()
}

fn sources(term: &mut Terminal) -> Vec<ImageRect> {
    snapshot(term)
        .images()
        .iter()
        .map(|image| image.source)
        .collect()
}

fn pixels(term: &mut Terminal) -> Vec<Vec<u8>> {
    snapshot(term)
        .images()
        .iter()
        .map(|image| image.pixels.data().to_vec())
        .collect()
}

fn rows(term: &mut Terminal) -> Vec<String> {
    snapshot(term)
        .rows()
        .iter()
        .map(|row| {
            let mut text = String::new();
            for col in 0..row.cells().len() {
                row.push_text(col, &mut text);
            }
            text
        })
        .collect()
}

fn cursor(term: &mut Terminal) -> (u16, u16) {
    let cursor = snapshot(term).cursor();
    (cursor.row, cursor.col)
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> ImageRect {
    ImageRect {
        x,
        y,
        width,
        height,
    }
}

// Exercises a file shown inline: its image takes the cells it covers from
// the cursor on, the text in them is erased, and the cursor ends on the
// last row of the image, in the column after it.
// Simulates `imgcat` showing a PNG in the middle of a screen of text.
#[test]
fn a_file_shows_its_image_in_the_cells_it_takes() {
    let mut term = screen(8, 4);
    // Fill the screen with text and put the cursor in row 2, column 3.
    term.advance(b"abcdefgh\r\nijklmnop\r\nqrstuvwx\r\nyz012345\x1b[2;3H");
    // Show a PNG of 25 by 30 pixels, which takes 3 columns and 2 rows.
    term.advance(file("name=cmVkLnBuZw==;size=99;inline=1", &red(25, 30)).as_bytes());
    assert_eq!(decode(&mut term), 1);
    assert_eq!(cells(&mut term), [rect(2.0, 1.0, 2.5, 1.5)]);
    assert_eq!(pixels(&mut term)[0][..4], [255, 0, 0, 255]);
    // The text under the image is gone and the cursor is after it.
    assert_eq!(
        rows(&mut term),
        ["abcdefgh", "ij   nop", "qr   vwx", "yz012345"]
    );
    assert_eq!(cursor(&mut term), (2, 5));
}

// Exercises the size of an image: with both sides automatic it keeps its
// size and shrinks to fit the screen; with one side given the other keeps
// the aspect; with both it fits inside them, or fills them when the aspect
// is not preserved. Cells, pixels and percentages of the screen size a
// side, and a side that is not valid is automatic. A percentage that
// gives a whole number of cells takes exactly that many.
// Simulates `imgcat` and chafa with their size options, on a screen of 20
// by 10 cells of 10 by 20 pixels, so 200 by 200 pixels, and on one of 100
// columns.
#[test]
fn width_and_height_size_the_image() {
    // The arguments, the size of the image, and the cells it is drawn over.
    let cases = [
        ("", (40, 20), (4.0, 1.0)),
        ("width=2", (40, 20), (2.0, 0.5)),
        ("width=50%", (40, 20), (10.0, 2.5)),
        ("width=200%", (40, 20), (20.0, 5.0)),
        ("height=40px", (40, 20), (8.0, 2.0)),
        ("width=3;height=3", (40, 20), (3.0, 0.75)),
        (
            "width=3;height=3;preserveAspectRatio=0",
            (40, 20),
            (3.0, 3.0),
        ),
        ("width=auto;height=2x", (40, 20), (4.0, 1.0)),
        ("", (400, 100), (20.0, 2.5)),
        ("", (100, 800), (2.5, 10.0)),
    ];
    for (args, (width, height), (cols, rows)) in cases {
        // Show the image with the arguments.
        let mut term = screen(20, 10);
        term.advance(file(&format!("inline=1;{args}"), &red(width, height)).as_bytes());
        decode(&mut term);
        assert_eq!(cells(&mut term), [rect(0.0, 0.0, cols, rows)], "{args}");
    }
    // 7% of 100 columns is 7 columns, so the cursor ends right after them.
    let mut term = screen(100, 10);
    term.advance(file("inline=1;width=7%", &red(40, 20)).as_bytes());
    decode(&mut term);
    assert_eq!(cells(&mut term), [rect(0.0, 0.0, 7.0, 1.75)]);
    assert_eq!(cursor(&mut term), (1, 7));
}

// Exercises where the cursor ends: in the last column with a pending wrap
// when the image reaches the right edge, so that text goes on in the next
// row, or stays in that column without autowrap; in place with
// doNotMoveCursor; and on the last row after a scroll when the image
// passes the bottom of the screen.
// Simulates chafa, which prints a newline after each image, and a program
// that shows an image at the bottom of the screen.
#[test]
fn the_cursor_ends_after_the_image() {
    // An image of 3 columns that ends at the right edge, then a letter.
    let mut term = screen(8, 4);
    term.advance(format!("\x1b[1;6H{}", file("inline=1", &red(30, 20))).as_bytes());
    assert_eq!(cursor(&mut term), (0, 7));
    term.advance(b"x");
    assert_eq!(rows(&mut term)[1], "x       ");
    // The same without autowrap.
    let mut term = screen(8, 4);
    term.advance(format!("\x1b[?7l\x1b[1;6H{}x", file("inline=1", &red(30, 20))).as_bytes());
    assert_eq!(rows(&mut term)[..2], ["       x", "        "]);
    // An image that leaves the cursor where it was.
    let mut term = screen(8, 4);
    let image = file("inline=1;doNotMoveCursor=1", &red(30, 40));
    term.advance(format!("\x1b[2;2H{image}").as_bytes());
    assert_eq!(cursor(&mut term), (1, 1));
    // An image of 3 rows on the last row scrolls the screen up by 2.
    let mut term = screen(8, 4);
    term.advance(format!("top\x1b[4;1H{}", file("inline=1", &red(10, 60))).as_bytes());
    decode(&mut term);
    assert_eq!(cursor(&mut term), (3, 1));
    assert_eq!(cells(&mut term), [rect(0.0, 1.0, 1.0, 3.0)]);
    assert_eq!(rows(&mut term)[0], "        ");
}

// Exercises a file in parts: the parts form one base64 string, cut
// anywhere, and FileEnd shows it. A part cut by CAN drops the file, as
// does RIS, a new MultipartFile drops an unfinished one, and a part with
// no file before it does nothing.
// Simulates iTerm2's `imgcat` on tmux, which sends a file in parts, and
// programs interrupted while they send one.
#[test]
fn a_file_in_parts_shows_at_its_end() {
    let data = base64(&red(20, 20));
    let (first, rest) = data.split_at(5);
    let (second, third) = rest.split_at(7);
    let start = "\x1b]1337;MultipartFile=inline=1\x07";
    let part = |part: &str| format!("\x1b]1337;FilePart={part}\x07");
    let parts = format!("{}{}{}", part(first), part(second), part(third));
    let end = "\x1b]1337;FileEnd\x07";
    // The whole file in three parts.
    let mut term = screen(8, 4);
    term.advance(format!("{start}{parts}{end}").as_bytes());
    assert_eq!(decode(&mut term), 1);
    assert_eq!(cells(&mut term), [rect(0.0, 0.0, 2.0, 1.0)]);
    // A new file in parts after the first part of another.
    let mut term = screen(8, 4);
    term.advance(format!("{start}{}{start}{parts}{end}", part(first)).as_bytes());
    assert_eq!(decode(&mut term), 1);
    // The files that show nothing.
    let cut = format!(
        "{start}{}\x1b]1337;FilePart=\x18{}{}{end}",
        part(first),
        part(second),
        part(third)
    );
    let reset = format!(
        "{start}{}\x1bc{}{}{end}",
        part(first),
        part(second),
        part(third)
    );
    for input in [cut, reset, format!("{parts}{end}")] {
        let mut term = screen(8, 4);
        term.advance(input.as_bytes());
        assert_eq!(decode(&mut term), 0);
        assert_eq!(cursor(&mut term), (0, 0));
    }
}

// Exercises a file of more than 64 KiB, the limit of an OSC string: it
// still shows, whole or read in small pieces, and CAN drops it.
// Simulates chafa sending a large image without parts, through a PTY that
// delivers it in reads of 1000 bytes.
#[test]
fn a_file_past_64_kib_shows() {
    let image = file("inline=1", &noise(160, 160));
    assert!(image.len() > 64 << 10);
    // The file in one read, then in reads of 1000 bytes.
    for size in [image.len(), 1000] {
        let mut term = screen(20, 10);
        for piece in image.as_bytes().chunks(size) {
            term.advance(piece);
        }
        assert_eq!(decode(&mut term), 1);
        assert_eq!(cells(&mut term), [rect(0.0, 0.0, 16.0, 8.0)]);
    }
    // The file cut by CAN.
    let mut term = screen(20, 10);
    term.advance(image.replace('\x07', "\x18").as_bytes());
    assert_eq!(decode(&mut term), 0);
}

// Exercises the files that show nothing: not inline, not base64, not an
// image, wider than 10000 pixels, of no size, without the colon before
// the data, or on a terminal that does not know the size of a cell. The
// cursor and the text stay.
// Simulates downloads, which rappel does not support, and broken files.
#[test]
fn files_that_show_nothing_leave_the_screen() {
    let wide = png_of(png::ColorType::Grayscale, 10_001, 1, &[0; 10_001]);
    let inputs = [
        file("inline=0", &red(10, 10)),
        file("name=YQ==", &red(10, 10)),
        file("inline=yes", &red(10, 10)),
        "\x1b]1337;File=inline=1:@@@@\x07".to_owned(),
        file("inline=1", b"not an image"),
        file("inline=1", &wide),
        file("inline=1;width=0", &red(10, 10)),
        format!("\x1b]1337;File=inline=1{}\x07", base64(&red(10, 10))),
    ];
    for input in inputs {
        // Fill the first row and show the file there.
        let mut term = screen(8, 4);
        term.advance(format!("abcdefgh\x1b[H{input}").as_bytes());
        assert_eq!(decode(&mut term), 0, "{input}");
        assert_eq!(cursor(&mut term), (0, 0));
        assert_eq!(rows(&mut term)[0], "abcdefgh");
    }
    // A terminal that does not know the size of its cells.
    let mut term = Terminal::new(8, 4);
    term.advance(file("inline=1", &red(10, 10)).as_bytes());
    assert_eq!(decode(&mut term), 0);
}

// Exercises the formats besides PNG: a JPEG, the first frame of a GIF over
// a transparent screen, cut to the screen where it passes it, and TIFF in
// RGB, gray of 16 bits and RGBA, which decode to premultiplied RGBA; a
// CMYK TIFF does not decode and is dropped.
// Simulates chafa and `imgcat` with photos, animations and scans. The JPEG
// is a red rectangle of 16 by 8 pixels, made with ImageMagick:
// `magick -size 16x8 xc:#ff0000 -strip -quality 100 red.jpg`.
#[test]
fn jpeg_gif_and_tiff_decode() {
    let show = |data: &[u8]| {
        let mut term = screen(20, 10);
        term.advance(file("inline=1", data).as_bytes());
        decode(&mut term);
        let shown = cells(&mut term);
        (shown, pixels(&mut term))
    };
    // A JPEG of 16 by 8 pixels, red within the loss of the format.
    let (shown, jpeg) = show(include_bytes!("fixtures/red.jpg"));
    assert_eq!(shown, [rect(0.0, 0.0, 1.6, 0.4)]);
    assert_eq!(jpeg[0].len(), 16 * 8 * 4);
    assert!(
        jpeg[0]
            .chunks(4)
            .all(|pixel| { pixel[0] > 240 && pixel[1] < 16 && pixel[2] < 16 && pixel[3] == 255 })
    );
    // A GIF of 3 by 2 pixels: a red frame on the second row, then a blue
    // one over all of it.
    let (shown, frame) = show(&gif(3, 2, &[(1, 1, 2, 1, 1), (0, 0, 3, 2, 2)]));
    assert_eq!(shown, [rect(0.0, 0.0, 0.3, 0.1)]);
    let red = [255, 0, 0, 255];
    assert_eq!(
        frame[0],
        [[0; 4], [0; 4], [0; 4], [0; 4], red, red].concat()
    );
    // A red frame that passes the screen of the GIF to the right and below
    // shows its part on it, and one that starts right of it shows nothing.
    let (_, past) = show(&gif(3, 2, &[(1, 1, 4, 3, 1)]));
    assert_eq!(past[0], [[0; 4], [0; 4], [0; 4], [0; 4], red, red].concat());
    let (_, off) = show(&gif(3, 2, &[(4, 0, 1, 1, 1)]));
    assert_eq!(off[0], [0; 24]);
    // TIFF in RGB, 16-bit gray and RGBA.
    let (_, rgb) = show(&tiff::<colortype::RGB8>(2, 1, &[255, 0, 0, 0, 0, 255]));
    assert_eq!(rgb[0], [255, 0, 0, 255, 0, 0, 255, 255]);
    let (_, gray) = show(&tiff::<colortype::Gray16>(1, 1, &[0x8000]));
    assert_eq!(gray[0], [128, 128, 128, 255]);
    let (_, rgba) = show(&tiff::<colortype::RGBA8>(1, 1, &[255, 0, 0, 128]));
    assert_eq!(rgba[0], [128, 0, 0, 128]);
    // A CMYK TIFF takes its cells but does not decode.
    let (shown, _) = show(&tiff::<colortype::CMYK8>(1, 1, &[0, 255, 255, 0]));
    assert!(shown.is_empty());
}

const STRIP: Tiff = Tiff {
    size: (16, 8),
    samples: 3,
    compression: CompressionMethod::ModernJPEG,
    tile: None,
    rows: 8,
    tables: None,
    parts: &[],
    copies: 1,
};

fn shows(tiff: &Tiff) -> bool {
    let mut term = screen(20, 10);
    term.advance(file("inline=1", &tiff.bytes()).as_bytes());
    // The TIFF is taken for an image of the size that it claims.
    assert_eq!(decode(&mut term), 1);
    !cells(&mut term).is_empty()
}

// Exercises the sizes of the JPEGs in a TIFF: they show when each fits its
// strip or tile, and the image is dropped before any of them decodes when
// one is larger, when one passes the quota, or when all of them together
// pass four times the quota or hold more data than it.
// Simulates a scan in one strip, in tiles and with its tables apart, then a
// crafted file that claims a small image while the JPEGs in it claim up to
// hundreds of MiB of pixels, or whose tiles all point at one long JPEG.
#[test]
fn a_tiff_shows_only_jpegs_that_fit_it() {
    // One strip with a JPEG of its size.
    let jpeg = [sized_jpeg(16, 8)];
    let strip = Tiff {
        parts: &jpeg,
        ..STRIP
    };
    assert!(shows(&strip));
    // The last strip of an image, whose JPEG holds the rows of a whole one.
    assert!(shows(&Tiff {
        size: (16, 12),
        copies: 2,
        ..strip
    }));
    // A tile that passes the edges of the image.
    assert!(shows(&Tiff {
        size: (10, 5),
        tile: Some((16, 8)),
        ..strip
    }));
    // A strip whose JPEG takes its tables from the TIFF.
    let (tables, rest) = split_tables(&jpeg[0]);
    assert!(shows(&Tiff {
        tables: Some(&tables),
        parts: &[rest],
        ..strip
    }));
    // A JPEG wider than its strip, a higher one, and one without a height.
    for (width, height) in [(32, 8), (16, 16), (16, 0)] {
        assert!(!shows(&Tiff {
            parts: &[sized_jpeg(width, height)],
            ..strip
        }));
    }
    // A higher one that takes its tables from the TIFF.
    let (tables, rest) = split_tables(&sized_jpeg(16, 16));
    assert!(!shows(&Tiff {
        tables: Some(&tables),
        parts: &[rest],
        ..strip
    }));
    // The second of two strips with a JPEG that is too high.
    assert!(!shows(&Tiff {
        size: (16, 16),
        parts: &[sized_jpeg(16, 8), sized_jpeg(16, 16)],
        ..strip
    }));
    // A JPEG that fits its tile, but passes the quota.
    assert!(!shows(&Tiff {
        tile: Some((8192, 8192)),
        parts: &[sized_jpeg(8192, 8192)],
        ..strip
    }));
    // Nine tiles of 61 MiB each, which pass four times the quota together.
    assert!(!shows(&Tiff {
        size: (9000, 1),
        tile: Some((1000, 16_000)),
        parts: &[sized_jpeg(1000, 16_000)],
        copies: 9,
        ..strip
    }));
    // 200 tiles that all hold the same JPEG, with 1 MiB of zeros between
    // its first marker and the next one.
    let mut long = jpeg[0].clone();
    long.splice(2..2, vec![0; 1 << 20]);
    assert!(!shows(&Tiff {
        size: (3200, 8),
        tile: Some((16, 8)),
        parts: &[long],
        copies: 200,
        ..strip
    }));
}

// Exercises the limits on a row of a tile, which hold for every
// compression: a tile of 10000 pixels a row and a pixel of 16 samples show,
// and a TIFF that passes either is dropped.
// Simulates an image with many bands, then a crafted file whose rows take
// more memory than there is, which would end rappel.
#[test]
fn a_tiff_shows_only_tiles_of_a_bounded_row() {
    let raw = |width: u32, samples: u16| {
        shows(&Tiff {
            size: (16, 1),
            samples,
            compression: CompressionMethod::None,
            tile: Some((width, 1)),
            parts: &[vec![255; width as usize * usize::from(samples)]],
            ..STRIP
        })
    };
    // The widest tile and the most samples that show.
    assert!(raw(10_000, 3));
    assert!(raw(16, 16));
    // One pixel and one sample more.
    assert!(!raw(10_001, 3));
    assert!(!raw(16, 17));
    // A row of 256 TiB in a file of 131 KB.
    assert!(!shows(&Tiff {
        size: (16, 16),
        samples: u16::MAX,
        tile: Some((u32::MAX - 15, 16)),
        parts: &[sized_jpeg(16, 8)],
        ..STRIP
    }));
}

// Exercises the deletes of kitty's protocol: none of them reaches an
// image of iTerm2, not even by a range of ids from 0, while ED 2 clears
// it.
// Simulates a program of kitty's protocol that clears its own images on a
// screen where another showed a file.
#[test]
fn kitty_deletes_leave_iterm2_images() {
    let mut term = screen(8, 4);
    term.advance(file("inline=1", &red(10, 20)).as_bytes());
    decode(&mut term);
    // Delete what is on the screen, the ids 0 to 9, and what is in the
    // first cell.
    term.advance(b"\x1b_Ga=d,d=A\x1b\\\x1b_Ga=d,d=R,x=0,y=9\x1b\\\x1b_Ga=d,d=P,x=1,y=1\x1b\\");
    assert_eq!(cells(&mut term).len(), 1);
    // ED 2 clears it.
    term.advance(b"\x1b[2J");
    assert!(cells(&mut term).is_empty());
}

// Exercises the memory of an image that no cell shows any more: it is
// freed, with the data that waits to decode, when it scrolls off a screen
// without scrollback, or when ED 3 clears the scrollback that holds it.
// Simulates a full-screen program that scrolls an image away, and `clear`
// after an image went up into the scrollback.
#[test]
fn an_image_that_no_cell_shows_is_freed() {
    // An image on the alternate screen, then a scroll by its whole height.
    let mut term = screen(8, 4);
    term.advance(format!("\x1b[?1049h{}\x1b[4S", file("inline=1", &red(10, 40))).as_bytes());
    assert_eq!(decode(&mut term), 0);
    // An image scrolled into the scrollback, then ED 3.
    let mut term = screen(8, 4);
    term.advance(format!("{}\r\n\n\n\n\x1b[3J", file("inline=1", &red(10, 20))).as_bytes());
    assert_eq!(decode(&mut term), 0);
    // The same without ED 3 keeps it.
    let mut term = screen(8, 4);
    term.advance(format!("{}\r\n\n\n\n", file("inline=1", &red(10, 20))).as_bytes());
    assert_eq!(decode(&mut term), 1);
}

// Exercises text over an image of iTerm2: the part under the cells it
// writes goes, and the rest stays in pieces above, left, right and below,
// each showing its own part of the image.
// Simulates a shell that prints over an image that `imgcat` showed.
#[test]
fn text_removes_the_part_of_an_image_under_it() {
    // Show an image of 4 columns and 3 rows, then write two letters in
    // the middle of its second row.
    let mut term = screen(8, 4);
    term.advance(file("inline=1", &red(40, 60)).as_bytes());
    decode(&mut term);
    term.advance(b"\x1b[2;2Hab");
    assert_eq!(
        cells(&mut term),
        [
            rect(0.0, 0.0, 4.0, 1.0),
            rect(0.0, 1.0, 1.0, 1.0),
            rect(3.0, 1.0, 1.0, 1.0),
            rect(0.0, 2.0, 4.0, 1.0),
        ]
    );
    assert_eq!(
        sources(&mut term),
        [
            rect(0.0, 0.0, 40.0, 20.0),
            rect(0.0, 20.0, 10.0, 20.0),
            rect(30.0, 20.0, 10.0, 20.0),
            rect(0.0, 40.0, 40.0, 20.0),
        ]
    );
}

// Exercises the erases and edits over an image of iTerm2: each removes the
// part in the cells it changes, ICH, DCH and insert mode up to the end of
// the row, since they move its cells.
// Simulates a shell that edits its command line over an image, and a
// full-screen program that clears parts of the screen.
#[test]
fn erases_and_edits_remove_the_part_under_them() {
    let above = rect(0.0, 0.0, 4.0, 1.0);
    let left = rect(0.0, 1.0, 1.0, 1.0);
    let below = rect(0.0, 2.0, 4.0, 1.0);
    // Each sequence, sent at row 2 and column 2, and the pieces left.
    let cases = [
        ("\x1b[K", vec![above, left, below]),
        ("\x1b[1K", vec![above, rect(2.0, 1.0, 2.0, 1.0), below]),
        ("\x1b[2K", vec![above, below]),
        (
            "\x1b[2X",
            vec![above, left, rect(3.0, 1.0, 1.0, 1.0), below],
        ),
        ("\x1b[@", vec![above, left, below]),
        ("\x1b[P", vec![above, left, below]),
        ("\x1b[4hx", vec![above, left, below]),
        ("\x1b[J", vec![above, left]),
        ("\x1b[1J", vec![rect(2.0, 1.0, 2.0, 1.0), below]),
        ("\x1b#8", vec![]),
    ];
    for (sequence, pieces) in cases {
        // Show an image of 4 columns and 3 rows, then send the sequence.
        let mut term = screen(8, 4);
        term.advance(file("inline=1", &red(40, 60)).as_bytes());
        decode(&mut term);
        term.advance(format!("\x1b[2;2H{sequence}").as_bytes());
        assert_eq!(cells(&mut term), pieces, "{sequence:?}");
    }
}

// Exercises an image of iTerm2 over another: the new one takes the cells
// of the old one, which keeps the rest, while an image of kitty under text
// stays whole.
// Simulates chafa drawing images over each other, and a program of kitty's
// protocol whose image text covers.
#[test]
fn a_new_image_removes_the_part_of_an_old_one_under_it() {
    // An image of 4 columns and 3 rows, then one of 2 columns and 1 row
    // at row 2 and column 3.
    let mut term = screen(8, 4);
    term.advance(file("inline=1", &red(40, 60)).as_bytes());
    term.advance(format!("\x1b[2;3H{}", file("inline=1", &red(20, 20))).as_bytes());
    decode(&mut term);
    assert_eq!(
        cells(&mut term),
        [
            rect(0.0, 0.0, 4.0, 1.0),
            rect(0.0, 1.0, 2.0, 1.0),
            rect(0.0, 2.0, 4.0, 1.0),
            rect(2.0, 1.0, 2.0, 1.0),
        ]
    );
    // An image of kitty's protocol, then text over it.
    let mut term = screen(8, 4);
    let kitty = format!("\x1b_Ga=T,f=100;{}\x1b\\", base64(&red(20, 20)));
    term.advance(format!("{kitty}\x1b[Hab").as_bytes());
    decode(&mut term);
    assert_eq!(cells(&mut term), [rect(0.0, 0.0, 2.0, 1.0)]);
}

// Exercises the scrolls that move only some lines: an image of iTerm2 is
// first cut at the margins of the region, and at the bottom margin of a
// scroll into the scrollback, so that its part outside them stays with
// the text there.
// Simulates a full-screen program that scrolls a region over an image,
// and a shell under a status line held by a bottom margin.
#[test]
fn scrolls_within_margins_cut_an_image_at_them() {
    let tall = file("inline=1", &red(10, 80));
    // An image of 4 rows from row 1 across the top margin of a region of
    // rows 2 to 5, then SU.
    let mut term = screen(8, 6);
    term.advance(format!("{tall}\x1b[2;5r\x1b[S").as_bytes());
    decode(&mut term);
    assert_eq!(
        cells(&mut term),
        [rect(0.0, 0.0, 1.0, 1.0), rect(0.0, 1.0, 1.0, 2.0)]
    );
    assert_eq!(
        sources(&mut term),
        [rect(0.0, 0.0, 10.0, 20.0), rect(0.0, 40.0, 10.0, 40.0)]
    );
    // On the alternate screen, which has no scrollback, an image of 4 rows
    // from row 1 across the bottom margin of a region of rows 1 to 3, then
    // SU.
    let mut term = screen(8, 6);
    term.advance(format!("\x1b[?1049h{tall}\x1b[1;3r\x1b[S").as_bytes());
    decode(&mut term);
    assert_eq!(
        cells(&mut term),
        [rect(0.0, 0.0, 1.0, 2.0), rect(0.0, 3.0, 1.0, 1.0)]
    );
    assert_eq!(
        sources(&mut term),
        [rect(0.0, 20.0, 10.0, 40.0), rect(0.0, 60.0, 10.0, 20.0)]
    );
    // An image of 4 rows from row 3 across a bottom margin at row 4, then
    // a line feed at the margin that scrolls into the scrollback.
    let mut term = screen(8, 6);
    term.advance(format!("\x1b[3;1H{tall}\x1b[1;4r\x1b[4;1H\n").as_bytes());
    decode(&mut term);
    assert_eq!(
        cells(&mut term),
        [rect(0.0, 1.0, 1.0, 2.0), rect(0.0, 4.0, 1.0, 2.0)]
    );
    assert_eq!(
        sources(&mut term),
        [rect(0.0, 0.0, 10.0, 40.0), rect(0.0, 40.0, 10.0, 40.0)]
    );
}

// Exercises ED 2 and ED 3 over an image of iTerm2 that spans the
// scrollback and the screen: each removes its part where it acts and
// keeps the other.
// Simulates `clear` after an image scrolled half off the screen.
#[test]
fn ed_2_and_ed_3_keep_the_part_outside_them() {
    // An image of 4 rows from row 2, then two line feeds that scroll its
    // first two rows into the scrollback.
    let tall = format!("\x1b[2;1H{}\n\n", file("inline=1", &red(10, 80)));
    // ED 3 keeps the part on the screen.
    let mut term = screen(8, 4);
    term.advance(format!("{tall}\x1b[3J").as_bytes());
    decode(&mut term);
    assert_eq!(cells(&mut term), [rect(0.0, 0.0, 1.0, 2.0)]);
    assert_eq!(sources(&mut term), [rect(0.0, 40.0, 10.0, 40.0)]);
    // ED 2 keeps the part in the scrollback, which the view shows.
    let mut term = screen(8, 4);
    term.advance(format!("{tall}\x1b[2J").as_bytes());
    decode(&mut term);
    assert!(cells(&mut term).is_empty());
    term.scroll_view_up(3);
    assert_eq!(cells(&mut term), [rect(0.0, 1.0, 1.0, 2.0)]);
    assert_eq!(sources(&mut term), [rect(0.0, 0.0, 10.0, 40.0)]);
}
