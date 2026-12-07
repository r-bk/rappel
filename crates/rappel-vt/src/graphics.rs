use std::{
    fmt::Write,
    io::{Cursor, Read},
    str,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use flate2::read::ZlibDecoder;

use crate::osc::base64_into;

pub(crate) const QUOTA: usize = 128 << 20;
pub(crate) const IMAGE_COST: usize = 4 << 10;
pub(crate) const MAX_SIDE: u32 = 10_000;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Rgb,
    Rgba,
    Png,
}

impl Format {
    fn channels(self) -> usize {
        match self {
            Format::Rgb => 3,
            Format::Rgba | Format::Png => 4,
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
}

impl Command {
    fn parse(control: &[u8]) -> Command {
        let mut command = Command {
            action: b't',
            format: 32,
            medium: b'd',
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

struct Loading {
    command: Command,
    data: Vec<u8>,
    partial: [u8; 4],
    partial_len: usize,
    ended: bool,
    failure: Option<&'static str>,
}

impl Loading {
    fn new(command: Command, failure: Option<&'static str>) -> Loading {
        Loading {
            command,
            data: Vec::new(),
            partial: [0; 4],
            partial_len: 0,
            ended: false,
            failure,
        }
    }

    fn feed(&mut self, mut bytes: &[u8]) {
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
            self.decode(&quad);
        }
        let whole = bytes.len() / 4 * 4;
        self.decode(&bytes[..whole]);
        let rest = &bytes[whole..];
        self.partial[..rest.len()].copy_from_slice(rest);
        self.partial_len = rest.len();
    }

    fn decode(&mut self, quads: &[u8]) {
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
        if self.data.len() > QUOTA {
            self.fail(TOO_LARGE);
        }
    }

    fn finish(&mut self) {
        match self.partial_len {
            0 => {}
            1 => self.fail(BASE64),
            len => {
                let mut quad = [b'='; 4];
                quad[..len].copy_from_slice(&self.partial[..len]);
                self.partial_len = 0;
                self.decode(&quad);
            }
        }
    }

    fn fail(&mut self, failure: &'static str) {
        self.failure = Some(failure);
        self.data = Vec::new();
    }
}

enum Apc {
    Control(Vec<u8>),
    Payload,
    Ignored,
}

struct Image {
    serial: u64,
    id: u32,
    size: usize,
    reply: Option<(Reply, usize)>,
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
}

impl Store {
    fn add(&mut self, image: Image, pending: &mut Vec<PendingImage>) {
        let serial = image.serial;
        self.used += image.size;
        self.images.push(image);
        self.evict(serial, pending);
    }

    fn evict(&mut self, keep: u64, pending: &mut Vec<PendingImage>) {
        let mut over = self.used.saturating_sub(QUOTA);
        let mut gone = Vec::new();
        for image in &self.images {
            if over == 0 {
                break;
            }
            if image.serial != keep {
                over = over.saturating_sub(image.size);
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
        mut keep: impl FnMut(&Image) -> bool,
    ) {
        let mut gone = Vec::new();
        let used = &mut self.used;
        self.images.retain(|image| {
            if keep(image) {
                return true;
            }
            *used -= image.size;
            gone.push(image.serial);
            false
        });
        if !gone.is_empty() {
            gone.sort_unstable();
            pending.retain(|waiting| gone.binary_search(&waiting.serial).is_err());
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
        let outcome = image.result.map(|_| ());
        if outcome.is_err() {
            let old = self.images.remove(at);
            self.used -= old.size;
        }
        let (reply, held) = reply?;
        let mut text = String::new();
        reply.send(outcome, &mut text);
        Some((held, text))
    }

    pub(crate) fn clear(&mut self) {
        self.images.clear();
        self.used = 0;
    }
}

#[derive(Default)]
pub(crate) struct Graphics {
    apc: Option<Apc>,
    loading: Option<Loading>,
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
        if let Some(Apc::Payload) = self.apc
            && let Some(loading) = &mut self.loading
        {
            loading.feed(bytes);
        }
    }

    pub(crate) fn end(&mut self, cancelled: bool, screen: usize, replies: &mut String) {
        let mut apc = self.apc.take();
        if let Some(Apc::Control(control)) = &apc {
            let control = control.clone();
            self.begin(&control);
            apc = self.apc.take();
        }
        if !matches!(apc, Some(Apc::Payload)) {
            return;
        }
        if cancelled {
            self.loading = None;
            return;
        }
        self.run(screen, replies);
    }

    fn begin(&mut self, control: &[u8]) {
        let Some(control) = control.strip_prefix(b"G") else {
            self.apc = Some(Apc::Ignored);
            return;
        };
        let command = Command::parse(control);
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
        if command.transmits() || failure.is_some() {
            self.loading = Some(Loading::new(command, failure));
        }
    }

    fn run(&mut self, screen: usize, replies: &mut String) {
        if self
            .loading
            .as_ref()
            .is_none_or(|loading| loading.command.more)
        {
            return;
        }
        let Some(mut loading) = self.loading.take() else {
            return;
        };
        loading.finish();
        let command = loading.command;
        match loading.failure {
            Some(failure) => Reply::of(&command).send(Err(failure), replies),
            None => {
                if let Err(failure) = self.load(command, loading.data, screen, replies.len()) {
                    Reply::of(&command).send(Err(failure), replies);
                }
            }
        }
    }

    fn load(
        &mut self,
        mut command: Command,
        data: Vec<u8>,
        screen: usize,
        held: usize,
    ) -> Result<(), &'static str> {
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
        if size > QUOTA {
            return Err(TOO_LARGE);
        }
        let area = width as usize * height as usize;
        if !compressed && format != Format::Png && data.len() < area * format.channels() {
            return Err(TOO_SHORT);
        }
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
            return Ok(());
        }
        let store = &mut self.screens[screen];
        if command.id != 0 {
            store.remove_id(command.id, &mut self.pending);
        } else if command.number != 0 {
            command.id = store.free_id();
        }
        let reply = Reply::of(&command);
        let image = Image {
            serial: pending.serial,
            id: command.id,
            size,
            reply: reply.heard().then_some((reply, held)),
        };
        store.add(image, &mut self.pending);
        self.pending.push(pending);
        Ok(())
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
        self.pending.clear();
        self.queries.clear();
        self.screens.iter_mut().for_each(Store::clear);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the quota: an image that would pass it pushes out the oldest
    // images first, and drops the data that waits for them to decode.
    // Simulates a program that sends more images than the quota holds.
    #[test]
    fn the_quota_pushes_out_the_oldest_images() {
        let mut store = Store::default();
        let mut pending = Vec::new();
        for serial in 1..=3 {
            // Add an image of half the quota, and its data waiting.
            let image = Image {
                serial,
                id: serial as u32,
                size: QUOTA / 2,
                reply: None,
            };
            store.add(image, &mut pending);
            pending.push(PendingImage {
                serial,
                format: Format::Rgba,
                compressed: false,
                width: 1,
                height: 1,
                data: Vec::new(),
            });
        }
        // The third image pushed the first out, with its data.
        assert!(!store.holds(1));
        assert!(store.holds(2) && store.holds(3));
        let waiting: Vec<u64> = pending.iter().map(|image| image.serial).collect();
        assert_eq!(waiting, [2, 3]);
        assert_eq!(store.used, QUOTA);
    }
}
