use rappel_linux::{Antialiasing, Desktop, Hinting};
use rappel_text::{
    Antialias, Discovery, FontDescription, FontQuery, FontSize, HintStyle, Match, RasterKind,
    Slant, SubpixelOrder, Weight,
};
use rappel_ui::{FontSpec, Fonts};

use crate::settings::{FONT_SIZES, FontSetting};

const DPI: f64 = 96.0;
const MONOSPACE: &str = "Monospace";
const SANS: &str = "Sans";
const POINTS: f64 = 12.0;
const BOLDENING: u16 = 300;

pub fn terminal(desktop: &Desktop, setting: &FontSetting, subpixel: bool) -> FontSpec {
    let mut description = FontDescription::parse(&desktop.monospace_font);
    if let Some(name) = &setting.name {
        description = FontDescription {
            family: name.family.clone().or(description.family),
            weight: name.weight,
            slant: name.slant,
            size: name.size.or(description.size),
        };
    }
    let dpi = DPI * desktop.text_scaling;
    let regular = description.weight.min(Weight(Weight::MAX.0 - BOLDENING));
    let spec = FontSpec {
        family: description.family.unwrap_or_else(|| MONOSPACE.to_owned()),
        points: setting
            .size
            .unwrap_or_else(|| points(description.size, dpi)),
        dpi,
        regular,
        bold: Weight(regular.0 + BOLDENING),
        antialias: antialias(desktop, subpixel),
        hint_style: hint_style(desktop.hinting),
    };
    rendered(desktop, spec, subpixel)
}

pub fn interface(desktop: &Desktop, subpixel: bool) -> FontSpec {
    let description = FontDescription::parse(&desktop.font);
    let dpi = DPI * desktop.text_scaling;
    let spec = FontSpec {
        family: description.family.unwrap_or_else(|| SANS.to_owned()),
        points: points(description.size, dpi),
        dpi,
        regular: description.weight,
        bold: Weight::BOLD,
        antialias: antialias(desktop, subpixel),
        hint_style: hint_style(desktop.hinting),
    };
    rendered(desktop, spec, subpixel)
}

pub fn fallback(desktop: &Desktop) -> Desktop {
    let defaults = Desktop::default();
    Desktop {
        font: defaults.font,
        monospace_font: defaults.monospace_font,
        ..desktop.clone()
    }
}

pub fn set_up(
    spec: &FontSpec,
    raster: RasterKind,
    scale: f64,
) -> Result<Fonts, rappel_text::Error> {
    let mut fonts = Fonts::new(spec, raster)?;
    fonts.cell(scale)?;
    Ok(fonts)
}

pub fn set_up_or(
    wanted: FontSpec,
    fallback: &FontSpec,
    raster: RasterKind,
) -> Result<(Fonts, Option<FontSpec>), rappel_text::Error> {
    match set_up(&wanted, raster, 1.0) {
        Ok(fonts) => Ok((fonts, None)),
        Err(error) => {
            tracing::warn!(
                %error,
                family = wanted.family,
                points = wanted.points,
                fallback = fallback.family,
                "rappel cannot draw a font of the desktop, so it takes the default font in its place"
            );
            Ok((set_up(fallback, raster, 1.0)?, Some(wanted)))
        }
    }
}

pub fn change(
    fonts: &mut Fonts,
    refused: &mut Option<FontSpec>,
    wanted: FontSpec,
    raster: RasterKind,
    scale: f64,
) -> bool {
    if wanted == *fonts.spec() || refused.as_ref() == Some(&wanted) {
        return false;
    }
    match set_up(&wanted, raster, scale) {
        Ok(new) => {
            *fonts = new;
            *refused = None;
            true
        }
        Err(error) => {
            tracing::warn!(
                %error,
                family = wanted.family,
                points = wanted.points,
                "rappel cannot draw the new font, so it keeps the font it draws"
            );
            *refused = Some(wanted);
            false
        }
    }
}

fn points(size: Option<FontSize>, dpi: f64) -> f64 {
    let points = match size {
        Some(FontSize::Points(points)) => points,
        Some(FontSize::Pixels(pixels)) => pixels * 72.0 / dpi,
        None => POINTS,
    };
    if FONT_SIZES.contains(&points) {
        return points;
    }
    let kept = points.clamp(*FONT_SIZES.start(), *FONT_SIZES.end());
    tracing::info!(
        points,
        kept,
        "the size of a font name is out of range, so rappel takes the nearest size in range"
    );
    kept
}

fn rendered(desktop: &Desktop, spec: FontSpec, subpixel: bool) -> FontSpec {
    if !desktop.plasma {
        return spec;
    }
    let query = FontQuery {
        family: spec.family.clone(),
        weight: spec.regular,
        slant: Slant::Roman,
        points: spec.points,
        dpi: spec.dpi,
        hint_style: spec.hint_style,
    };
    match Discovery::new().and_then(|discovery| discovery.best(&query)) {
        Ok(found) => matched(spec, &found, subpixel),
        Err(_) => spec,
    }
}

fn matched(spec: FontSpec, found: &Match, subpixel: bool) -> FontSpec {
    FontSpec {
        antialias: match found.subpixel_order {
            Some(order) if subpixel => Antialias::Subpixel(order),
            _ => Antialias::Gray,
        },
        hint_style: found.hint_style.unwrap_or(spec.hint_style),
        ..spec
    }
}

fn antialias(desktop: &Desktop, subpixel: bool) -> Antialias {
    match desktop.antialiasing {
        Antialiasing::None => Antialias::None,
        Antialiasing::Rgba if subpixel => Antialias::Subpixel(match desktop.subpixel_order {
            rappel_linux::SubpixelOrder::Rgb => SubpixelOrder::Rgb,
            rappel_linux::SubpixelOrder::Bgr => SubpixelOrder::Bgr,
            rappel_linux::SubpixelOrder::Vrgb => SubpixelOrder::Vrgb,
            rappel_linux::SubpixelOrder::Vbgr => SubpixelOrder::Vbgr,
        }),
        Antialiasing::Grayscale | Antialiasing::Rgba => Antialias::Gray,
    }
}

fn hint_style(hinting: Hinting) -> HintStyle {
    match hinting {
        Hinting::None => HintStyle::None,
        Hinting::Slight => HintStyle::Slight,
        Hinting::Medium => HintStyle::Medium,
        Hinting::Full => HintStyle::Full,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use rappel_text::Candidate;

    use super::*;

    fn desktop(monospace: &str) -> Desktop {
        Desktop {
            monospace_font: monospace.to_owned(),
            ..Desktop::default()
        }
    }

    // Exercises the font of the terminal at rappel's and Ubuntu's defaults.
    // Simulates the two monospace fonts with the other settings at GNOME's
    // defaults, as GTK 3 turns them into cairo's options.
    #[test]
    fn takes_the_desktops_monospace_font() {
        // The default: the first of the fonts of Ubuntu and GNOME and the
        // machine's monospace font that is there, at 11 points, grayscale,
        // slight hinting.
        let spec = terminal(&Desktop::default(), &FontSetting::default(), true);
        assert_eq!(
            spec,
            FontSpec {
                family: "Ubuntu Sans Mono,Adwaita Mono,Monospace".to_owned(),
                points: 11.0,
                dpi: 96.0,
                regular: Weight::REGULAR,
                bold: Weight::BOLD,
                antialias: Antialias::Gray,
                hint_style: HintStyle::Slight,
            }
        );
        // Ubuntu's: Ubuntu Sans Mono 11, subpixel in the RGB order.
        let ubuntu = Desktop {
            antialiasing: Antialiasing::Rgba,
            ..desktop("Ubuntu Sans Mono 11")
        };
        let spec = terminal(&ubuntu, &FontSetting::default(), true);
        assert_eq!(spec.family, "Ubuntu Sans Mono");
        assert_eq!(spec.antialias, Antialias::Subpixel(SubpixelOrder::Rgb));
    }

    // Exercises the size, the weights and the family of the terminal font.
    // Simulates a larger text size in Settings, a font name with a weight,
    // one in pixels, one without a family or a size, names with sizes out
    // of the range of config.kdl, and the font group of config.kdl.
    #[test]
    fn sizes_and_weighs_the_font_as_vte_does() {
        let none = FontSetting::default();
        // The text scaling factor raises the dpi, as GNOME raises Xft/DPI.
        let large = Desktop {
            text_scaling: 1.5,
            ..Desktop::default()
        };
        assert_eq!(terminal(&large, &none, true).dpi, 144.0);
        // Bold is 300 heavier than the weight of the name, which stays at
        // 700 at most.
        let light = terminal(&desktop("JetBrains Mono Light 10"), &none, true);
        assert_eq!((light.regular, light.bold), (Weight(300), Weight(600)));
        let heavy = terminal(&desktop("Iosevka Heavy 10"), &none, true);
        assert_eq!((heavy.regular, heavy.bold), (Weight(700), Weight(1000)));
        // A size in pixels keeps its pixels whatever the scaling factor.
        let pixels = Desktop {
            text_scaling: 2.0,
            ..desktop("Mono 24px")
        };
        let spec = terminal(&pixels, &none, true);
        assert_eq!(spec.points * spec.dpi / 72.0, 24.0);
        // Without a family or a size, Monospace at fontconfig's 12 points.
        let bare = terminal(&desktop("Bold"), &none, true);
        assert_eq!((bare.family.as_str(), bare.points), ("Monospace", 12.0));
        // A size out of the range of config.kdl takes the nearest end.
        assert_eq!(terminal(&desktop("Mono 0.5"), &none, true).points, 1.0);
        assert_eq!(terminal(&desktop("Mono 1000"), &none, true).points, 200.0);
        assert_eq!(terminal(&desktop("Mono 4000px"), &none, true).points, 200.0);
        // The font group overrides the family and the size, which the
        // scaling factor still multiplies.
        let setting = FontSetting {
            name: Some(FontDescription::parse("Ubuntu Mono")),
            size: Some(13.0),
        };
        let spec = terminal(&large, &setting, true);
        assert_eq!(
            (spec.family.as_str(), spec.points, spec.dpi),
            ("Ubuntu Mono", 13.0, 144.0)
        );
    }

    // Exercises the font name of the font group over the desktop's.
    // Simulates Ubuntu Mono Medium on Ubuntu, Ubuntu Mono on a desktop
    // whose monospace font is bold, a name with a size with and without
    // the size setting, a name with a size out of range, and a name of a
    // weight alone.
    #[test]
    fn merges_the_font_name_over_the_desktops() {
        let named = |name, size| FontSetting {
            name: Some(FontDescription::parse(name)),
            size,
        };
        let ubuntu = desktop("Ubuntu Sans Mono 11");
        // The family and the weight of the name, at the desktop's size.
        let spec = terminal(&ubuntu, &named("Ubuntu Mono Medium", None), true);
        assert_eq!(
            (spec.family.as_str(), spec.points, spec.regular, spec.bold),
            ("Ubuntu Mono", 11.0, Weight(500), Weight(800))
        );
        // A name without a weight is regular, whatever the desktop's.
        let bold = desktop("Adwaita Mono Bold 11");
        let spec = terminal(&bold, &named("Ubuntu Mono", None), true);
        assert_eq!((spec.regular, spec.bold), (Weight::REGULAR, Weight::BOLD));
        // The size of the name, unless the size setting gives one.
        let sized = named("Ubuntu Mono 13", None);
        assert_eq!(terminal(&ubuntu, &sized, true).points, 13.0);
        let both = named("Ubuntu Mono 13", Some(14.0));
        assert_eq!(terminal(&ubuntu, &both, true).points, 14.0);
        // A size of the name out of range takes the nearest end.
        let huge = named("Ubuntu Mono 500", None);
        assert_eq!(terminal(&ubuntu, &huge, true).points, 200.0);
        // A weight alone keeps the desktop's family.
        let spec = terminal(&ubuntu, &named("Medium", None), true);
        assert_eq!(
            (spec.family.as_str(), spec.regular),
            ("Ubuntu Sans Mono", Weight(500))
        );
    }

    // Exercises the interface font of the strip and the About window.
    // Simulates the default font at a larger text size, with
    // subpixel text and full hinting on the desktop, a GPU that cannot
    // blend subpixel text, a light interface font, and a name without a
    // family.
    #[test]
    fn takes_the_desktops_interface_font() {
        // The family, the size and the weight of font-name, with bold at
        // libadwaita's bold title, at the dpi of the terminal font, in the
        // antialiasing and the hinting of the desktop, as the terminal font.
        let large = Desktop {
            text_scaling: 1.25,
            antialiasing: Antialiasing::Rgba,
            hinting: Hinting::Full,
            ..Desktop::default()
        };
        let spec = interface(&large, true);
        assert_eq!(
            spec,
            FontSpec {
                family: "Ubuntu Sans,Adwaita Sans".to_owned(),
                points: 11.0,
                dpi: 120.0,
                regular: Weight::REGULAR,
                bold: Weight::BOLD,
                antialias: Antialias::Subpixel(SubpixelOrder::Rgb),
                hint_style: HintStyle::Full,
            }
        );
        // A GPU without dual-source blending draws it in gray.
        assert_eq!(interface(&large, false).antialias, Antialias::Gray);
        // A light font keeps its weight, and its bold stays at 700.
        let light = Desktop {
            font: "Ubuntu Sans Light 10".to_owned(),
            ..Desktop::default()
        };
        let spec = interface(&light, true);
        assert_eq!((spec.regular, spec.bold), (Weight(300), Weight::BOLD));
        // Without a family, Sans.
        let bare = Desktop {
            font: "12".to_owned(),
            ..Desktop::default()
        };
        assert_eq!(interface(&bare, true).family, "Sans");
    }

    // Exercises the antialiasing and the hinting of the terminal font.
    // Simulates every value of font-antialiasing and font-hinting, each
    // subpixel order, and a GPU that cannot blend subpixel text.
    #[test]
    fn draws_as_the_desktop_asks() {
        let none = FontSetting::default();
        let with = |antialiasing, subpixel_order, hinting| Desktop {
            antialiasing,
            subpixel_order,
            hinting,
            ..Desktop::default()
        };
        let rgb = rappel_linux::SubpixelOrder::Rgb;
        // Each value of font-antialiasing.
        for (antialiasing, expected) in [
            (Antialiasing::None, Antialias::None),
            (Antialiasing::Grayscale, Antialias::Gray),
            (Antialiasing::Rgba, Antialias::Subpixel(SubpixelOrder::Rgb)),
        ] {
            let spec = terminal(&with(antialiasing, rgb, Hinting::Slight), &none, true);
            assert_eq!(spec.antialias, expected);
        }
        // Each subpixel order.
        for (order, expected) in [
            (rappel_linux::SubpixelOrder::Bgr, SubpixelOrder::Bgr),
            (rappel_linux::SubpixelOrder::Vrgb, SubpixelOrder::Vrgb),
            (rappel_linux::SubpixelOrder::Vbgr, SubpixelOrder::Vbgr),
        ] {
            let spec = terminal(
                &with(Antialiasing::Rgba, order, Hinting::Slight),
                &none,
                true,
            );
            assert_eq!(spec.antialias, Antialias::Subpixel(expected));
        }
        // A GPU without dual-source blending draws subpixel text in gray.
        let spec = terminal(
            &with(Antialiasing::Rgba, rgb, Hinting::Slight),
            &none,
            false,
        );
        assert_eq!(spec.antialias, Antialias::Gray);
        // Each value of font-hinting.
        for (hinting, expected) in [
            (Hinting::None, HintStyle::None),
            (Hinting::Slight, HintStyle::Slight),
            (Hinting::Medium, HintStyle::Medium),
            (Hinting::Full, HintStyle::Full),
        ] {
            let spec = terminal(&with(Antialiasing::Grayscale, rgb, hinting), &none, true);
            assert_eq!(spec.hint_style, expected);
        }
    }

    // Exercises how rappel draws text on Plasma, where fontconfig decides.
    // Simulates the match of a font on Kubuntu, whose rules ask for
    // subpixels, one after the user turned them off and hinting to full, and
    // one that no rule touches.
    #[test]
    fn draws_text_on_plasma_as_fontconfig_says() {
        let found = |subpixel_order, hint_style| Match {
            subpixel_order,
            hint_style,
            ..Match::unmatched(Candidate {
                family: "Hack".to_owned(),
                style: "Regular".to_owned(),
                path: PathBuf::from("/fonts/Hack-Regular.ttf"),
                index: 0,
            })
        };
        let options = |found: &Match, subpixel| {
            let spec = matched(FontSpec::new("Hack", 10.0), found, subpixel);
            (spec.antialias, spec.hint_style)
        };
        // The subpixel order and the hint style are those of the match.
        let kubuntu = found(Some(SubpixelOrder::Bgr), Some(HintStyle::Medium));
        assert_eq!(
            options(&kubuntu, true),
            (Antialias::Subpixel(SubpixelOrder::Bgr), HintStyle::Medium)
        );
        // A GPU without dual-source blending draws gray.
        assert_eq!(options(&kubuntu, false).0, Antialias::Gray);
        // No subpixel order draws gray too, and no hint style keeps the
        // one that rappel asked for.
        let off = found(None, Some(HintStyle::Full));
        assert_eq!(options(&off, true), (Antialias::Gray, HintStyle::Full));
        assert_eq!(
            options(&found(None, None), true),
            (Antialias::Gray, HintStyle::Slight)
        );
    }

    // Exercises the terminal font while the desktop names none.
    // Simulates a machine with neither Ubuntu's nor GNOME's font, by fonts
    // that no machine has in their place.
    #[test]
    fn draws_a_monospace_font_without_those_of_ubuntu_and_gnome() {
        let raster = RasterKind::default();
        let mut spec = terminal(&Desktop::default(), &FontSetting::default(), false);
        spec.family = spec
            .family
            .replace("Ubuntu Sans Mono", "No Such Font")
            .replace("Adwaita Mono", "No Such Font Either");
        assert_eq!(spec.family, "No Such Font,No Such Font Either,Monospace");
        let mut fonts = set_up(&spec, raster, 1.0).unwrap();
        // The cells are those of the machine's monospace font.
        let monospace = FontSpec {
            family: MONOSPACE.to_owned(),
            ..spec
        };
        let mut expected = set_up(&monospace, raster, 1.0).unwrap();
        assert_eq!(fonts.cell(1.0).unwrap(), expected.cell(1.0).unwrap());
    }

    // Exercises the set-up of fonts before rappel takes them.
    // Simulates a font that rappel can draw and one too large to draw, and
    // the desktop that a font that cannot be drawn falls back to.
    #[test]
    fn sets_up_only_fonts_that_it_can_draw() {
        let raster = RasterKind::default();
        // The cells of a font at a usual size can be measured.
        assert!(set_up(&FontSpec::new("monospace", 13.0), raster, 1.0).is_ok());
        // Glyphs far larger than the rasterizer draws cannot.
        assert!(set_up(&FontSpec::new("monospace", 100_000.0), raster, 1.0).is_err());
        // The fallback keeps the desktop's settings with the default fonts.
        let ubuntu = Desktop {
            font: "Ubuntu Sans 11".to_owned(),
            text_scaling: 1.5,
            antialiasing: Antialiasing::Rgba,
            ..desktop("Ubuntu Sans Mono 11")
        };
        let defaults = Desktop::default();
        let fallback = fallback(&ubuntu);
        assert_eq!(
            (fallback.font.as_str(), fallback.monospace_font.as_str()),
            (defaults.font.as_str(), defaults.monospace_font.as_str())
        );
        assert_eq!(
            (fallback.text_scaling, fallback.antialiasing),
            (1.5, Antialiasing::Rgba)
        );
    }

    // Exercises the fonts that rappel keeps when it cannot draw new ones.
    // Simulates a desktop font too large to draw at start, the same font
    // again on a later change of another setting, a font that can be
    // drawn, and another one too large.
    #[test]
    fn keeps_its_fonts_when_it_cannot_draw_new_ones() {
        let raster = RasterKind::default();
        let huge = FontSpec::new("monospace", 100_000.0);
        let usual = FontSpec::new("monospace", 13.0);
        // At start the fallback takes the place of the refused font.
        let (mut fonts, mut refused) = set_up_or(huge.clone(), &usual, raster).unwrap();
        assert_eq!((fonts.spec(), refused.as_ref()), (&usual, Some(&huge)));
        // The refused font is not tried again.
        assert!(!change(&mut fonts, &mut refused, huge.clone(), raster, 1.0));
        // A font that can be drawn replaces the fonts.
        let larger = FontSpec::new("monospace", 14.0);
        assert!(change(
            &mut fonts,
            &mut refused,
            larger.clone(),
            raster,
            1.0
        ));
        assert_eq!((fonts.spec(), refused.as_ref()), (&larger, None));
        // Another font too large leaves the fonts as they are.
        let larger_still = FontSpec::new("monospace", 200_000.0);
        assert!(!change(
            &mut fonts,
            &mut refused,
            larger_still.clone(),
            raster,
            1.0
        ));
        assert_eq!(
            (fonts.spec(), refused.as_ref()),
            (&larger, Some(&larger_still))
        );
    }
}
