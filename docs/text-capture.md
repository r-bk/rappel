# Capturing reference screenshots

`rappel-textlab compare` measures rappel's text against a screenshot of
Guake or Ptyxis on the same desktop. This is how to take the screenshots it
reads. Screenshots stay outside the repository.

## Before the first shot

- Settings, Displays: scale 100%.
- Record the font settings the shots are taken with:
  `gsettings list-recursively org.gnome.desktop.interface | grep -E 'font|text-scaling'`.
  `text-scaling-factor` must be 1.0 and `font-hinting` 'slight': `shot`
  draws only those. Give `shot` the antialiasing and the subpixel order
  with `--aa` and `--rgba`.
- Night Light off.
- Make a folder outside the repository for the shots, for example
  `../rappel-refs`.

The sample script clears the terminal, hides the cursor and prints the
sample. Press Enter in the terminal when the shot is taken.

## Guake, at scale 100% only

Guake runs under Xwayland on GNOME, and X11 clients draw at a whole-number
scale
([mutter schema](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/data/org.gnome.mutter.wayland.gschema.xml.in)),
so at other scales mutter stretches Guake's text rather than Guake drawing
it.

1. Keep the font as Ubuntu Mono 13 and the palette as it is.
2. Make the background opaque in Guake's preferences.
3. Open Guake and run `crates/rappel-textlab/fixtures/sample.sh` from the
   repository.
4. Press Alt+Print with Guake focused, and save the shot as
   `guake-ubuntu-mono-13-x100-opaque.png`.
5. Set the transparency back to 73, run the script again, and save
   `guake-ubuntu-mono-13-x100-translucent.png`.

## Ptyxis

1. In Ptyxis's preferences, set the custom font to Ubuntu Mono 13 and the
   profile's opacity to 100%.
2. Run the sample script, press Alt+Print, and save
   `ptyxis-ubuntu-mono-13-x100.png`.
3. Set the font to Ubuntu Sans Mono 11 and save
   `ptyxis-ubuntu-sans-mono-11-x100.png`.
4. Set the font back to Ubuntu Mono 13. Switch the display to 125% and save
   `ptyxis-ubuntu-mono-13-x125.png`; then to 200% and save
   `ptyxis-ubuntu-mono-13-x200.png`. Return to 100%.

## Comparing

`compare` prints the colors it finds in the reference, alpha included;
pass them to `shot` and compare again when they differ from the ones used.
Guake's palette here is white on black. For the opaque Guake shot:

```sh
cargo run --release -p rappel-textlab -- shot --font "Ubuntu Mono" --size 13 \
    --aa subpixel --fg ffffff --bg 000000 --out ../rappel-refs/ours-guake.png
cargo run --release -p rappel-textlab -- compare \
    ../rappel-refs/guake-ubuntu-mono-13-x100-opaque.png \
    ../rappel-refs/ours-guake.png --out ../rappel-refs/guake
```

For the translucent Guake shot, add the alpha that `compare` prints to the
background, for example `--bg 000000ba`.

For Ptyxis, use `--aa gray` and the palette's colors. At 125% and 200% GTK 4
measures cells at scale 1 and places glyphs on quarter pixels, so use the
`gtk4` layout:

```sh
cargo run --release -p rappel-textlab -- shot --font "Ubuntu Mono" --size 13 \
    --aa gray --layout gtk4 --scale 1.25 --fg RRGGBB --bg RRGGBB \
    --out ../rappel-refs/ours-ptyxis-x125.png
cargo run --release -p rappel-textlab -- shot --font "Ubuntu Mono" --size 13 \
    --aa gray --layout gtk4 --scale 2 --fg RRGGBB --bg RRGGBB \
    --out ../rappel-refs/ours-ptyxis-x200.png
```

Add `--raster skrifa` to measure the second rasterizer. To measure contrast
and gamma correction (vision 10.3), add DirectWrite's defaults:
`--gpu --gamma 1.8 --contrast 1` with `--aa gray`, and
`--gpu --gamma 1.8 --contrast 0.5` with `--aa subpixel`. `montage.png` in
the output folder shows the reference, rappel's text and their difference,
amplified four times.

`bench` times one GPU adapter per run, so that each start-up is cold: run it
once with `--adapter hardware` and once with `--adapter software`.
