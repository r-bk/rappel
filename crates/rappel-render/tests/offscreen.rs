use std::path::Path;

use rappel_render::{Correction, Frame, Renderer, RendererOptions, errors::kind::*};
use rappel_text::{
    Antialias, Bitmap, Face, Format, HintStyle, LcdFilter, Rasterizer, RenderOptions, Shaper,
    Skrifa,
};
use rappel_ui::{Glyph, Rgba, Scene};

const ADWAITA_MONO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../rappel-text/fixtures/fonts/AdwaitaMono-Regular.ttf"
);
const WIDTH: u32 = 64;
const HEIGHT: u32 = 32;
const DARK: Rgba = Rgba::opaque(0x30, 0x30, 0x30);
const WHITE: Rgba = Rgba::opaque(255, 255, 255);
const LIGHT: Rgba = Rgba::opaque(0xf0, 0xf0, 0xf0);
const DIRECTWRITE_RATIOS: [f64; 4] = [0.148_054_421, -0.894_594_550, 1.475_908_04, -0.324_668_258];

struct Blend {
    contrast: f64,
    ratios: [f64; 4],
}

const PLAIN: Blend = Blend {
    contrast: 0.0,
    ratios: [0.0; 4],
};

fn renderer() -> Renderer {
    renderer_with(Correction::NONE)
}

fn renderer_with(correction: Correction) -> Renderer {
    let renderer = Renderer::new(RendererOptions {
        software: true,
        correction,
    })
    .unwrap();
    assert!(renderer.is_software());
    renderer
}

fn bitmaps(text: &str, antialias: Antialias) -> Vec<Bitmap> {
    let face = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
    let mut skrifa = Skrifa::new(
        &face,
        &RenderOptions {
            pixels: 17.0,
            antialias,
            hint_style: HintStyle::Slight,
            lcd_filter: LcdFilter::Default,
        },
    )
    .unwrap();
    let mut shaper = Shaper::default();
    text.chars()
        .flat_map(|ch| shaper.shape(&face, &ch.to_string()).unwrap().to_vec())
        .map(|glyph| skrifa.render(glyph.glyph, 0).unwrap())
        .collect()
}

fn line(bitmaps: &[Bitmap], x: i32, color: Rgba) -> Vec<Glyph<'_>> {
    bitmaps
        .iter()
        .enumerate()
        .map(|(i, bitmap)| Glyph {
            x: x + 10 * i as i32 + bitmap.left,
            y: 22 - bitmap.top,
            key: None,
            bitmap,
            color,
        })
        .collect()
}

fn scene(glyphs: Vec<Glyph<'_>>, background: Rgba) -> Scene<'_> {
    Scene {
        width: WIDTH,
        height: HEIGHT,
        background,
        glyphs,
        ..Default::default()
    }
}

fn premultiplied(color: Rgba) -> [f64; 4] {
    let a = f64::from(color.a) / 255.0;
    [
        f64::from(color.r) / 255.0 * a,
        f64::from(color.g) / 255.0 * a,
        f64::from(color.b) / 255.0 * a,
        a,
    ]
}

fn corrected(coverage: [f64; 3], color: Rgba, format: Format, blend: &Blend) -> [f64; 3] {
    let straight = [color.r, color.g, color.b].map(|v| f64::from(v) / 255.0);
    let lightness = 0.30 * straight[0] + 0.59 * straight[1] + 0.11 * straight[2];
    let contrast = blend.contrast * (3.0 - 4.0 * lightness).clamp(0.0, 1.0);
    let intensity = match format {
        Format::Gray => [0.25 * straight[0] + 0.5 * straight[1] + 0.25 * straight[2]; 3],
        Format::Lcd => straight,
    };
    let [x, y, z, w] = blend.ratios;
    [0, 1, 2].map(|c| {
        let a = coverage[c] * (contrast + 1.0) / (coverage[c] * contrast + 1.0);
        a + a * (1.0 - a) * ((x * intensity[c] + y) * a + (z * intensity[c] + w))
    })
}

fn reference(scene: &Scene, blend: &Blend) -> Vec<u8> {
    let background = premultiplied(scene.background);
    let mut pixels: Vec<u8> = (0..scene.width * scene.height)
        .flat_map(|_| background.map(|v| (v * 255.0).round() as u8))
        .collect();
    for glyph in &scene.glyphs {
        let color = premultiplied(glyph.color);
        let bitmap = glyph.bitmap;
        let channels = bitmap.format.bytes_per_pixel();
        for y in 0..bitmap.height as i32 {
            for x in 0..bitmap.width as i32 {
                let (tx, ty) = (glyph.x + x, glyph.y + y);
                if tx < 0 || ty < 0 || tx >= scene.width as i32 || ty >= scene.height as i32 {
                    continue;
                }
                let src = ((y * bitmap.width as i32 + x) as usize) * channels;
                let raw: [f64; 3] = match bitmap.format {
                    Format::Gray => [f64::from(bitmap.data[src]) / 255.0; 3],
                    Format::Lcd => [0, 1, 2].map(|c| f64::from(bitmap.data[src + c]) / 255.0),
                };
                let coverage = corrected(raw, glyph.color, bitmap.format, blend);
                let dst = ((ty as u32 * scene.width + tx as u32) * 4) as usize;
                let mask = [coverage[0], coverage[1], coverage[2], coverage[1]];
                for c in 0..4 {
                    let old = f64::from(pixels[dst + c]) / 255.0;
                    let new = color[c] * mask[c] + old * (1.0 - color[3] * mask[c]);
                    pixels[dst + c] = (new * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    pixels
}

fn assert_close(frame: &Frame, scene: &Scene) {
    assert_blended(frame, scene, &PLAIN);
}

fn assert_blended(frame: &Frame, scene: &Scene, blend: &Blend) {
    let expected = reference(scene, blend);
    assert_eq!((frame.width, frame.height), (scene.width, scene.height));
    assert_eq!(frame.pixels.len(), expected.len());
    let worst = frame
        .pixels
        .iter()
        .zip(&expected)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap();
    assert!(worst <= 1, "largest difference {worst}");
}

// Exercises grayscale glyphs through the GPU.
// Simulates white text on an opaque dark background, as Ptyxis draws it,
// on lavapipe, compared with the same blend computed on the CPU.
#[test]
fn draws_grayscale_text_like_the_reference() {
    // Draw a few letters.
    let bitmaps = bitmaps("Ag|", Antialias::Gray);
    let scene = scene(line(&bitmaps, 4, WHITE), DARK);
    // Every channel is within one step of the reference.
    assert_close(&renderer().draw(&scene).unwrap(), &scene);
}

// Exercises subpixel glyphs through dual-source blending.
// Simulates Guake's white subpixel text on an opaque dark background.
#[test]
fn draws_subpixel_text_like_the_reference() {
    // lavapipe offers dual-source blending.
    let mut renderer = renderer();
    assert!(renderer.draws_subpixel());
    // Draw a few letters.
    let bitmaps = bitmaps("Ag|", Antialias::Subpixel);
    let scene = scene(line(&bitmaps, 4, WHITE), DARK);
    // Every channel is within one step of the reference.
    assert_close(&renderer.draw(&scene).unwrap(), &scene);
}

// Exercises colored and translucent text in both modes.
// Simulates green text from a palette, opaque and at 78 percent, which
// shows swapped channels or a missed premultiplication.
#[test]
fn draws_colored_and_translucent_text() {
    let green = Rgba::opaque(0x4e, 0x9a, 0x06);
    let faded = Rgba {
        r: 0xc4,
        g: 0xa0,
        b: 0x00,
        a: 200,
    };
    for antialias in [Antialias::Gray, Antialias::Subpixel] {
        // Draw an opaque and a translucent word next to each other.
        let bitmaps = bitmaps("Ag", antialias);
        let mut glyphs = line(&bitmaps, 2, green);
        glyphs.extend(line(&bitmaps, 30, faded));
        let scene = scene(glyphs, DARK);
        // Every channel is within one step of the reference.
        assert_close(&renderer().draw(&scene).unwrap(), &scene);
    }
}

// Exercises subpixel glyphs over a translucent background.
// Simulates Guake at transparency 73: the coverage of each subpixel
// blends into the window's premultiplied pixels, alpha included.
#[test]
fn keeps_subpixel_text_over_a_translucent_background() {
    // Draw the letters over a background at 73 percent opacity.
    let bitmaps = bitmaps("Ag|", Antialias::Subpixel);
    let background = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 186,
    };
    let scene = scene(line(&bitmaps, 4, WHITE), background);
    let frame = renderer().draw(&scene).unwrap();
    // Color and alpha follow the reference, and a covered pixel turns
    // more opaque than the background.
    assert_close(&frame, &scene);
    assert!(frame.pixels.chunks(4).any(|p| p[3] > 186));
}

// Exercises contrast and gamma correction in both modes.
// Simulates DirectWrite's defaults, gamma 1.8 with contrast 1.0 for
// grayscale and 0.5 for subpixel text, on dark text over a light
// background, where the contrast applies in full; on Guake's white text
// over an opaque and a translucent dark background, where only the gamma
// does; on mid-gray text, where the contrast applies in part; and on
// translucent dark text; compared with Windows Terminal's formulas
// computed on the CPU.
#[test]
fn corrects_contrast_and_gamma_like_the_reference() {
    let dark_glass = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 186,
    };
    let faded = Rgba {
        r: 0x30,
        g: 0x30,
        b: 0x30,
        a: 0x80,
    };
    let gray = Rgba::opaque(0xa0, 0xa0, 0xa0);
    for (antialias, contrast) in [(Antialias::Gray, 1.0), (Antialias::Subpixel, 0.5)] {
        let mut renderer = renderer_with(Correction {
            gamma: 1.8,
            contrast,
        });
        let blend = Blend {
            contrast: f64::from(contrast),
            ratios: DIRECTWRITE_RATIOS,
        };
        let bitmaps = bitmaps("Ag|", antialias);
        for (foreground, background) in [
            (DARK, LIGHT),
            (WHITE, DARK),
            (WHITE, dark_glass),
            (gray, DARK),
            (faded, LIGHT),
        ] {
            // Draw the letters with the correction on.
            let scene = scene(line(&bitmaps, 4, foreground), background);
            let frame = renderer.draw(&scene).unwrap();
            // Every channel is within one step of the corrected reference,
            // and the correction changed the text.
            assert_blended(&frame, &scene, &blend);
            assert_ne!(frame.pixels, reference(&scene, &PLAIN));
        }
    }
}

// Exercises a correction the renderer cannot apply.
// Simulates a gamma past the end of DirectWrite's table.
#[test]
fn refuses_a_correction_out_of_range() {
    // The renderer is not created.
    let options = RendererOptions {
        software: true,
        correction: Correction {
            gamma: 3.0,
            contrast: 0.0,
        },
    };
    let error = Renderer::new(options).err().unwrap();
    assert_eq!(error.kind(), BAD_CORRECTION);
}

// Exercises the order of a scene that mixes both formats.
// Simulates grayscale and subpixel glyphs drawn over each other, which
// must blend in scene order as cairo blends them.
#[test]
fn keeps_scene_order_across_formats() {
    // A grayscale A, a subpixel A on top of it, and a grayscale A again.
    let gray = bitmaps("A", Antialias::Gray);
    let lcd = bitmaps("A", Antialias::Subpixel);
    let mut glyphs = line(&gray, 10, Rgba::opaque(255, 0, 0));
    glyphs.extend(line(&lcd, 11, Rgba::opaque(0, 255, 0)));
    glyphs.extend(line(&gray, 12, Rgba::opaque(0, 0, 255)));
    let scene = scene(glyphs, DARK);
    // The result matches blending them one after the other.
    assert_close(&renderer().draw(&scene).unwrap(), &scene);
}

// Exercises glyphs at the edges of the frame and empty glyphs.
// Simulates a line scrolled partly out of view and the space glyph.
#[test]
fn clips_glyphs_at_the_edges() {
    // Letters cut by the left, top and right edges, and an empty bitmap.
    let bitmaps = bitmaps("Ag|", Antialias::Gray);
    let empty = Bitmap::empty(Format::Gray);
    let mut glyphs = line(&bitmaps, -6, WHITE);
    glyphs.extend(line(&bitmaps, WIDTH as i32 - 12, WHITE));
    glyphs.push(Glyph {
        x: 20,
        y: -10,
        key: None,
        bitmap: &bitmaps[0],
        color: WHITE,
    });
    glyphs.push(Glyph {
        x: 5,
        y: 5,
        key: None,
        bitmap: &empty,
        color: WHITE,
    });
    let scene = scene(glyphs, DARK);
    // Only the visible parts are drawn.
    assert_close(&renderer().draw(&scene).unwrap(), &scene);
}

// Exercises the glyph atlas limit.
// Simulates more distinct large glyphs than one atlas holds.
#[test]
fn reports_a_full_atlas() {
    // Forty distinct 200x200 bitmaps do not fit in a 1024x1024 atlas.
    let bitmaps: Vec<Bitmap> = (0..40)
        .map(|i| Bitmap {
            format: Format::Gray,
            width: 200,
            height: 200,
            left: 0,
            top: 0,
            data: vec![i as u8; 200 * 200],
        })
        .collect();
    let glyphs = bitmaps
        .iter()
        .map(|bitmap| Glyph {
            x: 0,
            y: 0,
            key: None,
            bitmap,
            color: WHITE,
        })
        .collect();
    let scene = scene(glyphs, DARK);
    let full = renderer().draw(&scene).err().unwrap();
    assert_eq!(full.kind(), ATLAS_FULL);
}

// Exercises scenes the GPU cannot hold.
// Simulates a window without a size yet, and one wider than the GPU's
// largest texture.
#[test]
fn refuses_scenes_it_cannot_draw() {
    let mut renderer = renderer();
    // A zero-sized scene is an error, not a crash.
    let empty = Scene {
        width: 0,
        height: 10,
        background: DARK,
        glyphs: Vec::new(),
        ..Default::default()
    };
    let error = renderer.draw(&empty).err().unwrap();
    assert_eq!(error.kind(), EMPTY_SCENE);
    // So is one past the device's limit.
    let wide = Scene {
        width: renderer.max_size() + 1,
        height: 10,
        background: DARK,
        glyphs: Vec::new(),
        ..Default::default()
    };
    let error = renderer.draw(&wide).err().unwrap();
    assert_eq!(error.kind(), TOO_LARGE);
}

// Exercises a scene wider than wgpu's lowest default limit.
// Simulates a band across a 2560 px wide monitor.
#[test]
fn draws_a_scene_as_wide_as_a_monitor() {
    let mut renderer = renderer();
    let bitmaps = bitmaps("A", Antialias::Gray);
    let scene = Scene {
        width: 2560,
        height: 24,
        background: DARK,
        glyphs: line(&bitmaps, 2500, WHITE),
        ..Default::default()
    };
    let frame = renderer.draw(&scene).unwrap();
    assert_eq!(frame.pixels.len(), 2560 * 24 * 4);
}
