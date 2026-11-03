use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
    time::Duration,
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
    stream(socket, node, timeout, move |frame| {
        first.borrow_mut().get_or_insert(frame);
        true
    })?;
    captured.take().unwrap_or_else(|| {
        tracing::warn!(node, "no frame arrived from the screen cast");
        NO_FRAME.into()
    })
}

fn stream(
    socket: &Path,
    node: u32,
    timeout: Duration,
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
            );
            if on_frame(frame)
                && let Some(mainloop) = quit.upgrade()
            {
                mainloop.quit();
            }
        })
        .register()
        .map_err(pipewire_failed)?;
    let format = video_format();
    let mut params = [Pod::from_bytes(&format).ok_or(CAPTURE_FAILED)?];
    stream
        .connect(
            spa::utils::Direction::Input,
            Some(node),
            pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut params,
        )
        .map_err(pipewire_failed)?;
    let expire = mainloop.downgrade();
    let timer = mainloop.loop_().add_timer(move |_| {
        if let Some(mainloop) = expire.upgrade() {
            mainloop.quit();
        }
    });
    let _ = timer.update_timer(Some(timeout), None);
    mainloop.run();
    Ok(())
}

fn convert(format: VideoInfoRaw, bytes: &[u8], stride: usize, pts: i64) -> Result<Frame, Error> {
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
    let mut pixels = Vec::with_capacity(width * height * 4);
    for row in bytes.chunks(stride).take(height) {
        for &[a, b, c, d] in row[..width * 4].as_chunks::<4>().0 {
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
        width: width as u32,
        height: height as u32,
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

fn video_format() -> Vec<u8> {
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

    use super::convert;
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
        let frame = convert(info(VideoFormat::BGRx, 2, 2), &bytes, 12, 42).unwrap();
        assert_eq!((frame.width, frame.height, frame.pts), (2, 2, 42));
        assert_eq!(frame.pixel(0, 0), [3, 2, 1, 255]);
        assert_eq!(frame.pixel(1, 0), [6, 5, 4, 255]);
        assert_eq!(frame.pixel(0, 1), [9, 8, 7, 255]);
        assert_eq!(frame.pixel(1, 1), [12, 11, 10, 255]);
    }

    // Exercises the alpha channel of formats that carry one.
    // Simulates a 1x1 RGBA frame of a translucent pixel.
    #[test]
    fn keeps_the_alpha_of_rgba() {
        let frame = convert(info(VideoFormat::RGBA, 1, 1), &[1, 2, 3, 4], 4, 0).unwrap();
        assert_eq!(frame.pixel(0, 0), [1, 2, 3, 4]);
    }

    // Exercises frames that cannot be converted.
    // Simulates a format the harness does not ask for, a frame without
    // rows and a buffer shorter than the frame.
    #[test]
    fn refuses_frames_it_cannot_read() {
        let error = convert(info(VideoFormat::I420, 1, 1), &[0; 4], 4, 0).unwrap_err();
        assert_eq!(error.kind(), CAPTURE_FAILED);
        let error = convert(info(VideoFormat::BGRx, 1, 0), &[], 4, 0).unwrap_err();
        assert_eq!(error.kind(), CAPTURE_FAILED);
        let error = convert(info(VideoFormat::BGRx, 2, 2), &[0; 8], 8, 0).unwrap_err();
        assert_eq!(error.kind(), CAPTURE_FAILED);
    }
}
