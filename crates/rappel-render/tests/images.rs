mod common;

use std::sync::Arc;

use rappel_render::{Correction, Frame, Renderer, RendererOptions};
use rappel_ui::{Area, Decoration, Image, ImageLayer, LineStyle, Rect, Rgba, Row, Scene};
use rappel_vt::{ImageRect, Pixels, Snapshot, Terminal};

const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const BLACK: Rgba = Rgba::opaque(0, 0, 0);
const DARK: Rgba = Rgba::opaque(0x30, 0x30, 0x30);
const BLUE: Rgba = Rgba::opaque(0, 0, 255);
const GREEN: Rgba = Rgba::opaque(0, 255, 0);
const WHITE: Rgba = Rgba::opaque(255, 255, 255);
const RED: [u8; 4] = [255, 0, 0, 255];

fn renderer() -> Renderer {
    Renderer::new(RendererOptions {
        software: true,
        correction: Correction::NONE,
    })
    .unwrap()
}

fn base64(data: &[u8]) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let mut bytes = [0; 3];
        bytes[..chunk.len()].copy_from_slice(chunk);
        let value = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[(value >> (18 - 6 * i) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn pixels(width: u32, height: u32, rgba: &[u8]) -> Arc<Pixels> {
    let mut term = Terminal::new(8, 4);
    term.set_cell_size(1, 1);
    let control = format!("a=T,f=32,s={width},v={height}");
    term.advance(format!("\x1b_G{control};{}\x1b\\", base64(rgba)).as_bytes());
    let mut pending = Vec::new();
    term.take_pending_images(&mut pending);
    for image in pending {
        term.put_decoded_image(image.decode());
    }
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    Arc::clone(&snap.images()[0].pixels)
}

fn image(
    pixels: &Arc<Pixels>,
    source: ImageRect,
    (x, y, width, height): (i32, i32, u32, u32),
    layer: ImageLayer,
) -> Image {
    Image {
        pixels: Arc::clone(pixels),
        source,
        x,
        y,
        width,
        height,
        layer,
    }
}

fn whole(pixels: &Pixels) -> ImageRect {
    ImageRect {
        x: 0.0,
        y: 0.0,
        width: pixels.width() as f32,
        height: pixels.height() as f32,
    }
}

fn scene<'a>((width, height): (u32, u32), background: Rgba, images: &'a [Image]) -> Scene<'a> {
    Scene {
        width,
        height,
        background,
        body: None,
        frame: None,
        opacity: 1.0,
        zoom: 1.0,
        terminals: vec![rappel_ui::Terminal {
            key: 0,
            area: Area {
                x: 0,
                y: 0,
                width,
                height,
            },
            offset: 0,
            rows: Vec::new(),
            images,
            cursor: &[],
        }],
        strips: Vec::new(),
        popup: None,
    }
}

fn pixel(frame: &Frame, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * frame.width + x) * 4) as usize;
    frame.pixels[at..at + 4].try_into().unwrap()
}

fn rect(x: i32, width: u32, color: Rgba) -> Rect {
    Rect {
        x,
        y: 0,
        width,
        height: 2,
        color,
    }
}

// Exercises the colors of an image drawn at its natural size.
// Simulates a 2x2 image of red, green, blue and half-transparent white,
// which the terminal premultiplies, shown at one pixel per pixel over an
// opaque black background.
#[test]
fn draws_an_image_at_its_natural_size_in_its_own_colors() {
    let _gpu = common::lock_gpu();
    // Decode the image and place it one pixel in from the corner.
    let pixels = pixels(
        2,
        2,
        &[
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 128,
        ],
    );
    let images = [image(
        &pixels,
        whole(&pixels),
        (1, 1, 2, 2),
        ImageLayer::OverText,
    )];
    let frame = renderer().draw(&scene((4, 4), BLACK, &images)).unwrap();
    // Each pixel takes the color of its texel, and the white one blends
    // half into the black below.
    assert_eq!(pixel(&frame, 1, 1), RED);
    assert_eq!(pixel(&frame, 2, 1), [0, 255, 0, 255]);
    assert_eq!(pixel(&frame, 1, 2), [0, 0, 255, 255]);
    assert_eq!(pixel(&frame, 2, 2), [128, 128, 128, 255]);
    // The pixels around the image keep the background.
    assert_eq!(pixel(&frame, 0, 0), [0, 0, 0, 255]);
    assert_eq!(pixel(&frame, 3, 3), [0, 0, 0, 255]);
}

// Exercises the source rectangle of a placement.
// Simulates a placement that shows only the right half of a red and green
// image, stretched to 4x4 pixels, where linear filtering would blend red in
// at the left edge if it sampled outside the source.
#[test]
fn draws_only_the_source_of_an_image() {
    let _gpu = common::lock_gpu();
    // Show the green texel alone, four times its size.
    let pixels = pixels(2, 1, &[255, 0, 0, 255, 0, 255, 0, 255]);
    let source = ImageRect {
        x: 1.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    };
    let images = [image(&pixels, source, (0, 0, 4, 4), ImageLayer::OverText)];
    let frame = renderer().draw(&scene((4, 4), BLACK, &images)).unwrap();
    // Every pixel is green, the left column included.
    for y in 0..4 {
        for x in 0..4 {
            assert_eq!(pixel(&frame, x, y), [0, 255, 0, 255], "at {x},{y}");
        }
    }
}

// Exercises the three layers of images against the passes of a row.
// Simulates a row with a blue cell background on its left half, a green
// underline drawn over its right half and a bar cursor, and four red
// placements side by side: one under the backgrounds, two under the text
// and one over it, the last one under the cursor.
#[test]
fn draws_images_between_the_passes_of_the_rows() {
    let _gpu = common::lock_gpu();
    // Place one red image four times, in the layers of the kitty z-index.
    let pixels = pixels(1, 1, &RED);
    let at = |x, layer| image(&pixels, whole(&pixels), (x, 0, 4, 2), layer);
    let images = [
        at(0, ImageLayer::UnderBackgrounds),
        at(4, ImageLayer::UnderText),
        at(8, ImageLayer::UnderText),
        at(12, ImageLayer::OverText),
    ];
    // Fill the left half with blue, underline the right half in green and
    // put a bar cursor on column 13.
    let backgrounds = [rect(0, 8, BLUE)];
    let decorations = [Decoration {
        x: 8,
        y: 0,
        width: 8,
        height: 2,
        thickness: 2,
        style: LineStyle::Single,
        color: GREEN,
    }];
    let cursor = [rect(13, 1, WHITE)];
    let mut scene = scene((16, 2), DARK, &images);
    scene.terminals[0].rows = vec![Row {
        id: 0,
        y: 0,
        damaged: true,
        backgrounds: &backgrounds,
        corners: &[],
        rings: &[],
        glyphs: &[],
        decorations: &decorations,
        graphs: &[],
        samples: &[],
    }];
    scene.terminals[0].cursor = &cursor;
    let frame = renderer().draw(&scene).unwrap();
    // The background covers the first image, the second covers the
    // background, the underline covers the third, and the fourth covers the
    // underline but not the cursor.
    for y in 0..2 {
        assert_eq!(pixel(&frame, 1, y), [0, 0, 255, 255]);
        assert_eq!(pixel(&frame, 5, y), RED);
        assert_eq!(pixel(&frame, 9, y), [0, 255, 0, 255]);
        assert_eq!(pixel(&frame, 12, y), RED);
        assert_eq!(pixel(&frame, 13, y), [255, 255, 255, 255]);
        assert_eq!(pixel(&frame, 14, y), RED);
    }
}

// Exercises the offset and the area of a scene on images.
// Simulates the terminal scrolled one pixel up, with its rows clipped to
// the two top lines of the frame, and a red over green image that starts
// on the third line.
#[test]
fn moves_images_by_the_offset_and_clips_them_to_the_area() {
    let _gpu = common::lock_gpu();
    // Place the image at y 2, move the scene one pixel up and keep only
    // the top two lines.
    let pixels = pixels(1, 2, &[255, 0, 0, 255, 0, 255, 0, 255]);
    let images = [image(
        &pixels,
        whole(&pixels),
        (0, 2, 1, 2),
        ImageLayer::OverText,
    )];
    let mut scene = scene((4, 4), DARK, &images);
    scene.terminals[0].offset = 1;
    scene.terminals[0].area = Area {
        x: 0,
        y: 0,
        width: 4,
        height: 2,
    };
    let frame = renderer().draw(&scene).unwrap();
    // The red half shows on the second line, and the green one, which
    // moved below the area, does not.
    assert_eq!(pixel(&frame, 0, 0), [0x30, 0x30, 0x30, 255]);
    assert_eq!(pixel(&frame, 0, 1), RED);
    assert_eq!(pixel(&frame, 0, 2), [0x30, 0x30, 0x30, 255]);
}

// Exercises the images of several terminals in one frame.
// Simulates two panes side by side, each with an image as large as the
// frame: a red one in the left pane, and a green one in the right pane,
// which is scrolled one pixel up.
#[test]
fn draws_the_images_of_each_terminal_inside_its_own_area() {
    let _gpu = common::lock_gpu();
    // Give each pane an image over the whole frame.
    let red = pixels(1, 1, &RED);
    let green = pixels(1, 1, &[0, 255, 0, 255]);
    let left = [image(&red, whole(&red), (0, 0, 4, 2), ImageLayer::OverText)];
    let right = [image(
        &green,
        whole(&green),
        (0, 0, 4, 2),
        ImageLayer::OverText,
    )];
    let mut scene = scene((4, 2), DARK, &left);
    let half = |x| Area {
        x,
        y: 0,
        width: 2,
        height: 2,
    };
    scene.terminals[0].area = half(0);
    scene.terminals.push(rappel_ui::Terminal {
        key: 1,
        area: half(2),
        offset: 1,
        rows: Vec::new(),
        images: &right,
        cursor: &[],
    });
    let frame = renderer().draw(&scene).unwrap();
    // The red image fills the left half, and the green one only the top
    // line of the right half, since the scroll moves it up one line.
    for y in 0..2 {
        assert_eq!(pixel(&frame, 0, y), RED);
        assert_eq!(pixel(&frame, 1, y), RED);
    }
    assert_eq!(pixel(&frame, 2, 0), [0, 255, 0, 255]);
    assert_eq!(pixel(&frame, 3, 0), [0, 255, 0, 255]);
    assert_eq!(pixel(&frame, 2, 1), [0x30, 0x30, 0x30, 255]);
    assert_eq!(pixel(&frame, 3, 1), [0x30, 0x30, 0x30, 255]);
}

// Exercises the opacity of a scene on images.
// Simulates a fade of the band at 40 percent over a clear background, with
// an opaque white image, which then shows at 40 percent too.
#[test]
fn fades_images_by_the_opacity_of_the_scene() {
    let _gpu = common::lock_gpu();
    // Draw an opaque white pixel over a clear background at 40 percent.
    let pixels = pixels(1, 1, &[255, 255, 255, 255]);
    let images = [image(
        &pixels,
        whole(&pixels),
        (0, 0, 1, 1),
        ImageLayer::OverText,
    )];
    let clear = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };
    let mut scene = scene((2, 1), clear, &images);
    scene.opacity = 0.4;
    let frame = renderer().draw(&scene).unwrap();
    // The image is 40 percent white, premultiplied, and the background
    // stays clear.
    assert_eq!(pixel(&frame, 0, 0), [102, 102, 102, 102]);
    assert_eq!(pixel(&frame, 1, 0), [0, 0, 0, 0]);
}

// Exercises the textures that the renderer keeps for images.
// Simulates an image shown in two frames, then replaced by another one of
// the same size, as when a program sends a new image under the same id.
#[test]
fn draws_each_image_from_its_own_pixels() {
    let _gpu = common::lock_gpu();
    // Draw a red image, then a green one in the same place.
    let mut renderer = renderer();
    let red = pixels(1, 1, &RED);
    let green = pixels(1, 1, &[0, 255, 0, 255]);
    for (pixels, expected) in [(&red, RED), (&red, RED), (&green, [0, 255, 0, 255])] {
        let images = [image(
            pixels,
            whole(pixels),
            (0, 0, 1, 1),
            ImageLayer::OverText,
        )];
        let frame = renderer.draw(&scene((1, 1), BLACK, &images)).unwrap();
        // Each frame shows the pixels of its own image.
        assert_eq!(pixel(&frame, 0, 0), expected);
    }
}
