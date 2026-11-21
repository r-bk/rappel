use std::time::{Duration, Instant};

use rappel_render::{Renderer, RendererOptions};
#[cfg(feature = "freetype")]
use rappel_text::FreeType;
use rappel_text::{
    Antialias, Face, HintStyle, LcdFilter, RasterKind, Rasterizer, RenderOptions, Skrifa,
    SubpixelOrder,
};
use rappel_ui::Rgba;

use crate::{
    errors::Error,
    sample::Sample,
    shot::{self, Layout, ShotOptions},
};

const ROUNDS: u32 = 20;

fn glyphs(face: &Face) -> Vec<u32> {
    let charmap = face.font().charmap();
    ('!'..='~')
        .filter_map(|ch| charmap.map_unicode(ch).map(|g| g.to_u32()))
        .collect()
}

fn per_glyph(rasterizer: &mut dyn Rasterizer, glyphs: &[u32]) -> Result<Duration, Error> {
    let start = Instant::now();
    for _ in 0..ROUNDS {
        for &glyph in glyphs {
            rasterizer.render(glyph, 0)?;
        }
    }
    Ok(start.elapsed() / (ROUNDS * glyphs.len() as u32).max(1))
}

pub fn bench(
    face: &Face,
    pixels: f64,
    sample: &Sample,
    options: &ShotOptions,
    software: bool,
) -> Result<String, Error> {
    let mut out = String::new();
    let glyphs = glyphs(face);
    for antialias in [Antialias::Gray, Antialias::Subpixel(SubpixelOrder::Rgb)] {
        let render = RenderOptions {
            pixels,
            antialias,
            hint_style: HintStyle::Slight,
            lcd_filter: LcdFilter::Default,
            autohint: false,
            bitmaps: true,
        };
        #[cfg(feature = "freetype")]
        {
            let mut freetype = FreeType::new(face, &render)?;
            out += &format!(
                "glyph {antialias:?}: FreeType {:?}\n",
                per_glyph(&mut freetype, &glyphs)?
            );
        }
        let mut skrifa = Skrifa::new(face, &render)?;
        out += &format!(
            "glyph {antialias:?}: skrifa {:?}\n",
            per_glyph(&mut skrifa, &glyphs)?
        );
    }
    let (width, height, placed) = shot::layout(
        sample,
        &ShotOptions {
            layout: Layout::Device,
            raster: RasterKind::Skrifa,
            ..options.clone()
        },
    )?;
    let glyphs = shot::glyphs(&placed, Rgba::opaque(255, 255, 255));
    let scene = shot::scene((width, height), Rgba::opaque(0, 0, 0), &glyphs);
    let start = Instant::now();
    let mut renderer = match Renderer::new(RendererOptions {
        software,
        ..Default::default()
    }) {
        Ok(renderer) => renderer,
        Err(e) => {
            out += &format!("gpu software={software}: {e}\n");
            return Ok(out);
        }
    };
    let created = start.elapsed();
    out += &format!(
        "gpu {} ({}): start {created:?}",
        renderer.adapter_name(),
        if renderer.is_software() {
            "software"
        } else {
            "hardware"
        },
    );
    for frame in ["first", "next"] {
        let start = Instant::now();
        match renderer.draw(&scene) {
            Ok(_) => out += &format!(", {frame} frame {:?}", start.elapsed()),
            Err(e) => {
                out += &format!(", {frame} frame failed: {e}");
                break;
            }
        }
    }
    out += "\n";
    Ok(out)
}
