use std::{
    cell::{Cell, RefCell},
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Condvar, Mutex, PoisonError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use pipewire as pw;
use pw::{
    properties::properties,
    spa,
    spa::{
        buffer::meta::{MetaHeader, MetaHeaderFlags},
        param::video::{VideoFormat, VideoInfoRaw},
        pod::Pod,
    },
};

use crate::{Error, errors::kind::*};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub pts: i64,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub(crate) struct Recorder {
    stop: pw::channel::Sender<()>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<Result<(), Error>>>,
}

#[derive(Default)]
struct Shared {
    recorded: Mutex<Recorded>,
    changed: Condvar,
}

#[derive(Default)]
struct Recorded {
    frames: Vec<Frame>,
    ended: bool,
}

impl Shared {
    fn update(&self, change: impl FnOnce(&mut Recorded)) {
        change(&mut self.recorded.lock().unwrap_or_else(PoisonError::into_inner));
        self.changed.notify_all();
    }
}

impl Recorder {
    pub(crate) fn start(
        socket: PathBuf,
        node: u32,
        area: Area,
        timeout: Duration,
    ) -> Result<Recorder, Error> {
        let (stop, stopped) = pw::channel::channel();
        let shared = Arc::new(Shared::default());
        let recording = shared.clone();
        let mut recorder = Recorder {
            stop,
            shared,
            thread: Some(thread::spawn(move || {
                let result = record(&socket, node, area, stopped, &recording);
                recording.update(|recorded| recorded.ended = true);
                result
            })),
        };
        if recorder.wait(timeout, |frames| !frames.is_empty()) {
            return Ok(recorder);
        }
        tracing::warn!(node, "no frame arrived from the screen cast");
        recorder.stop().and(NO_FRAME.into())
    }

    pub(crate) fn wait(&self, timeout: Duration, mut check: impl FnMut(&[Frame]) -> bool) -> bool {
        let deadline = Instant::now() + timeout;
        let mut recorded = self
            .shared
            .recorded
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        loop {
            if check(&recorded.frames) {
                return true;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if recorded.ended || left.is_zero() {
                return false;
            }
            recorded = self
                .shared
                .changed
                .wait_timeout(recorded, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    pub(crate) fn stop(&mut self) -> Result<Vec<Frame>, Error> {
        if let Some(thread) = self.thread.take() {
            let _ = self.stop.send(());
            thread.join().unwrap_or_else(|_| {
                tracing::warn!("the screen-cast recording panicked");
                CAPTURE_FAILED.into()
            })?;
        }
        let mut recorded = self
            .shared
            .recorded
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        Ok(mem::take(&mut recorded.frames))
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

enum Until {
    Timeout(Duration),
    Stopped(pw::channel::Receiver<()>),
}

impl Frame {
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * self.width + x) * 4) as usize;
        [
            self.pixels[at],
            self.pixels[at + 1],
            self.pixels[at + 2],
            self.pixels[at + 3],
        ]
    }
}

pub(crate) fn capture(socket: &Path, node: u32, timeout: Duration) -> Result<Frame, Error> {
    let captured = Rc::new(RefCell::new(None));
    let first = captured.clone();
    stream(socket, node, Until::Timeout(timeout), None, move |frame| {
        first.borrow_mut().get_or_insert(frame);
        true
    })?;
    captured.take().unwrap_or_else(|| {
        tracing::warn!(node, "no frame arrived from the screen cast");
        NO_FRAME.into()
    })
}

fn record(
    socket: &Path,
    node: u32,
    area: Area,
    stop: pw::channel::Receiver<()>,
    shared: &Arc<Shared>,
) -> Result<(), Error> {
    let failure = Rc::new(RefCell::new(None));
    let failed = failure.clone();
    let kept = shared.clone();
    stream(
        socket,
        node,
        Until::Stopped(stop),
        Some(area),
        move |frame| match frame {
            Ok(frame) => {
                kept.update(|recorded| recorded.frames.push(frame));
                false
            }
            Err(error) => {
                failed.borrow_mut().replace(error);
                true
            }
        },
    )?;
    failure.take().map_or(Ok(()), Err)
}

fn stream(
    socket: &Path,
    node: u32,
    until: Until,
    area: Option<Area>,
    mut on_frame: impl FnMut(Result<Frame, Error>) -> bool + 'static,
) -> Result<(), Error> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None).map_err(pipewire_failed)?;
    let context = pw::context::ContextRc::new(&mainloop, None).map_err(pipewire_failed)?;
    let core = context
        .connect_rc(Some(properties! {
            *pw::keys::REMOTE_NAME => socket.to_string_lossy().into_owned(),
        }))
        .map_err(pipewire_failed)?;
    let stream = pw::stream::StreamBox::new(
        &core,
        "rappel-harness",
        properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
        },
    )
    .map_err(pipewire_failed)?;
    let format = Rc::new(Cell::new(VideoInfoRaw::default()));
    let on_format = format.clone();
    let quit = mainloop.downgrade();
    let header = header_meta();
    let _listener = stream
        .add_local_listener_with_user_data(())
        .param_changed(move |stream, _, id, param| {
            if id == spa::param::ParamType::Format.as_raw()
                && let Some(param) = param
            {
                let mut parsed = on_format.get();
                let _ = parsed.parse(param);
                on_format.set(parsed);
                if let Some(header) = Pod::from_bytes(&header) {
                    let _ = stream.update_params(&mut [header]);
                }
            }
        })
        .process(move |stream, _| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            if buffer
                .find_meta::<MetaHeader>()
                .is_some_and(|header| header.flags().contains(MetaHeaderFlags::CORRUPTED))
            {
                return;
            }
            let pts = buffer
                .find_meta::<MetaHeader>()
                .map_or(0, |header| header.pts());
            let Some(data) = buffer.datas_mut().first_mut() else {
                return;
            };
            let (offset, size, stride) = {
                let chunk = data.chunk();
                (
                    chunk.offset() as usize,
                    chunk.size() as usize,
                    chunk.stride(),
                )
            };
            let Some(bytes) = data.data() else {
                return;
            };
            if size == 0 || stride <= 0 || offset + size > bytes.len() {
                return;
            }
            let frame = convert(
                format.get(),
                &bytes[offset..offset + size],
                stride as usize,
                pts,
                area,
            );
            if on_frame(frame)
                && let Some(mainloop) = quit.upgrade()
            {
                mainloop.quit();
            }
        })
        .register()
        .map_err(pipewire_failed)?;
    let formats = [video_format(unlimited_rate()), video_format(any_rate())];
    let [unlimited, limited] = &formats;
    let mut params = [
        Pod::from_bytes(unlimited).ok_or(CAPTURE_FAILED)?,
        Pod::from_bytes(limited).ok_or(CAPTURE_FAILED)?,
    ];
    stream
        .connect(
            spa::utils::Direction::Input,
            Some(node),
            pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut params,
        )
        .map_err(pipewire_failed)?;
    let expire = mainloop.downgrade();
    let quit = move || {
        if let Some(mainloop) = expire.upgrade() {
            mainloop.quit();
        }
    };
    let mut _timer = None;
    let mut _stopped = None;
    match until {
        Until::Timeout(timeout) => {
            let timer = mainloop.loop_().add_timer(move |_| quit());
            let _ = timer.update_timer(Some(timeout), None);
            _timer = Some(timer);
        }
        Until::Stopped(stop) => _stopped = Some(stop.attach(mainloop.loop_(), move |()| quit())),
    }
    mainloop.run();
    Ok(())
}

pub(crate) fn from_shm(
    bytes: &[u8],
    width: u32,
    height: u32,
    stride: usize,
    opaque: bool,
) -> Result<Frame, Error> {
    let mut format = VideoInfoRaw::new();
    format.set_format(match opaque {
        true => VideoFormat::BGRx,
        false => VideoFormat::BGRA,
    });
    format.set_size(spa::utils::Rectangle { width, height });
    convert(format, bytes, stride, 0, None)
}

fn convert(
    format: VideoInfoRaw,
    bytes: &[u8],
    stride: usize,
    pts: i64,
    area: Option<Area>,
) -> Result<Frame, Error> {
    let size = format.size();
    let (width, height) = (size.width as usize, size.height as usize);
    let order: [usize; 4] = match format.format() {
        VideoFormat::BGRx | VideoFormat::BGRA => [2, 1, 0, 3],
        VideoFormat::RGBx | VideoFormat::RGBA => [0, 1, 2, 3],
        other => {
            tracing::warn!(?other, "the screen cast sends an unexpected format");
            return CAPTURE_FAILED.into();
        }
    };
    let opaque = matches!(format.format(), VideoFormat::BGRx | VideoFormat::RGBx);
    if width == 0
        || height == 0
        || stride < width * 4
        || bytes.len() < stride * (height - 1) + width * 4
    {
        tracing::warn!(width, height, stride, "the screen cast frame is too small");
        return CAPTURE_FAILED.into();
    }
    let area = area.unwrap_or(Area {
        x: 0,
        y: 0,
        width: size.width,
        height: size.height,
    });
    let right = u64::from(area.x) + u64::from(area.width);
    let bottom = u64::from(area.y) + u64::from(area.height);
    if area.width == 0
        || area.height == 0
        || right > u64::from(size.width)
        || bottom > u64::from(size.height)
    {
        tracing::warn!(
            ?area,
            width,
            height,
            "the area is not inside the screen cast"
        );
        return CAPTURE_FAILED.into();
    }
    let (left, columns) = (area.x as usize * 4, area.width as usize * 4);
    let mut pixels = Vec::with_capacity(area.width as usize * area.height as usize * 4);
    let rows = bytes.chunks(stride).skip(area.y as usize);
    for row in rows.take(area.height as usize) {
        for &[a, b, c, d] in row[left..left + columns].as_chunks::<4>().0 {
            let source = [a, b, c, d];
            pixels.extend_from_slice(&[
                source[order[0]],
                source[order[1]],
                source[order[2]],
                if opaque { 255 } else { source[order[3]] },
            ]);
        }
    }
    Ok(Frame {
        width: area.width,
        height: area.height,
        pts,
        pixels,
    })
}

fn header_meta() -> Vec<u8> {
    let object = spa::pod::Object {
        type_: spa::utils::SpaTypes::ObjectParamMeta.as_raw(),
        id: spa::param::ParamType::Meta.as_raw(),
        properties: vec![
            spa::pod::Property::new(
                spa::sys::SPA_PARAM_META_type,
                spa::pod::Value::Id(spa::utils::Id(spa::sys::SPA_META_Header)),
            ),
            spa::pod::Property::new(
                spa::sys::SPA_PARAM_META_size,
                spa::pod::Value::Int(size_of::<spa::sys::spa_meta_header>() as i32),
            ),
        ],
    };
    serialize(object)
}

fn unlimited_rate() -> spa::pod::Property {
    spa::pod::property!(
        spa::param::format::FormatProperties::VideoMaxFramerate,
        Fraction,
        spa::utils::Fraction { num: 0, denom: 1 }
    )
}

fn any_rate() -> spa::pod::Property {
    spa::pod::property!(
        spa::param::format::FormatProperties::VideoMaxFramerate,
        Choice,
        Range,
        Fraction,
        spa::utils::Fraction {
            num: 1000,
            denom: 1
        },
        spa::utils::Fraction { num: 0, denom: 1 },
        spa::utils::Fraction {
            num: 1000,
            denom: 1
        }
    )
}

fn video_format(max_rate: spa::pod::Property) -> Vec<u8> {
    let object = spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaType,
            Id,
            spa::param::format::MediaType::Video
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaSubtype,
            Id,
            spa::param::format::MediaSubtype::Raw
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            VideoFormat::BGRx,
            VideoFormat::BGRx,
            VideoFormat::BGRA,
            VideoFormat::RGBx,
            VideoFormat::RGBA
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoSize,
            Choice,
            Range,
            Rectangle,
            spa::utils::Rectangle {
                width: 1280,
                height: 800
            },
            spa::utils::Rectangle {
                width: 1,
                height: 1
            },
            spa::utils::Rectangle {
                width: 8192,
                height: 8192
            }
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFramerate,
            Choice,
            Range,
            Fraction,
            spa::utils::Fraction { num: 60, denom: 1 },
            spa::utils::Fraction { num: 0, denom: 1 },
            spa::utils::Fraction {
                num: 1000,
                denom: 1
            }
        ),
        max_rate,
    );
    serialize(object)
}

fn serialize(object: spa::pod::Object) -> Vec<u8> {
    spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(object),
    )
    .map(|(cursor, _)| cursor.into_inner())
    .unwrap_or_default()
}

fn pipewire_failed(error: pw::Error) -> Error {
    tracing::warn!(%error, "a PipeWire call failed");
    CAPTURE_FAILED.into()
}

#[cfg(test)]
mod tests {
    use pipewire::spa::{
        param::video::{VideoFormat, VideoInfoRaw},
        utils::Rectangle,
    };

    use super::{Area, convert};
    use crate::errors::kind::*;

    fn info(format: VideoFormat, width: u32, height: u32) -> VideoInfoRaw {
        let mut info = VideoInfoRaw::new();
        info.set_format(format);
        info.set_size(Rectangle { width, height });
        info
    }

    // Exercises the conversion of a screen-cast frame to RGBA.
    // Simulates a 2x2 BGRx frame whose rows are padded to 12 bytes, as
    // Mutter sends them.
    #[test]
    fn converts_padded_bgrx_to_opaque_rgba() {
        let bytes = [
            1, 2, 3, 0, 4, 5, 6, 0, 9, 9, 9, 9, //
            7, 8, 9, 0, 10, 11, 12, 0, 9, 9, 9, 9,
        ];
        let frame = convert(info(VideoFormat::BGRx, 2, 2), &bytes, 12, 42, None).unwrap();
        assert_eq!((frame.width, frame.height, frame.pts), (2, 2, 42));
        assert_eq!(frame.pixel(0, 0), [3, 2, 1, 255]);
        assert_eq!(frame.pixel(1, 0), [6, 5, 4, 255]);
        assert_eq!(frame.pixel(0, 1), [9, 8, 7, 255]);
        assert_eq!(frame.pixel(1, 1), [12, 11, 10, 255]);
    }

    // Exercises cropping a screen-cast frame to an area.
    // Simulates the right column of a 2x2 BGRx frame whose rows are padded
    // to 12 bytes, and areas that reach past the frame.
    #[test]
    fn crops_a_frame_to_an_area() {
        let bytes = [
            1, 2, 3, 0, 4, 5, 6, 0, 9, 9, 9, 9, //
            7, 8, 9, 0, 10, 11, 12, 0, 9, 9, 9, 9,
        ];
        let format = info(VideoFormat::BGRx, 2, 2);
        let column = |x, width| Area {
            x,
            y: 0,
            width,
            height: 2,
        };
        // The right column keeps its two pixels and the frame's pts.
        let frame = convert(format, &bytes, 12, 42, Some(column(1, 1))).unwrap();
        assert_eq!((frame.width, frame.height, frame.pts), (1, 2, 42));
        assert_eq!(frame.pixel(0, 0), [6, 5, 4, 255]);
        assert_eq!(frame.pixel(0, 1), [12, 11, 10, 255]);
        // An area that reaches past the frame, or holds no pixel, is
        // refused.
        for area in [column(1, 2), column(2, 0), column(u32::MAX, 2)] {
            let error = convert(format, &bytes, 12, 42, Some(area)).unwrap_err();
            assert_eq!(error.kind(), CAPTURE_FAILED);
        }
    }

    // Exercises the alpha channel of formats that carry one.
    // Simulates a 1x1 RGBA frame of a translucent pixel.
    #[test]
    fn keeps_the_alpha_of_rgba() {
        let frame = convert(info(VideoFormat::RGBA, 1, 1), &[1, 2, 3, 4], 4, 0, None).unwrap();
        assert_eq!(frame.pixel(0, 0), [1, 2, 3, 4]);
    }

    // Exercises frames that cannot be converted.
    // Simulates a format the harness does not ask for, a frame without
    // rows and a buffer shorter than the frame.
    #[test]
    fn refuses_frames_it_cannot_read() {
        let error = convert(info(VideoFormat::I420, 1, 1), &[0; 4], 4, 0, None).unwrap_err();
        assert_eq!(error.kind(), CAPTURE_FAILED);
        let error = convert(info(VideoFormat::BGRx, 1, 0), &[], 4, 0, None).unwrap_err();
        assert_eq!(error.kind(), CAPTURE_FAILED);
        let error = convert(info(VideoFormat::BGRx, 2, 2), &[0; 8], 8, 0, None).unwrap_err();
        assert_eq!(error.kind(), CAPTURE_FAILED);
    }
}
