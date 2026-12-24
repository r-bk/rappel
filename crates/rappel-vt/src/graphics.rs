use std::{
    fmt::{self, Write},
    io::{Cursor, Read},
    num::NonZeroU64,
    ops::Range,
    str,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use flate2::read::ZlibDecoder;
use tiff::{
    ColorType,
    decoder::{ChunkType, Decoder as TiffDecoder, DecodingResult, Limits as TiffLimits},
    tags::{CompressionMethod, Tag},
};
use zune_jpeg::{
    JpegDecoder,
    zune_core::{colorspace::ColorSpace, options::DecoderOptions},
};

use crate::{osc::base64_into, reflow::Point};

pub(crate) const QUOTA: usize = 128 << 20;
pub(crate) const IMAGE_COST: usize = 4 << 10;
pub(crate) const PLACEMENT_COST: usize = 4 << 10;
pub(crate) const MAX_SIDE: u32 = 10_000;
const MAX_SAMPLES: u16 = 16;
const MAX_CELLS: u32 = u16::MAX as u32;
const MAX_CONTROL: usize = 1024;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const PNG_HEADER: usize = 24;

static SERIAL: AtomicU64 = AtomicU64::new(1);

const BOTH_IDS: &str = "EINVAL:an image id and an image number together";
const MEDIUM: &str = "EINVAL:only the direct transmission medium is supported";
const FORMAT: &str = "EINVAL:only the formats 24, 32 and 100 are supported";
const COMPRESSION: &str = "EINVAL:only zlib compression is supported";
const ACTION: &str = "EINVAL:the action is not supported";
const PLACEHOLDERS: &str = "EINVAL:unicode placeholders are not supported";
const RELATIVE: &str = "EINVAL:relative placements are not supported";
const BASE64: &str = "EINVAL:the payload is not base64";
const NO_SIZE: &str = "EINVAL:the width and the height are missing";
const NOT_PNG: &str = "EINVAL:the data is not a PNG image";
const TOO_WIDE: &str = "EINVAL:the image is wider or higher than 10000 pixels";
const TOO_LARGE: &str = "ENOSPC:the image is larger than the quota";
const TOO_SHORT: &str = "EINVAL:the data is shorter than the image";
const NO_DECODE: &str = "EINVAL:the image does not decode";
const MALFORMED: &str = "EINVAL:a key or its value is not valid";
const NOT_FOUND: &str = "ENOENT:no image has this id or number";
const NO_CELL: &str = "EINVAL:the size of a cell is unknown";
const EMPTY: &str = "EINVAL:the part of the image to show is empty";
const NO_ROOM: &str = "ENOSPC:the image and its placements pass the quota";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Rgb,
    Rgba,
    Png,
    Jpeg,
    Gif,
    Tiff,
}

impl Format {
    fn channels(self) -> usize {
        match self {
            Format::Rgb => 3,
            Format::Rgba | Format::Png | Format::Jpeg | Format::Gif | Format::Tiff => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Command {
    action: u8,
    quiet: u32,
    format: u32,
    medium: u8,
    width: u32,
    height: u32,
    id: u32,
    number: u32,
    placement: u32,
    compression: u8,
    more: bool,
    virtual_placement: bool,
    parent: u32,
    malformed: bool,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    offset_x: u32,
    offset_y: u32,
    cols: u32,
    rows: u32,
    stay: bool,
    z: i32,
    delete: u8,
}

impl Command {
    fn parse(control: &[u8]) -> Command {
        let mut command = Command {
            action: b't',
            format: 32,
            medium: b'd',
            delete: b'a',
            ..Command::default()
        };
        for pair in control.split(|&byte| byte == b',') {
            if pair.is_empty() {
                continue;
            }
            let [key, b'=', value @ ..] = pair else {
                command.malformed = true;
                continue;
            };
            let parsed = match key {
                b'a' => letter(value).map(|value| command.action = value),
                b'q' => number(value).map(|value| command.quiet = value),
                b'f' => number(value).map(|value| command.format = value),
                b't' => letter(value).map(|value| command.medium = value),
                b's' => number(value).map(|value| command.width = value),
                b'v' => number(value).map(|value| command.height = value),
                b'i' => number(value).map(|value| command.id = value),
                b'I' => number(value).map(|value| command.number = value),
                b'p' => number(value).map(|value| command.placement = value),
                b'o' => letter(value).map(|value| command.compression = value),
                b'm' => number(value).map(|value| command.more = value == 1),
                b'U' => number(value).map(|value| command.virtual_placement = value == 1),
                b'P' => number(value).map(|value| command.parent = value),
                b'x' => number(value).map(|value| command.x = value),
                b'y' => number(value).map(|value| command.y = value),
                b'w' => number(value).map(|value| command.w = value),
                b'h' => number(value).map(|value| command.h = value),
                b'X' => number(value).map(|value| command.offset_x = value),
                b'Y' => number(value).map(|value| command.offset_y = value),
                b'c' => number(value).map(|value| command.cols = value),
                b'r' => number(value).map(|value| command.rows = value),
                b'C' => number(value).map(|value| command.stay = value == 1),
                b'z' => signed(value).map(|value| command.z = value),
                b'd' => letter(value).map(|value| command.delete = value),
                _ => Some(()),
            };
            command.malformed |= parsed.is_none();
        }
        command
    }

    fn transmits(&self) -> bool {
        matches!(self.action, b't' | b'T' | b'q')
    }

    fn continues(&self) -> bool {
        !self.malformed && matches!(self.action, b't' | b'T') && self.medium == b'd'
    }

    fn check(&self) -> Result<(), &'static str> {
        if self.malformed {
            return Err(MALFORMED);
        }
        if self.id != 0 && self.number != 0 {
            return Err(BOTH_IDS);
        }
        if !matches!(self.action, b't' | b'T' | b'q' | b'p' | b'd') {
            return Err(ACTION);
        }
        if self.virtual_placement {
            return Err(PLACEHOLDERS);
        }
        if self.parent != 0 {
            return Err(RELATIVE);
        }
        if !self.transmits() {
            return Ok(());
        }
        if self.medium != b'd' {
            return Err(MEDIUM);
        }
        if !matches!(self.format, 24 | 32 | 100) {
            return Err(FORMAT);
        }
        if !matches!(self.compression, 0 | b'z') {
            return Err(COMPRESSION);
        }
        Ok(())
    }

    fn format(&self) -> Format {
        match self.format {
            24 => Format::Rgb,
            100 => Format::Png,
            _ => Format::Rgba,
        }
    }
}

fn letter(value: &[u8]) -> Option<u8> {
    match value {
        [byte] => Some(*byte),
        _ => None,
    }
}

fn number(value: &[u8]) -> Option<u32> {
    if !value.iter().all(u8::is_ascii_digit) {
        return None;
    }
    str::from_utf8(value).ok()?.parse().ok()
}

fn signed(value: &[u8]) -> Option<i32> {
    let (negative, digits) = match value {
        [b'-', digits @ ..] => (true, digits),
        _ => (false, value),
    };
    let magnitude = i64::from(number(digits)?);
    i32::try_from(if negative { -magnitude } else { magnitude }).ok()
}

#[derive(Clone, Copy, Debug)]
struct Reply {
    id: u32,
    number: u32,
    placement: u32,
    quiet: u32,
}

impl Reply {
    fn of(command: &Command) -> Reply {
        Reply {
            id: command.id,
            number: command.number,
            placement: command.placement,
            quiet: command.quiet,
        }
    }

    fn heard(&self) -> bool {
        (self.id != 0 || self.number != 0) && self.quiet < 2
    }

    fn send(&self, outcome: Result<(), &str>, replies: &mut String) {
        if self.id == 0 && self.number == 0 {
            return;
        }
        let message = match outcome {
            Ok(()) if self.quiet == 0 => "OK",
            Err(error) if self.quiet < 2 => error,
            _ => return,
        };
        let _ = write!(replies, "\x1b_Gi={}", self.id);
        if self.number != 0 {
            let _ = write!(replies, ",I={}", self.number);
        }
        if self.placement != 0 && self.id != 0 {
            let _ = write!(replies, ",p={}", self.placement);
        }
        let _ = write!(replies, ";{message}\x1b\\");
    }
}

pub struct Pixels {
    id: u64,
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl fmt::Debug for Pixels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pixels")
            .field("id", &self.id)
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

impl Pixels {
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }
}

pub struct PendingImage {
    serial: u64,
    format: Format,
    compressed: bool,
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl PendingImage {
    pub fn decode(self) -> DecodedImage {
        let (serial, width, height) = (self.serial, self.width, self.height);
        let result = pixels(self).map(|data| {
            Arc::new(Pixels {
                id: serial,
                width,
                height,
                data,
            })
        });
        DecodedImage { serial, result }
    }
}

pub struct DecodedImage {
    serial: u64,
    result: Result<Arc<Pixels>, &'static str>,
}

impl DecodedImage {
    pub fn pixels(&self) -> Option<&Pixels> {
        self.result.as_deref().ok()
    }
}

fn pixels(image: PendingImage) -> Result<Vec<u8>, &'static str> {
    let PendingImage {
        format,
        compressed,
        width,
        height,
        data,
        ..
    } = image;
    let area = width as usize * height as usize;
    let data = if compressed {
        let limit = match format {
            Format::Png => QUOTA,
            format => area * format.channels(),
        };
        let inflated = inflate(&data, limit).ok_or(NO_DECODE)?;
        drop(data);
        inflated
    } else {
        data
    };
    match format {
        Format::Rgb | Format::Rgba => {
            let channels = format.channels();
            if data.len() < area * channels {
                return Err(TOO_SHORT);
            }
            Ok(rgba(data, channels, area))
        }
        Format::Png => decode_png(data, width, height),
        Format::Jpeg => decode_jpeg(&data, width, height),
        Format::Gif => decode_gif(&data, width, height),
        Format::Tiff => decode_tiff(&data, width, height),
    }
}

fn inflate(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut decoder = ZlibDecoder::new(data).take(limit as u64);
    decoder.read_to_end(&mut out).ok()?;
    Some(out)
}

fn rgba(mut data: Vec<u8>, channels: usize, area: usize) -> Vec<u8> {
    data.truncate(area * channels);
    data.resize(area * 4, 0);
    for at in (0..area).rev() {
        let from = at * channels;
        let (r, g, b, a) = match data[from..from + channels] {
            [gray] => (gray, gray, gray, u8::MAX),
            [gray, alpha] => (gray, gray, gray, alpha),
            [r, g, b] => (r, g, b, u8::MAX),
            [r, g, b, a] => (r, g, b, a),
            _ => (0, 0, 0, 0),
        };
        let pixel = [premultiply(r, a), premultiply(g, a), premultiply(b, a), a];
        data[at * 4..at * 4 + 4].copy_from_slice(&pixel);
    }
    data
}

fn premultiply(color: u8, alpha: u8) -> u8 {
    ((u16::from(color) * u16::from(alpha) + 127) / 255) as u8
}

fn decode_png(data: Vec<u8>, width: u32, height: u32) -> Result<Vec<u8>, &'static str> {
    let limits = png::Limits { bytes: QUOTA };
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(data), limits);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|_| NO_DECODE)?;
    if reader.info().size() != (width, height) {
        return Err(NO_DECODE);
    }
    let size = reader.output_buffer_size().ok_or(TOO_LARGE)?;
    let mut buffer = vec![0; size];
    let info = reader.next_frame(&mut buffer).map_err(|_| NO_DECODE)?;
    drop(reader);
    let channels = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err(NO_DECODE),
    };
    let (rows, row) = (height as usize, width as usize * channels);
    if info.line_size < row || buffer.len() < info.line_size * rows {
        return Err(NO_DECODE);
    }
    for at in 1..rows {
        buffer.copy_within(at * info.line_size..at * info.line_size + row, at * row);
    }
    Ok(rgba(buffer, channels, width as usize * height as usize))
}

fn decode_jpeg(data: &[u8], width: u32, height: u32) -> Result<Vec<u8>, &'static str> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(Cursor::new(data), options);
    let pixels = decoder.decode().map_err(|_| NO_DECODE)?;
    let info = decoder.info().ok_or(NO_DECODE)?;
    let area = width as usize * height as usize;
    if (u32::from(info.width), u32::from(info.height)) != (width, height) || pixels.len() < area * 3
    {
        return Err(NO_DECODE);
    }
    Ok(rgba(pixels, 3, area))
}

fn decode_gif(data: &[u8], width: u32, height: u32) -> Result<Vec<u8>, &'static str> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let limit = NonZeroU64::new(QUOTA as u64).ok_or(NO_DECODE)?;
    options.set_memory_limit(gif::MemoryLimit::Bytes(limit));
    let mut decoder = options.read_info(data).map_err(|_| NO_DECODE)?;
    if (u32::from(decoder.width()), u32::from(decoder.height())) != (width, height) {
        return Err(NO_DECODE);
    }
    let frame = decoder
        .read_next_frame()
        .map_err(|_| NO_DECODE)?
        .ok_or(NO_DECODE)?;
    let (width, height) = (width as usize, height as usize);
    let mut canvas = vec![0; width * height * 4];
    let (left, top) = (usize::from(frame.left), usize::from(frame.top));
    let row = usize::from(frame.width) * 4;
    let shown = row.min(width.saturating_sub(left) * 4);
    if shown > 0 {
        let rows = frame.buffer.chunks_exact(row);
        for (y, pixels) in rows.take(height.saturating_sub(top)).enumerate() {
            let at = ((top + y) * width + left) * 4;
            canvas[at..at + shown].copy_from_slice(&pixels[..shown]);
        }
    }
    Ok(rgba(canvas, 4, width * height))
}

fn decode_tiff(data: &[u8], width: u32, height: u32) -> Result<Vec<u8>, &'static str> {
    let mut limits = TiffLimits::default();
    limits.decoding_buffer_size = QUOTA;
    let mut decoder = TiffDecoder::new(Cursor::new(data))
        .map_err(|_| NO_DECODE)?
        .with_limits(limits);
    if decoder.dimensions().map_err(|_| NO_DECODE)? != (width, height) {
        return Err(NO_DECODE);
    }
    let channels = match decoder.colortype().map_err(|_| NO_DECODE)? {
        ColorType::Gray(8 | 16) => 1,
        ColorType::GrayA(8 | 16) => 2,
        ColorType::RGB(8 | 16) => 3,
        ColorType::RGBA(8 | 16) => 4,
        _ => return Err(NO_DECODE),
    };
    let samples = decoder
        .find_tag_unsigned::<u16>(Tag::SamplesPerPixel)
        .map_err(|_| NO_DECODE)?;
    if samples.is_some_and(|samples| samples > MAX_SAMPLES)
        || decoder.chunk_dimensions().0 > MAX_SIDE
    {
        return Err(NO_DECODE);
    }
    check_jpegs(&mut decoder, data).ok_or(NO_DECODE)?;
    let samples = match decoder.read_image().map_err(|_| NO_DECODE)? {
        DecodingResult::U8(samples) => samples,
        DecodingResult::U16(samples) => samples.iter().map(|sample| (sample >> 8) as u8).collect(),
        _ => return Err(NO_DECODE),
    };
    drop(decoder);
    let area = width as usize * height as usize;
    if samples.len() < area * channels {
        return Err(NO_DECODE);
    }
    Ok(rgba(samples, channels, area))
}

fn check_jpegs(decoder: &mut TiffDecoder<Cursor<&[u8]>>, data: &[u8]) -> Option<()> {
    let compression = match decoder.find_tag(Tag::Compression).ok()? {
        Some(value) => value.into_u16().ok()?,
        None => return Some(()),
    };
    if compression != CompressionMethod::ModernJPEG.to_u16() {
        return Some(());
    }
    let tables = match decoder.find_tag(Tag::JPEGTables).ok()? {
        Some(value) => Some(value.into_u8_vec().ok()?),
        None => None,
    };
    let (offsets, lengths) = match decoder.get_chunk_type() {
        ChunkType::Strip => (Tag::StripOffsets, Tag::StripByteCounts),
        ChunkType::Tile => (Tag::TileOffsets, Tag::TileByteCounts),
    };
    let offsets = decoder.get_tag_u64_vec(offsets).ok()?;
    let lengths = decoder.get_tag_u64_vec(lengths).ok()?;
    let (max_width, max_height) = decoder.chunk_dimensions();
    let jpegs: Vec<&[u8]> = offsets
        .into_iter()
        .zip(lengths)
        .map(|(offset, length)| {
            let jpeg = data.get(usize::try_from(offset).ok()?..)?;
            Some(&jpeg[..jpeg.len().min(usize::try_from(length).ok()?)])
        })
        .collect::<Option<_>>()?;
    let shared = tables.as_ref().map_or(0, Vec::len);
    if jpegs.iter().map(|jpeg| shared + jpeg.len()).sum::<usize>() > QUOTA {
        return None;
    }
    let mut pixels = 0;
    for jpeg in jpegs {
        let (width, height) = match &tables {
            Some(tables) => {
                let tables = &tables[..tables.len().checked_sub(2)?];
                jpeg_size(&[tables, jpeg.get(2..)?].concat())?
            }
            None => jpeg_size(jpeg)?,
        };
        if !(1..=max_width).contains(&width) || !(1..=max_height).contains(&height) {
            return None;
        }
        let size = width as usize * height as usize * 4;
        pixels += size;
        if size > QUOTA || pixels > 4 * QUOTA {
            return None;
        }
    }
    Some(())
}

fn sniff(data: &[u8]) -> Option<(Format, u32, u32)> {
    if data.starts_with(PNG_SIGNATURE) {
        let (width, height) = png_size(data, false)?;
        return Some((Format::Png, width, height));
    }
    if data.starts_with(b"\xff\xd8\xff") {
        let (width, height) = jpeg_size(data)?;
        return Some((Format::Jpeg, width, height));
    }
    if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        let side = |at: usize| {
            Some(u32::from(u16::from_le_bytes([
                *data.get(at)?,
                *data.get(at + 1)?,
            ])))
        };
        return Some((Format::Gif, side(6)?, side(8)?));
    }
    if data.starts_with(b"II") || data.starts_with(b"MM") {
        let (width, height) = TiffDecoder::new(Cursor::new(data))
            .ok()?
            .dimensions()
            .ok()?;
        return Some((Format::Tiff, width, height));
    }
    None
}

fn png_size(data: &[u8], compressed: bool) -> Option<(u32, u32)> {
    let inflated;
    let head = if compressed {
        inflated = inflate(data, PNG_HEADER)?;
        &inflated[..]
    } else {
        data
    };
    let head = head.get(..PNG_HEADER)?;
    if &head[..8] != PNG_SIGNATURE || &head[12..16] != b"IHDR" {
        return None;
    }
    let side = |at: usize| u32::from_be_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    Some((side(16), side(20)))
}

fn jpeg_size(data: &[u8]) -> Option<(u32, u32)> {
    let mut decoder = JpegDecoder::new(Cursor::new(data));
    decoder.decode_headers().ok()?;
    let info = decoder.info()?;
    Some((u32::from(info.width), u32::from(info.height)))
}

struct Base64 {
    data: Vec<u8>,
    partial: [u8; 4],
    partial_len: usize,
    ended: bool,
    failure: Option<&'static str>,
}

impl Base64 {
    fn new(failure: Option<&'static str>) -> Base64 {
        Base64 {
            data: Vec::new(),
            partial: [0; 4],
            partial_len: 0,
            ended: false,
            failure,
        }
    }

    fn feed(&mut self, mut bytes: &[u8], room: usize) {
        if self.failure.is_some() {
            return;
        }
        if self.partial_len > 0 {
            let take = (4 - self.partial_len).min(bytes.len());
            self.partial[self.partial_len..self.partial_len + take].copy_from_slice(&bytes[..take]);
            self.partial_len += take;
            bytes = &bytes[take..];
            if self.partial_len < 4 {
                return;
            }
            let quad = self.partial;
            self.partial_len = 0;
            self.decode(&quad, room);
        }
        let whole = bytes.len() / 4 * 4;
        self.decode(&bytes[..whole], room);
        let rest = &bytes[whole..];
        self.partial[..rest.len()].copy_from_slice(rest);
        self.partial_len = rest.len();
    }

    fn decode(&mut self, quads: &[u8], room: usize) {
        if quads.is_empty() || self.failure.is_some() {
            return;
        }
        if self.ended {
            self.fail(BASE64);
            return;
        }
        match base64_into(quads, &mut self.data) {
            Some(ended) => self.ended = ended,
            None => self.fail(BASE64),
        }
        if self.data.len() > room {
            self.fail(TOO_LARGE);
        }
    }

    fn finish(&mut self, room: usize) {
        match self.partial_len {
            0 => {}
            1 => self.fail(BASE64),
            len => {
                let mut quad = [b'='; 4];
                quad[..len].copy_from_slice(&self.partial[..len]);
                self.partial_len = 0;
                self.decode(&quad, room);
            }
        }
    }

    fn fail(&mut self, failure: &'static str) {
        self.failure = Some(failure);
        self.data = Vec::new();
    }
}

struct Loading {
    command: Command,
    base64: Base64,
}

impl Loading {
    fn new(command: Command, failure: Option<&'static str>) -> Loading {
        Loading {
            command,
            base64: Base64::new(failure),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    Auto,
    Cells(u32),
    Pixels(u32),
    Percent(u32),
}

impl Side {
    fn parse(value: &[u8]) -> Side {
        let side = if let Some(pixels) = value.strip_suffix(b"px") {
            number(pixels).map(Side::Pixels)
        } else if let Some(percent) = value.strip_suffix(b"%") {
            number(percent).map(Side::Percent)
        } else {
            number(value).map(Side::Cells)
        };
        side.unwrap_or(Side::Auto)
    }

    fn pixels(self, cell: u16, cells: usize) -> Option<f64> {
        let cell = f64::from(cell);
        match self {
            Side::Auto => None,
            Side::Cells(count) => Some(f64::from(count) * cell),
            Side::Pixels(pixels) => Some(f64::from(pixels)),
            Side::Percent(percent) => {
                Some(f64::from(percent.min(100)) * cells as f64 * cell / 100.0)
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Args {
    inline: bool,
    width: Side,
    height: Side,
    keep_aspect: bool,
    stay: bool,
}

impl Args {
    fn parse(args: &[u8]) -> Args {
        let mut parsed = Args {
            inline: false,
            width: Side::Auto,
            height: Side::Auto,
            keep_aspect: true,
            stay: false,
        };
        for pair in args.split(|&byte| byte == b';') {
            let Some(equals) = pair.iter().position(|&byte| byte == b'=') else {
                continue;
            };
            let (key, value) = (&pair[..equals], &pair[equals + 1..]);
            match key {
                b"inline" => parsed.inline = value == b"1",
                b"width" => parsed.width = Side::parse(value),
                b"height" => parsed.height = Side::parse(value),
                b"preserveAspectRatio" => parsed.keep_aspect = value != b"0",
                b"doNotMoveCursor" => parsed.stay = value == b"1",
                _ => {}
            }
        }
        parsed
    }

    fn fit(&self, width: u32, height: u32, cell: (u16, u16), at: &At) -> Option<Geometry> {
        let (image_width, image_height) = (f64::from(width), f64::from(height));
        let within = |room_width: f64, room_height: f64| {
            if room_width / image_width <= room_height / image_height {
                (room_width, room_width * image_height / image_width)
            } else {
                (room_height * image_width / image_height, room_height)
            }
        };
        let given = (
            self.width.pixels(cell.0, at.cols),
            self.height.pixels(cell.1, at.rows),
        );
        let (shown_width, shown_height) = match given {
            (None, None) => {
                let area_width = at.cols as f64 * f64::from(cell.0);
                let area_height = at.rows as f64 * f64::from(cell.1);
                if image_width <= area_width && image_height <= area_height {
                    (image_width, image_height)
                } else {
                    within(area_width, area_height)
                }
            }
            (Some(shown_width), None) => (shown_width, shown_width * image_height / image_width),
            (None, Some(shown_height)) => (shown_height * image_width / image_height, shown_height),
            (Some(shown_width), Some(shown_height)) if self.keep_aspect => {
                within(shown_width, shown_height)
            }
            (Some(shown_width), Some(shown_height)) => (shown_width, shown_height),
        };
        let (cols, rows) = (
            shown_width / f64::from(cell.0),
            shown_height / f64::from(cell.1),
        );
        let cells = 1.0..=f64::from(MAX_CELLS);
        if !cells.contains(&cols.ceil()) || !cells.contains(&rows.ceil()) {
            return None;
        }
        Some(Geometry {
            cols: cols.ceil() as usize,
            rows: rows.ceil() as usize,
            cells: ImageRect {
                x: 0.0,
                y: 0.0,
                width: cols as f32,
                height: rows as f32,
            },
            source: ImageRect {
                x: 0.0,
                y: 0.0,
                width: width as f32,
                height: height as f32,
            },
        })
    }
}

struct File {
    args: Args,
    base64: Base64,
}

impl File {
    fn new(args: &[u8]) -> File {
        File {
            args: Args::parse(args),
            base64: Base64::new(None),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Iterm {
    File,
    Multipart,
    Part,
    End,
}

#[derive(Clone, Copy, PartialEq)]
enum Transfer {
    Kitty,
    File,
    Parts,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Inline {
    pub(crate) cols: usize,
    pub(crate) rows: usize,
    pub(crate) stay: bool,
}

enum Apc {
    Control(Vec<u8>),
    Payload,
    Ignored,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ImageRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Debug)]
pub struct SnapshotImage {
    pub pixels: Arc<Pixels>,
    pub source: ImageRect,
    pub cells: ImageRect,
    pub z: i32,
    image: u32,
}

struct Geometry {
    cols: usize,
    rows: usize,
    cells: ImageRect,
    source: ImageRect,
}

impl Geometry {
    fn new(
        command: &Command,
        width: u32,
        height: u32,
        cell: (u16, u16),
    ) -> Result<Geometry, &'static str> {
        let (x, y) = (command.x.min(width), command.y.min(height));
        let part = |given: u32, whole: u32, start: u32| match given {
            0 => whole - start,
            given => given.min(whole - start),
        };
        let (shown_width, shown_height) = (part(command.w, width, x), part(command.h, height, y));
        if shown_width == 0 || shown_height == 0 {
            return Err(EMPTY);
        }
        let (cell_width, cell_height) = (f64::from(cell.0), f64::from(cell.1));
        let left = f64::from(command.offset_x.min(u32::from(cell.0) - 1));
        let top = f64::from(command.offset_y.min(u32::from(cell.1) - 1));
        let (source_width, source_height) = (f64::from(shown_width), f64::from(shown_height));
        let (cols, rows) = (command.cols.min(MAX_CELLS), command.rows.min(MAX_CELLS));
        let room_width = f64::from(cols) * cell_width - left;
        let room_height = f64::from(rows) * cell_height - top;
        let (left, top, width, height) = match (cols, rows) {
            (0, 0) => (left, top, source_width, source_height),
            (_, 0) => (
                left,
                top,
                room_width,
                room_width * source_height / source_width,
            ),
            (0, _) => (
                left,
                top,
                room_height * source_width / source_height,
                room_height,
            ),
            _ => {
                let scale = (room_width / source_width).min(room_height / source_height);
                let (width, height) = (source_width * scale, source_height * scale);
                let left = left + (room_width - width) / 2.0;
                (left, top + (room_height - height) / 2.0, width, height)
            }
        };
        let span = |given: u32, end: f64, cell: f64| match given {
            0 => (end / cell).ceil().clamp(1.0, f64::from(MAX_CELLS)) as usize,
            given => given as usize,
        };
        Ok(Geometry {
            cols: span(cols, left + width, cell_width),
            rows: span(rows, top + height, cell_height),
            cells: ImageRect {
                x: (left / cell_width) as f32,
                y: (top / cell_height) as f32,
                width: (width / cell_width) as f32,
                height: (height / cell_height) as f32,
            },
            source: ImageRect {
                x: x as f32,
                y: y as f32,
                width: shown_width as f32,
                height: shown_height as f32,
            },
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Placement {
    id: u32,
    line: u64,
    col: usize,
    cols: usize,
    rows: usize,
    z: i32,
    cells: ImageRect,
    source: ImageRect,
}

impl Placement {
    fn end(&self) -> u64 {
        self.line + self.rows as u64
    }

    fn covers(&self, line: u64, col: usize) -> bool {
        self.covers_line(line) && self.covers_col(col)
    }

    fn covers_line(&self, line: u64) -> bool {
        (self.line..self.end()).contains(&line)
    }

    fn covers_col(&self, col: usize) -> bool {
        (self.col..self.col + self.cols).contains(&col)
    }

    fn part(&self, rows: Range<usize>, cols: Range<usize>) -> Option<Placement> {
        let rows = rows.start..rows.end.min(self.rows);
        let cols = cols.start..cols.end.min(self.cols);
        if rows.is_empty() || cols.is_empty() {
            return None;
        }
        let (x, source_x) = clip(
            (self.cells.x, self.cells.width),
            (self.source.x, self.source.width),
            &cols,
            self.cols,
        )?;
        let (y, source_y) = clip(
            (self.cells.y, self.cells.height),
            (self.source.y, self.source.height),
            &rows,
            self.rows,
        )?;
        Some(Placement {
            line: self.line + rows.start as u64,
            col: self.col + cols.start,
            cols: cols.len(),
            rows: rows.len(),
            cells: ImageRect {
                x: x.0,
                y: y.0,
                width: x.1,
                height: y.1,
            },
            source: ImageRect {
                x: source_x.0,
                y: source_y.0,
                width: source_x.1,
                height: source_y.1,
            },
            ..*self
        })
    }
}

fn clip(
    cells: (f32, f32),
    source: (f32, f32),
    kept: &Range<usize>,
    whole: usize,
) -> Option<((f32, f32), (f32, f32))> {
    let ((mut at, mut len), (mut source_at, mut source_len)) = (cells, source);
    if kept.start > 0 {
        let from = kept.start as f32;
        let cut = (from - at).max(0.0);
        if cut >= len {
            return None;
        }
        let part = source_len * cut / len;
        source_at += part;
        source_len -= part;
        at = (at - from).max(0.0);
        len -= cut;
    }
    if kept.end < whole {
        let room = kept.len() as f32;
        if at >= room {
            return None;
        }
        let fit = (room - at).min(len);
        source_len *= fit / len;
        len = fit;
    }
    Some(((at, len), (source_at, source_len)))
}

pub(crate) struct At {
    pub(crate) screen: usize,
    pub(crate) first: u64,
    pub(crate) line: u64,
    pub(crate) rows: usize,
    pub(crate) cols: usize,
    pub(crate) row: usize,
    pub(crate) col: usize,
    pub(crate) cell: Option<(u16, u16)>,
}

struct Image {
    serial: u64,
    id: u32,
    number: u32,
    width: u32,
    height: u32,
    size: usize,
    pixels: Option<Arc<Pixels>>,
    reply: Option<(Reply, usize)>,
    placements: Vec<Placement>,
    bound: bool,
}

impl Image {
    fn cost(&self) -> usize {
        self.size + self.placements.len() * PLACEMENT_COST
    }

    fn place(&mut self, command: &Command, geometry: Geometry, at: &At) -> Option<(usize, usize)> {
        let id = if self.id == 0 { 0 } else { command.placement };
        if id != 0 {
            self.placements.retain(|placement| placement.id != id);
        }
        self.placements.push(Placement {
            id,
            line: at.line + at.row as u64,
            col: at.col,
            cols: geometry.cols,
            rows: geometry.rows,
            z: command.z,
            cells: geometry.cells,
            source: geometry.source,
        });
        (!command.stay).then_some((geometry.cols, geometry.rows))
    }
}

struct Query {
    serial: u64,
    reply: Reply,
    held: usize,
}

#[derive(Default)]
pub(crate) struct Store {
    images: Vec<Image>,
    used: usize,
    next_id: u32,
    pruned: u64,
    bound: usize,
}

impl Store {
    fn add(&mut self, image: Image, pending: &mut Vec<PendingImage>) {
        let serial = image.serial;
        self.used += image.cost();
        self.bound += usize::from(image.bound);
        self.images.push(image);
        self.evict(serial, pending);
    }

    fn evict(&mut self, keep: u64, pending: &mut Vec<PendingImage>) {
        let mut over = self.used.saturating_sub(QUOTA);
        let mut gone = Vec::new();
        let unplaced = self
            .images
            .iter()
            .filter(|image| image.placements.is_empty());
        let placed = self
            .images
            .iter()
            .filter(|image| !image.placements.is_empty());
        for image in unplaced.chain(placed) {
            if over == 0 {
                break;
            }
            if image.serial != keep {
                over = over.saturating_sub(image.cost());
                gone.push(image.serial);
            }
        }
        gone.sort_unstable();
        self.retain_images(pending, |image| gone.binary_search(&image.serial).is_err());
    }

    fn remove_id(&mut self, id: u32, pending: &mut Vec<PendingImage>) {
        self.retain_images(pending, |image| image.id != id);
    }

    fn retain_images(
        &mut self,
        pending: &mut Vec<PendingImage>,
        mut keep: impl FnMut(&mut Image) -> bool,
    ) {
        let mut gone = Vec::new();
        let (used, bound) = (&mut self.used, &mut self.bound);
        self.images.retain_mut(|image| {
            let before = image.cost();
            if keep(image) {
                *used = *used + image.cost() - before;
                return true;
            }
            *used -= before;
            *bound -= usize::from(image.bound);
            gone.push(image.serial);
            false
        });
        if !gone.is_empty() {
            gone.sort_unstable();
            pending.retain(|waiting| gone.binary_search(&waiting.serial).is_err());
        }
    }

    fn find(&self, command: &Command) -> Option<usize> {
        match (command.id, command.number) {
            (0, 0) => None,
            (0, number) => self.images.iter().rposition(|image| image.number == number),
            (id, _) => self.images.iter().position(|image| image.id == id),
        }
    }

    fn free_id(&mut self) -> u32 {
        loop {
            self.next_id = self.next_id.wrapping_add(1).max(1);
            let id = self.next_id;
            if !self.images.iter().any(|image| image.id == id) {
                return id;
            }
        }
    }

    fn holds(&self, serial: u64) -> bool {
        self.images.iter().any(|image| image.serial == serial)
    }

    fn decoded(&mut self, image: DecodedImage) -> Option<(usize, String)> {
        let at = self
            .images
            .iter()
            .position(|stored| stored.serial == image.serial)?;
        let reply = self.images[at].reply.take();
        let outcome = match image.result {
            Ok(pixels) => {
                self.images[at].pixels = Some(pixels);
                Ok(())
            }
            Err(error) => {
                let old = self.images.remove(at);
                self.used -= old.cost();
                self.bound -= usize::from(old.bound);
                Err(error)
            }
        };
        let (reply, held) = reply?;
        let mut text = String::new();
        reply.send(outcome, &mut text);
        Some((held, text))
    }

    fn placements(&self) -> impl Iterator<Item = &Placement> {
        self.images.iter().flat_map(|image| &image.placements)
    }

    fn retain_placements(
        &mut self,
        pending: &mut Vec<PendingImage>,
        mut keep: impl FnMut(&mut Placement) -> bool,
    ) {
        self.retain_images(pending, |image| {
            image.placements.retain_mut(&mut keep);
            !(image.bound && image.placements.is_empty())
        });
    }

    fn replace<const N: usize>(
        &mut self,
        pending: &mut Vec<PendingImage>,
        hit: impl Fn(&Placement) -> bool,
        pieces: impl Fn(&Placement) -> [Option<Placement>; N],
    ) {
        let hits = |image: &Image| image.bound && image.placements.iter().any(&hit);
        if self.bound == 0 || !self.images.iter().any(hits) {
            return;
        }
        self.retain_images(pending, |image| {
            if !hits(image) {
                return true;
            }
            for placement in std::mem::take(&mut image.placements) {
                match hit(&placement) {
                    true => image
                        .placements
                        .extend(pieces(&placement).into_iter().flatten()),
                    false => image.placements.push(placement),
                }
            }
            !image.placements.is_empty()
        });
        if self.used > QUOTA {
            self.evict(0, pending);
        }
    }

    fn cover(&mut self, lines: Range<u64>, cols: Range<usize>, pending: &mut Vec<PendingImage>) {
        let hit = |placement: &Placement| {
            placement.line < lines.end
                && placement.end() > lines.start
                && placement.col < cols.end
                && placement.col + placement.cols > cols.start
        };
        self.replace(pending, hit, |placement| {
            let top = lines.start.saturating_sub(placement.line) as usize;
            let bottom = (lines.end - placement.line).min(placement.rows as u64) as usize;
            let left = cols.start.saturating_sub(placement.col);
            let right = cols.end - placement.col;
            [
                placement.part(0..top, 0..placement.cols),
                placement.part(top..bottom, 0..left),
                placement.part(top..bottom, right..placement.cols),
                placement.part(bottom..placement.rows, 0..placement.cols),
            ]
        });
    }

    fn split_at(&mut self, line: u64, pending: &mut Vec<PendingImage>) {
        let crosses = |placement: &Placement| placement.line < line && placement.end() > line;
        self.replace(pending, crosses, |placement| {
            let cut = (line - placement.line) as usize;
            [
                placement.part(0..cut, 0..placement.cols),
                placement.part(cut..placement.rows, 0..placement.cols),
            ]
        });
    }

    fn prune(&mut self, first: u64, pending: &mut Vec<PendingImage>) {
        if first <= self.pruned {
            return;
        }
        self.pruned = first;
        self.retain_placements(pending, |placement| placement.end() > first);
    }

    fn delete_placements(
        &mut self,
        free: bool,
        pending: &mut Vec<PendingImage>,
        mut hit: impl FnMut(&Placement) -> bool,
    ) {
        self.retain_images(pending, |image| {
            if image.bound {
                return true;
            }
            let before = image.placements.len();
            image.placements.retain(|placement| !hit(placement));
            !(free && before > 0 && image.placements.is_empty())
        });
    }

    fn delete_images(
        &mut self,
        free: bool,
        placement: u32,
        pending: &mut Vec<PendingImage>,
        mut target: impl FnMut(&Image) -> bool,
    ) {
        self.retain_images(pending, |image| {
            if image.bound || !target(image) {
                return true;
            }
            let before = image.placements.len();
            if placement == 0 {
                image.placements.clear();
            } else {
                image.placements.retain(|kept| kept.id != placement);
            }
            let hit = placement == 0 || image.placements.len() < before;
            !(free && hit && image.placements.is_empty())
        });
    }

    pub(crate) fn clear(&mut self) {
        self.images.clear();
        self.used = 0;
        self.bound = 0;
    }
}

#[derive(Default)]
pub(crate) struct Graphics {
    apc: Option<Apc>,
    loading: Option<Loading>,
    iterm: Option<Iterm>,
    file: Option<File>,
    multipart: Option<File>,
    screens: [Store; 2],
    pending: Vec<PendingImage>,
    queries: Vec<Query>,
}

impl Graphics {
    pub(crate) fn start(&mut self, apc: bool) {
        self.apc = apc.then(|| Apc::Control(Vec::new()));
    }

    pub(crate) fn put(&mut self, mut bytes: &[u8]) {
        if let Some(Apc::Control(control)) = &mut self.apc {
            let end = bytes.iter().position(|&byte| byte == b';');
            let head = &bytes[..end.unwrap_or(bytes.len())];
            if control.len() + head.len() > MAX_CONTROL {
                self.apc = Some(Apc::Ignored);
                return;
            }
            control.extend_from_slice(head);
            let Some(end) = end else {
                return;
            };
            let control = std::mem::take(control);
            self.begin(&control);
            bytes = &bytes[end + 1..];
        }
        if let Some(Apc::Payload) = self.apc {
            self.feed(Transfer::Kitty, bytes);
        }
    }

    pub(crate) fn end(
        &mut self,
        cancelled: bool,
        at: &At,
        replies: &mut String,
    ) -> Option<(usize, usize)> {
        let mut apc = self.apc.take();
        if let Some(Apc::Control(control)) = &apc {
            let control = control.clone();
            self.begin(&control);
            apc = self.apc.take();
        }
        if !matches!(apc, Some(Apc::Payload)) {
            return None;
        }
        if cancelled {
            self.loading = None;
            return None;
        }
        self.run(at, replies)
    }

    pub(crate) fn iterm_start(&mut self, string: &[u8]) {
        let (key, value) = match string.iter().position(|&byte| byte == b'=') {
            Some(equals) => (&string[..equals], &string[equals + 1..]),
            None => (string, &string[string.len()..]),
        };
        self.iterm = match key {
            b"File" => value.iter().position(|&byte| byte == b':').map(|colon| {
                self.file = Some(File::new(&value[..colon]));
                self.feed(Transfer::File, &value[colon + 1..]);
                Iterm::File
            }),
            b"MultipartFile" => {
                self.multipart = Some(File::new(value));
                Some(Iterm::Multipart)
            }
            b"FilePart" => self.multipart.is_some().then(|| {
                self.feed(Transfer::Parts, value);
                Iterm::Part
            }),
            b"FileEnd" => Some(Iterm::End),
            _ => None,
        };
    }

    pub(crate) fn iterm_put(&mut self, bytes: &[u8]) {
        match self.iterm {
            Some(Iterm::File) => self.feed(Transfer::File, bytes),
            Some(Iterm::Part) => self.feed(Transfer::Parts, bytes),
            _ => {}
        }
    }

    pub(crate) fn iterm_end(&mut self, cancelled: bool, at: &At) -> Option<Inline> {
        let iterm = self.iterm.take()?;
        let (file, room) = match iterm {
            Iterm::File => (self.file.take(), self.room(Transfer::File)),
            Iterm::End => (self.multipart.take(), self.room(Transfer::Parts)),
            Iterm::Multipart | Iterm::Part => (None, QUOTA),
        };
        if cancelled {
            if iterm != Iterm::File {
                self.multipart = None;
            }
            return None;
        }
        self.show_file(file?, room, at)
    }

    fn feed(&mut self, transfer: Transfer, bytes: &[u8]) {
        let room = self.room(transfer);
        let base64 = match transfer {
            Transfer::Kitty => self
                .loading
                .as_mut()
                .filter(|loading| loading.command.transmits())
                .map(|loading| &mut loading.base64),
            Transfer::File => self.file.as_mut().map(|file| &mut file.base64),
            Transfer::Parts => self.multipart.as_mut().map(|file| &mut file.base64),
        };
        if let Some(base64) = base64 {
            base64.feed(bytes, room);
        }
    }

    fn room(&self, skip: Transfer) -> usize {
        let held = [
            (
                Transfer::Kitty,
                self.loading.as_ref().map(|loading| &loading.base64),
            ),
            (Transfer::File, self.file.as_ref().map(|file| &file.base64)),
            (
                Transfer::Parts,
                self.multipart.as_ref().map(|file| &file.base64),
            ),
        ]
        .into_iter()
        .filter(|&(transfer, _)| transfer != skip)
        .filter_map(|(_, base64)| base64)
        .map(|base64| base64.data.len())
        .sum::<usize>();
        QUOTA.saturating_sub(held)
    }

    fn show_file(&mut self, file: File, room: usize, at: &At) -> Option<Inline> {
        let File { args, mut base64 } = file;
        base64.finish(room);
        if !args.inline || base64.failure.is_some() {
            return None;
        }
        let data = base64.data;
        let (format, width, height) = sniff(&data)?;
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return None;
        }
        let size = width as usize * height as usize * 4 + IMAGE_COST;
        if size + PLACEMENT_COST > QUOTA {
            return None;
        }
        let geometry = args.fit(width, height, at.cell?, at)?;
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let image = Image {
            serial,
            id: 0,
            number: 0,
            width,
            height,
            size,
            pixels: None,
            reply: None,
            placements: vec![Placement {
                id: 0,
                line: at.line + at.row as u64,
                col: at.col,
                cols: geometry.cols,
                rows: geometry.rows,
                z: 0,
                cells: geometry.cells,
                source: geometry.source,
            }],
            bound: true,
        };
        let store = &mut self.screens[at.screen];
        store.prune(at.first, &mut self.pending);
        let line = at.line + at.row as u64;
        let cols = at.col..at.col.saturating_add(geometry.cols);
        store.cover(line..line + geometry.rows as u64, cols, &mut self.pending);
        store.add(image, &mut self.pending);
        self.pending.push(PendingImage {
            serial,
            format,
            compressed: false,
            width,
            height,
            data,
        });
        Some(Inline {
            cols: geometry.cols,
            rows: geometry.rows,
            stay: args.stay,
        })
    }

    fn begin(&mut self, control: &[u8]) {
        let Some(control) = control.strip_prefix(b"G") else {
            self.apc = Some(Apc::Ignored);
            return;
        };
        let mut command = Command::parse(control);
        command.more &= command.transmits();
        self.apc = Some(Apc::Payload);
        if let Some(loading) = &mut self.loading {
            if command.continues() {
                loading.command.more = command.more;
                if command.quiet != 0 {
                    loading.command.quiet = command.quiet;
                }
                return;
            }
            self.loading = None;
        }
        let failure = command.check().err();
        self.loading = Some(Loading::new(command, failure));
    }

    fn run(&mut self, at: &At, replies: &mut String) -> Option<(usize, usize)> {
        if self
            .loading
            .as_ref()
            .is_none_or(|loading| loading.command.more)
        {
            return None;
        }
        let room = self.room(Transfer::Kitty);
        let Loading {
            command,
            mut base64,
        } = self.loading.take()?;
        base64.finish(room);
        let outcome = match base64.failure {
            Some(failure) => Err(failure),
            None => match command.action {
                b'p' => self.place(&command, at, replies),
                b'd' => {
                    self.delete(&command, at);
                    Ok(None)
                }
                _ => self.load(command, base64.data, at, replies.len()),
            },
        };
        outcome.unwrap_or_else(|failure| {
            Reply::of(&command).send(Err(failure), replies);
            None
        })
    }

    fn load(
        &mut self,
        mut command: Command,
        data: Vec<u8>,
        at: &At,
        held: usize,
    ) -> Result<Option<(usize, usize)>, &'static str> {
        let format = command.format();
        let compressed = command.compression == b'z';
        let (width, height) = match format {
            Format::Png => png_size(&data, compressed).ok_or(NOT_PNG)?,
            _ => (command.width, command.height),
        };
        if width == 0 || height == 0 {
            return Err(NO_SIZE);
        }
        if width > MAX_SIDE || height > MAX_SIDE {
            return Err(TOO_WIDE);
        }
        let size = width as usize * height as usize * 4 + IMAGE_COST;
        let placed = usize::from(command.action == b'T') * PLACEMENT_COST;
        if size + placed > QUOTA {
            return Err(TOO_LARGE);
        }
        let area = width as usize * height as usize;
        if !compressed && format != Format::Png && data.len() < area * format.channels() {
            return Err(TOO_SHORT);
        }
        let geometry = match command.action {
            b'T' => Some(Geometry::new(
                &command,
                width,
                height,
                at.cell.ok_or(NO_CELL)?,
            )?),
            _ => None,
        };
        let pending = PendingImage {
            serial: SERIAL.fetch_add(1, Ordering::Relaxed),
            format,
            compressed,
            width,
            height,
            data,
        };
        if command.action == b'q' {
            let reply = Reply::of(&command);
            if reply.heard() {
                self.queries.push(Query {
                    serial: pending.serial,
                    reply,
                    held,
                });
                self.pending.push(pending);
            }
            return Ok(None);
        }
        let store = &mut self.screens[at.screen];
        store.prune(at.first, &mut self.pending);
        if command.id != 0 {
            store.remove_id(command.id, &mut self.pending);
        } else if command.number != 0 {
            command.id = store.free_id();
        }
        let reply = Reply::of(&command);
        let mut image = Image {
            serial: pending.serial,
            id: command.id,
            number: command.number,
            width,
            height,
            size,
            pixels: None,
            reply: reply.heard().then_some((reply, held)),
            placements: Vec::new(),
            bound: false,
        };
        let moved = geometry.and_then(|geometry| image.place(&command, geometry, at));
        store.add(image, &mut self.pending);
        self.pending.push(pending);
        Ok(moved)
    }

    fn place(
        &mut self,
        command: &Command,
        at: &At,
        replies: &mut String,
    ) -> Result<Option<(usize, usize)>, &'static str> {
        let store = &mut self.screens[at.screen];
        let found = store.find(command).ok_or(NOT_FOUND)?;
        let image = &mut store.images[found];
        let geometry = Geometry::new(command, image.width, image.height, at.cell.ok_or(NO_CELL)?)?;
        let before = image.cost();
        let moved = image.place(command, geometry, at);
        if image.cost() > QUOTA {
            image.placements.pop();
            return Err(NO_ROOM);
        }
        let reply = Reply {
            id: image.id,
            ..Reply::of(command)
        };
        let serial = image.serial;
        store.used = store.used + image.cost() - before;
        store.evict(serial, &mut self.pending);
        reply.send(Ok(()), replies);
        Ok(moved)
    }

    fn delete(&mut self, command: &Command, at: &At) {
        let free = command.delete.is_ascii_uppercase();
        let store = &mut self.screens[at.screen];
        let pending = &mut self.pending;
        let screen = at.line..at.line + at.rows as u64;
        let cell = |x: u32, y: u32| {
            let (col, row) = (x.checked_sub(1)? as usize, y.checked_sub(1)? as usize);
            (col < at.cols && row < at.rows).then_some((at.line + row as u64, col))
        };
        let (cursor, z) = ((at.line + at.row as u64, at.col), command.z);
        match command.delete.to_ascii_lowercase() {
            b'a' => store.delete_placements(free, pending, |placement| {
                placement.line < screen.end && placement.end() > screen.start
            }),
            b'i' if command.id != 0 => {
                store.delete_images(free, command.placement, pending, |image| {
                    image.id == command.id
                });
            }
            b'n' if command.number != 0 => {
                let target = Command { id: 0, ..*command };
                if let Some(found) = store.find(&target) {
                    let serial = store.images[found].serial;
                    store.delete_images(free, command.placement, pending, |image| {
                        image.serial == serial
                    });
                }
            }
            b'c' => store.delete_placements(free, pending, |placement| {
                placement.covers(cursor.0, cursor.1)
            }),
            b'p' | b'q' => {
                let Some((line, col)) = cell(command.x, command.y) else {
                    return;
                };
                let any_z = command.delete.eq_ignore_ascii_case(&b'p');
                store.delete_placements(free, pending, |placement| {
                    placement.covers(line, col) && (any_z || placement.z == z)
                });
            }
            b'r' => store.delete_images(free, 0, pending, |image| {
                (command.x..=command.y).contains(&image.id)
            }),
            b'x' => {
                if let Some((_, col)) = cell(command.x, 1) {
                    store.delete_placements(free, pending, |placement| placement.covers_col(col));
                }
            }
            b'y' => {
                if let Some((line, _)) = cell(1, command.y) {
                    store.delete_placements(free, pending, |placement| placement.covers_line(line));
                }
            }
            b'z' => store.delete_placements(free, pending, |placement| placement.z == z),
            _ => {}
        }
    }

    pub(crate) fn has_placements(&self, screen: usize) -> bool {
        self.screens[screen].placements().next().is_some()
    }

    pub(crate) fn has_bound(&self, screen: usize) -> bool {
        self.screens[screen].bound > 0
    }

    pub(crate) fn cover(&mut self, screen: usize, lines: Range<u64>, cols: Range<usize>) {
        self.screens[screen].cover(lines, cols, &mut self.pending);
    }

    pub(crate) fn scroll(
        &mut self,
        screen: usize,
        region: Range<u64>,
        open: bool,
        up: bool,
        count: usize,
    ) {
        let count = (count as u64).min(region.end - region.start);
        let store = &mut self.screens[screen];
        store.split_at(region.start, &mut self.pending);
        if !open {
            store.split_at(region.end, &mut self.pending);
        }
        store.retain_placements(&mut self.pending, |placement| {
            let inside = (region.start..region.end).contains(&placement.line)
                && (open || placement.end() <= region.end);
            if !inside {
                return true;
            }
            if up {
                let cut = (region.start + count).saturating_sub(placement.line) as usize;
                if cut > 0 {
                    let Some(kept) = placement.part(cut..placement.rows, 0..placement.cols) else {
                        return false;
                    };
                    *placement = kept;
                }
                placement.line -= count;
                return true;
            }
            placement.line += count;
            if placement.line >= region.end {
                return false;
            }
            let keep = (region.end - placement.line) as usize;
            let Some(kept) = placement.part(0..keep, 0..placement.cols) else {
                return false;
            };
            *placement = kept;
            true
        });
    }

    pub(crate) fn hold_below(&mut self, screen: usize, start: u64, end: u64, count: u64) {
        let store = &mut self.screens[screen];
        store.split_at(end, &mut self.pending);
        store.retain_placements(&mut self.pending, |placement| {
            if placement.line >= start && placement.end() > end {
                placement.line += count;
            }
            true
        });
    }

    pub(crate) fn clear_screen(&mut self, screen: usize, lines: Range<u64>) {
        let store = &mut self.screens[screen];
        store.split_at(lines.start, &mut self.pending);
        store.split_at(lines.end, &mut self.pending);
        store.retain_images(&mut self.pending, |image| {
            image
                .placements
                .retain(|placement| placement.line >= lines.end || placement.end() <= lines.start);
            !image.placements.is_empty()
        });
    }

    pub(crate) fn clear_history(&mut self, screen: usize, line: u64) {
        let store = &mut self.screens[screen];
        store.split_at(line, &mut self.pending);
        store.retain_images(&mut self.pending, |image| {
            let before = image.placements.len();
            image.placements.retain(|placement| placement.end() > line);
            !(before > 0 && image.placements.is_empty())
        });
    }

    pub(crate) fn anchors(&self, screen: usize, start: u64, out: &mut Vec<Point>) {
        for placement in self.screens[screen].placements() {
            if placement.line >= start {
                out.push(Point {
                    row: (placement.line - start) as usize,
                    col: placement.col,
                });
            }
        }
    }

    pub(crate) fn reanchor(&mut self, screen: usize, start: u64, end: u64, points: &[Point]) {
        let mut points = points.iter();
        self.screens[screen].retain_placements(&mut self.pending, |placement| {
            if placement.line < start {
                return true;
            }
            let Some(point) = points.next() else {
                return true;
            };
            placement.line = start + point.row as u64;
            placement.col = point.col;
            placement.line < end
        });
    }

    pub(crate) fn show(
        &mut self,
        screen: usize,
        first: u64,
        lines: Range<u64>,
        cols: usize,
        out: &mut Vec<SnapshotImage>,
    ) {
        out.clear();
        let store = &mut self.screens[screen];
        store.prune(first, &mut self.pending);
        for image in &store.images {
            let Some(pixels) = &image.pixels else {
                continue;
            };
            for placement in &image.placements {
                if placement.line >= lines.end
                    || placement.end() <= lines.start
                    || placement.col >= cols
                {
                    continue;
                }
                let row = placement.line.wrapping_sub(lines.start) as i64;
                out.push(SnapshotImage {
                    pixels: Arc::clone(pixels),
                    source: placement.source,
                    cells: ImageRect {
                        x: placement.col as f32 + placement.cells.x,
                        y: row as f32 + placement.cells.y,
                        ..placement.cells
                    },
                    z: placement.z,
                    image: image.id,
                });
            }
        }
        out.sort_by_key(|shown| (shown.z, shown.image));
    }

    pub(crate) fn take_pending(&mut self, out: &mut Vec<PendingImage>) {
        out.append(&mut self.pending);
    }

    pub(crate) fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    pub(crate) fn decoded(&mut self, image: DecodedImage, replies: &mut String) {
        let serial = image.serial;
        let answer = match self.queries.iter().position(|query| query.serial == serial) {
            Some(at) => {
                let query = self.queries.remove(at);
                let mut text = String::new();
                query.reply.send(image.result.map(|_| ()), &mut text);
                Some((query.held, text))
            }
            None => self
                .screens
                .iter_mut()
                .find(|store| store.holds(serial))
                .and_then(|store| store.decoded(image)),
        };
        let Some((at, text)) = answer else {
            return;
        };
        let at = at.min(replies.len());
        replies.insert_str(at, &text);
        for (other, held) in self.holds() {
            if *held > at || (*held == at && other > serial) {
                *held += text.len();
            }
        }
    }

    pub(crate) fn held(&self) -> Option<usize> {
        let images = self
            .screens
            .iter()
            .flat_map(|store| &store.images)
            .filter_map(|image| image.reply.map(|(_, held)| held));
        let queries = self.queries.iter().map(|query| query.held);
        images.chain(queries).min()
    }

    pub(crate) fn taken(&mut self, count: usize) {
        for (_, held) in self.holds() {
            *held = held.saturating_sub(count);
        }
    }

    fn holds(&mut self) -> impl Iterator<Item = (u64, &mut usize)> {
        let images = self
            .screens
            .iter_mut()
            .flat_map(|store| &mut store.images)
            .filter_map(|image| Some((image.serial, &mut image.reply.as_mut()?.1)));
        let queries = self
            .queries
            .iter_mut()
            .map(|query| (query.serial, &mut query.held));
        images.chain(queries)
    }

    pub(crate) fn clear(&mut self, screen: usize) {
        let serials: Vec<u64> = self.screens[screen]
            .images
            .iter()
            .map(|image| image.serial)
            .collect();
        self.pending
            .retain(|waiting| !serials.contains(&waiting.serial));
        self.screens[screen].clear();
    }

    pub(crate) fn reset(&mut self) {
        self.loading = None;
        self.iterm = None;
        self.file = None;
        self.multipart = None;
        self.pending.clear();
        self.queries.clear();
        self.screens.iter_mut().for_each(Store::clear);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(serial: u64, placed: bool) -> Image {
        let placement = Placement {
            id: 0,
            line: 0,
            col: 0,
            cols: 1,
            rows: 1,
            z: 0,
            cells: ImageRect::default(),
            source: ImageRect::default(),
        };
        Image {
            serial,
            id: serial as u32,
            number: 0,
            width: 1,
            height: 1,
            size: QUOTA / 2 - PLACEMENT_COST,
            pixels: None,
            reply: None,
            placements: if placed { vec![placement] } else { Vec::new() },
            bound: false,
        }
    }

    fn waiting(serial: u64) -> PendingImage {
        PendingImage {
            serial,
            format: Format::Rgba,
            compressed: false,
            width: 1,
            height: 1,
            data: Vec::new(),
        }
    }

    // Exercises the quota of the data in transfer: a kitty transmission in
    // chunks, an iTerm2 file and an iTerm2 file in parts share 128 MiB, and
    // the one whose data would pass it fails with ENOSPC and gives its room
    // back.
    // Simulates a kitty transmission in chunks that holds all but 6 bytes of
    // the quota, while an iTerm2 file and the parts of another one arrive
    // between its chunks.
    #[test]
    fn transfers_in_progress_share_the_quota() {
        let mut graphics = Graphics::default();
        let mut replies = String::new();
        let at = At {
            screen: 0,
            first: 0,
            line: 0,
            rows: 24,
            cols: 80,
            row: 0,
            col: 0,
            cell: None,
        };
        let kitty = |graphics: &Graphics| {
            let base64 = &graphics.loading.as_ref().unwrap().base64;
            (base64.data.len(), base64.failure)
        };
        let file = |file: &Option<File>| {
            let base64 = &file.as_ref().unwrap().base64;
            (base64.data.len(), base64.failure)
        };
        // The first chunk of a kitty transmission, then its data grown to
        // all but 6 bytes of the quota.
        graphics.start(true);
        graphics.put(b"Ga=t,f=100,m=1;");
        assert_eq!(graphics.end(false, &at, &mut replies), None);
        graphics.loading.as_mut().unwrap().base64.data = vec![0; QUOTA - 6];
        // An iTerm2 file of 6 bytes fits, and 3 more do not: the file fails
        // and gives its data back.
        graphics.iterm_start(b"File=inline=1:AAAAAAAA");
        assert_eq!(file(&graphics.file), (6, None));
        graphics.iterm_put(b"AAAA");
        assert_eq!(file(&graphics.file), (0, Some(TOO_LARGE)));
        assert_eq!(graphics.iterm_end(false, &at), None);
        // The parts of another file fit in the room given back.
        graphics.iterm_start(b"MultipartFile=inline=1");
        assert_eq!(graphics.iterm_end(false, &at), None);
        graphics.iterm_start(b"FilePart=AAAAAAAA");
        assert_eq!(graphics.iterm_end(false, &at), None);
        assert_eq!(file(&graphics.multipart), (6, None));
        // The next chunk of the transmission passes the quota and fails.
        graphics.start(true);
        graphics.put(b"Gm=1;AAAA");
        assert_eq!(graphics.end(false, &at, &mut replies), None);
        assert_eq!(kitty(&graphics), (0, Some(TOO_LARGE)));
        // The parts go on in the room that the transmission gave back.
        graphics.iterm_start(b"FilePart=AAAA");
        assert_eq!(graphics.iterm_end(false, &at), None);
        assert_eq!(file(&graphics.multipart), (9, None));
        assert!(replies.is_empty());
    }

    // Exercises the quota: an image that would pass it pushes out the oldest
    // images first, and drops the data that waits for them to decode.
    // Simulates a program that sends more images than the quota holds.
    #[test]
    fn the_quota_pushes_out_the_oldest_images() {
        let mut store = Store::default();
        let mut pending = Vec::new();
        for serial in 1..=3 {
            // Add an image of half the quota, and its data waiting.
            store.add(image(serial, true), &mut pending);
            pending.push(waiting(serial));
        }
        // The third image pushed the first out, with its data.
        assert!(!store.holds(1));
        assert!(store.holds(2) && store.holds(3));
        let waiting: Vec<u64> = pending.iter().map(|image| image.serial).collect();
        assert_eq!(waiting, [2, 3]);
        assert_eq!(store.used, QUOTA);
    }

    // Exercises the order of the quota: an image without a placement goes
    // before an older one that a placement shows.
    // Simulates a program that keeps an image on the screen and sends
    // others that it does not show yet.
    #[test]
    fn the_quota_pushes_out_images_without_placements_first() {
        let mut store = Store::default();
        let mut pending = Vec::new();
        // Add a shown image, then one that no placement shows.
        store.add(image(1, true), &mut pending);
        store.add(image(2, false), &mut pending);
        // A third image pushes out the second, not the oldest.
        store.add(image(3, false), &mut pending);
        assert!(store.holds(1) && !store.holds(2) && store.holds(3));
    }

    // Exercises the quota when text cuts an image of iTerm2: each piece
    // counts in it, and pieces that pass it push out the oldest image.
    // Simulates a program that writes into the middle of an image while
    // the images of the screen fill the quota.
    #[test]
    fn pieces_that_pass_the_quota_push_out_the_oldest_image() {
        let mut store = Store::default();
        let mut pending = Vec::new();
        // Add an image of half the quota, and its data waiting.
        store.add(image(1, true), &mut pending);
        pending.push(waiting(1));
        // Add an image of iTerm2 over 3 by 3 cells that fills the rest.
        let mut bound = image(2, true);
        bound.bound = true;
        let placement = &mut bound.placements[0];
        (placement.cols, placement.rows) = (3, 3);
        placement.cells = ImageRect {
            x: 0.0,
            y: 0.0,
            width: 3.0,
            height: 3.0,
        };
        placement.source = ImageRect {
            x: 0.0,
            y: 0.0,
            width: 30.0,
            height: 30.0,
        };
        store.add(bound, &mut pending);
        assert_eq!(store.used, QUOTA);
        // Cover its middle cell, which leaves four pieces around it.
        store.cover(1..2, 1..2, &mut pending);
        // The three pieces it gained pushed out the first image, with its
        // data.
        assert!(!store.holds(1) && store.holds(2));
        assert!(pending.is_empty());
        assert_eq!(store.images[0].placements.len(), 4);
        // The quota counts what the pieces cost.
        assert_eq!(store.used, QUOTA / 2 + 3 * PLACEMENT_COST);
        assert_eq!(store.used, store.images.iter().map(Image::cost).sum());
    }
}
