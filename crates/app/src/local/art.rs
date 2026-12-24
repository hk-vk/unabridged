//! Square covers for books that came without one, where there is no AppKit
//! (Windows and Linux): found art on a square of its own colour, or a drawn
//! cover. The patterns and colours are local.m's.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::{Arc, LazyLock};

use image::{Rgba, RgbaImage, imageops};
use resvg::{tiny_skia, usvg};

const SIDE: u32 = 1200;

/// Writes `from` as a square PNG. Near-square art fills it; other shapes sit
/// on their average colour, a little deeper, with a soft shadow.
pub(super) fn square(from: &Path, to: &Path) -> bool {
    let Some(art) = std::fs::read(from)
        .ok()
        .and_then(|bytes| image::load_from_memory(&bytes).ok())
    else {
        return false;
    };
    let ratio = f64::from(art.width()) / f64::from(art.height());
    let scale = imageops::FilterType::CatmullRom;
    if (0.92..1.08).contains(&ratio) {
        let art = art.resize_exact(SIDE, SIDE, scale).to_rgba8();
        return save(&art, to);
    }
    let art = art
        .resize(SIDE * 84 / 100, SIDE * 84 / 100, scale)
        .to_rgba8();
    let mut sum = [0u64; 3];
    for pixel in art.pixels() {
        for (total, value) in sum.iter_mut().zip(pixel.0) {
            *total += u64::from(value);
        }
    }
    let count = u64::from(art.width()) * u64::from(art.height());
    let [r, g, b] = sum.map(|total| (total / count * 4 / 5) as u8);
    let (x, y) = ((SIDE - art.width()) / 2, (SIDE - art.height()) / 2);
    // Blurred small, then enlarged: the same soft edge for far less work.
    const SMALL: u32 = 8;
    let side = SIDE / SMALL;
    let mut shadow = RgbaImage::new(side, side);
    let block = RgbaImage::from_pixel(
        art.width() / SMALL,
        art.height() / SMALL,
        Rgba([0, 0, 0, 115]),
    );
    imageops::replace(
        &mut shadow,
        &block,
        i64::from(x / SMALL),
        i64::from((y + 14) / SMALL),
    );
    let shadow = imageops::resize(
        &imageops::blur(&shadow, 22. / SMALL as f32),
        SIDE,
        SIDE,
        imageops::FilterType::Triangle,
    );
    let mut square = RgbaImage::from_pixel(SIDE, SIDE, Rgba([r, g, b, 255]));
    imageops::overlay(&mut square, &shadow, 0, 0);
    imageops::overlay(&mut square, &art, i64::from(x), i64::from(y));
    save(&square, to)
}

fn save(image: &RgbaImage, to: &Path) -> bool {
    // The name ends in ".image", so the format has to be given.
    image.save_with_format(to, image::ImageFormat::Png).is_ok()
}

struct Scheme {
    field: &'static str,
    deep: &'static str,
    ink: &'static str,
    accent: &'static str,
}

const fn scheme(
    field: &'static str,
    deep: &'static str,
    ink: &'static str,
    accent: &'static str,
) -> Scheme {
    Scheme {
        field,
        deep,
        ink,
        accent,
    }
}

const SCHEMES: [Scheme; 10] = [
    scheme("#22314f", "#141d33", "#f4eee1", "#e8b04b"), // ink blue, saffron
    scheme("#1f4034", "#12271f", "#f2ecdc", "#d9c27a"), // forest, brass
    scheme("#5a2323", "#381414", "#f6e9dc", "#f0a37a"), // oxblood, apricot
    scheme("#3d2747", "#24152b", "#f4e9f0", "#e79bc1"), // plum, rose
    scheme("#173f44", "#0c2629", "#eef3ee", "#f2cf5b"), // teal, yellow
    scheme("#2c3038", "#1a1d23", "#f1eee8", "#ff7a59"), // slate, coral
    scheme("#7a4e17", "#4e300a", "#fbf3e2", "#f6d28b"), // ochre, sand
    scheme("#4b5a47", "#2e392c", "#f3f0e3", "#d8e3b0"), // sage, lime
    scheme("#13224a", "#0a132c", "#edf2f7", "#86d3c8"), // navy, mint
    scheme("#7b3317", "#4d1c0a", "#fbefe3", "#f5c9a0"), // rust, peach
];

/// xorshift, so the same seed always draws the same cover.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        let mut x = if self.0 == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            self.0
        };
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The art in the top part of the cover, as SVG. The text sits below it.
fn pattern(scheme: &Scheme, random: &mut Random) -> String {
    let Scheme {
        field,
        deep,
        ink,
        accent,
    } = scheme;
    let side = f64::from(SIDE);
    let floor = side * 0.54;
    let mut svg = String::new();
    // Writing to a String can't fail.
    let _ = match random.next() % 5 {
        // Rings from a corner.
        0 => {
            let x = if random.unit() < 0.5 { 0.1 } else { 0.9 } * side;
            (1..=9).try_for_each(|i| {
                write!(
                    svg,
                    r#"<circle cx="{x}" cy="60" r="{}" fill="none" stroke="{accent}" stroke-width="14" stroke-opacity="{}"/>"#,
                    i * 70,
                    0.85 - f64::from(i) * 0.08
                )
            })
        }
        // A sun over a striped horizon.
        1 => {
            let r = side * (0.16 + random.unit() * 0.06);
            let x = side * (0.3 + random.unit() * 0.4);
            let y = floor - side * 0.2;
            let _ = write!(
                svg,
                r#"<circle cx="{x}" cy="{y}" r="{r}" fill="{accent}" fill-opacity="0.95"/>"#
            );
            (0..6).try_for_each(|i| {
                write!(
                    svg,
                    r#"<rect y="{}" width="1200" height="{}" fill="{deep}"/>"#,
                    y + r * 0.1 + f64::from(i) * 34.,
                    8 + i * 6
                )
            })
        }
        // Dots that grow toward one side.
        2 => {
            let gap = side / 9.;
            let right = random.unit() < 0.5;
            (0..45).try_for_each(|i| {
                let (row, col) = (i / 9, i % 9);
                let t = f64::from(if right { col } else { 8 - col }) / 8.;
                write!(
                    svg,
                    r#"<circle cx="{}" cy="{}" r="{}" fill="{accent}" fill-opacity="{}"/>"#,
                    gap * (f64::from(col) + 0.5),
                    gap * (f64::from(row) + 0.6),
                    6. + t * t * gap * 0.42,
                    0.35 + t * 0.6
                )
            })
        }
        // Diagonal bands.
        3 => {
            let angle = if random.unit() < 0.5 { 36 } else { -36 };
            let _ = write!(
                svg,
                r#"<clipPath id="top"><rect width="1200" height="{floor}"/></clipPath><g clip-path="url(#top)"><g transform="translate(600 {}) rotate({angle})">"#,
                floor / 2.
            );
            let _ = (-7..=7).try_for_each(|i| {
                let (fill, opacity, height) = if i % 3 == 0 {
                    (accent, 0.9, 38)
                } else {
                    (ink, 0.07, 60)
                };
                write!(
                    svg,
                    r#"<rect x="-1200" y="{}" width="2400" height="{height}" fill="{fill}" fill-opacity="{opacity}"/>"#,
                    i * 90
                )
            });
            write!(svg, "</g></g>")
        }
        // Stacked arcs, like a rising half-sun.
        _ => {
            let x = side * (0.25 + random.unit() * 0.5);
            let y = floor - side * 0.02;
            let _ = write!(
                svg,
                r#"<clipPath id="top"><rect width="1200" height="{y}"/></clipPath><g clip-path="url(#top)">"#
            );
            let _ = (1..=6).rev().try_for_each(|i| {
                let (fill, opacity) = if i % 2 == 1 {
                    (accent, 0.9)
                } else {
                    (field, 1.)
                };
                write!(
                    svg,
                    r#"<circle cx="{x}" cy="{y}" r="{}" fill="{fill}" fill-opacity="{opacity}"/>"#,
                    i * 80
                )
            });
            write!(svg, "</g>")
        }
    };
    svg
}

/// The app's own fonts, then the system's for scripts they don't cover.
static FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
    let mut fonts = usvg::fontdb::Database::new();
    fonts.load_font_data(
        include_bytes!("../../../../assets/fonts/literata/Literata-Regular.ttf").to_vec(),
    );
    fonts
        .load_font_data(include_bytes!("../../../../assets/fonts/allo/Allo-SemiBold.otf").to_vec());
    fonts.load_system_fonts();
    Arc::new(fonts)
});

const TITLE: &str = r#"font-family="Literata""#;
const AUTHOR: &str = r#"font-family="Allo" font-weight="600" letter-spacing="4""#;

fn tree(svg: &str) -> Option<usvg::Tree> {
    let options = usvg::Options {
        fontdb: FONTS.clone(),
        ..Default::default()
    };
    usvg::Tree::from_str(
        &format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="1200">{svg}</svg>"#
        ),
        &options,
    )
    .ok()
}

fn text(content: &str, style: &str, size: f64, y: f64, fill: &str) -> String {
    let content = content
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;");
    format!(r#"<text x="96" y="{y}" font-size="{size}" fill="{fill}" {style}>{content}</text>"#)
}

fn width(content: &str, style: &str, size: f64) -> f64 {
    tree(&text(content, style, size, 600., "#000"))
        .map_or(0., |tree| f64::from(tree.root().abs_bounding_box().width()))
}

const LINE: f64 = 1200. - 2. * 96.;

/// Cuts `content` to one line, ending in "…" when it doesn't fit.
fn fit(content: &str, style: &str, size: f64) -> String {
    if width(content, style, size) <= LINE {
        return content.to_owned();
    }
    let mut kept: Vec<char> = content.chars().collect();
    while !kept.is_empty() {
        // Drop about as much as is over, at least one letter.
        let line = format!("{}…", kept.iter().collect::<String>().trim_end());
        let over = width(&line, style, size) / LINE;
        if over <= 1. {
            return line;
        }
        let keep = (kept.len() as f64 / over) as usize;
        kept.truncate(keep.min(kept.len() - 1));
    }
    String::new()
}

/// The title's lines and their size: the largest that fits `height`.
fn title_lines(title: &str, height: f64) -> (Vec<String>, f64) {
    const LEADING: f64 = 1.12;
    // Widths grow with the size, so each word is measured once.
    let words: Vec<(&str, f64)> = title
        .split_whitespace()
        .map(|word| (word, width(word, TITLE, 100.) / 100.))
        .collect();
    let wrap = |size: f64| {
        let mut lines: Vec<(String, f64)> = Vec::new();
        for (word, wide) in &words {
            match lines.last_mut() {
                Some((line, used)) if (*used + 0.28 + wide) * size <= LINE => {
                    line.push(' ');
                    line.push_str(word);
                    *used += 0.28 + wide;
                }
                _ => lines.push(((*word).to_owned(), *wide)),
            }
        }
        lines
    };
    let mut size = 136.;
    let mut lines = wrap(size);
    while size > 56.
        && (lines.len() as f64 * size * LEADING > height
            || lines.iter().any(|(_, used)| used * size > LINE))
    {
        size -= 6.;
        lines = wrap(size);
    }
    let most = ((height / (size * LEADING)) as usize).max(1);
    let cut = lines.len() > most;
    lines.truncate(most);
    let last = lines.len().saturating_sub(1);
    let lines = lines
        .into_iter()
        .enumerate()
        .map(|(i, (line, _))| {
            let line = if cut && i == last {
                format!("{line}…")
            } else {
                line
            };
            fit(&line, TITLE, size)
        })
        .collect();
    (lines, size * LEADING)
}

/// Draws a cover: a pattern and colours picked by `seed`, the title in serif
/// and the author in capitals. Writes a square PNG.
pub(super) fn draw(title: &str, author: &str, seed: u64, to: &Path) -> bool {
    let mut random = Random(seed);
    let scheme = &SCHEMES[(random.next() % SCHEMES.len() as u64) as usize];
    let mut svg = format!(
        r#"<defs><linearGradient id="field" x2="0" y2="1"><stop stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient></defs><rect width="1200" height="1200" fill="url(#field)"/>{}"#,
        scheme.field,
        scheme.deep,
        pattern(scheme, &mut random)
    );
    let mut bottom = 1108.;
    if !author.trim().is_empty() {
        let line = fit(&author.trim().to_uppercase(), AUTHOR, 40.);
        svg += &text(&line, AUTHOR, 40., bottom - 10., scheme.accent);
        let _ = write!(
            svg,
            r#"<rect x="96" y="1040" width="88" height="4" fill="{}" fill-opacity="0.5"/>"#,
            scheme.ink
        );
        bottom = 1012.;
    }
    let (lines, leading) = title_lines(title, bottom - 1200. * 0.54 + 20.);
    for (i, line) in lines.iter().rev().enumerate() {
        let y = bottom - leading * (i as f64 + 0.24);
        svg += &text(line, TITLE, leading / 1.12, y, scheme.ink);
    }
    let (Some(tree), Some(mut pixels)) = (tree(&svg), tiny_skia::Pixmap::new(SIDE, SIDE)) else {
        return false;
    };
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut pixels.as_mut(),
    );
    pixels
        .encode_png()
        .is_ok_and(|png| std::fs::write(to, png).is_ok())
}
