//! Type families, the type scale and font registration.
//!
//! Every text style in the app is a named [`TypeStyle`] constant in [`text`],
//! applied with [`TypographyExt::type_style`]. GPUI has no letter-spacing, so the
//! design's negative tracking on display sizes is not reproduced (see
//! `docs/gpui-notes.md`).

use std::borrow::Cow;
use std::sync::Arc;

use gpui_kit::{App, FontFeatures, FontWeight, Styled, relative};

use crate::px;

/// Font family names as the bundled files report them.
pub mod family {
    /// Interface text: Allo (400, 500, 600).
    pub const UI: &str = "Allo";
    /// Book titles and default listening sentences: Literata.
    pub const BOOK: &str = "Literata";
    /// Book serif for non-fiction and long sessions: Source Serif 4.
    pub const SOURCE_SERIF: &str = "Source Serif 4";
    /// Editorial serif: Newsreader.
    pub const NEWSREADER: &str = "Newsreader";
    /// Warm humanist reading sans: Source Sans 3.
    pub const SOURCE_SANS: &str = "Source Sans 3";
    /// High-clarity accessibility sans: Atkinson Hyperlegible Next.
    pub const ATKINSON: &str = "Atkinson Hyperlegible Next";
    /// Reading-fluency sans: Lexend.
    pub const LEXEND: &str = "Lexend";
}

/// One curated, offline-bundled typeface for Read along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CuratedFont {
    /// Exact font family name registered in GPUI's text system.
    pub family: &'static str,
    /// Human-readable label shown in menus and Settings.
    pub label: &'static str,
    /// Short note describing its reading character.
    pub note: &'static str,
}

/// Curated offline reading fonts shipped in the app (all SIL OFL 1.1).
pub const CURATED_READ_ALONG_FONTS: [CuratedFont; 6] = [
    CuratedFont {
        family: family::BOOK,
        label: "Literata",
        note: "Literary serif · Default",
    },
    CuratedFont {
        family: family::SOURCE_SERIF,
        label: "Source Serif 4",
        note: "Book serif · Non-fiction",
    },
    CuratedFont {
        family: family::NEWSREADER,
        label: "Newsreader",
        note: "Editorial serif · Compact",
    },
    CuratedFont {
        family: family::SOURCE_SANS,
        label: "Source Sans 3",
        note: "Warm reading sans",
    },
    CuratedFont {
        family: family::ATKINSON,
        label: "Atkinson Hyperlegible",
        note: "High clarity · Low vision",
    },
    CuratedFont {
        family: family::LEXEND,
        label: "Lexend",
        note: "Reading fluency",
    },
];

/// Display label for any Read along font family (falls back to the family name
/// itself for system or imported fonts).
pub fn read_along_font_label(family_name: &str) -> &str {
    CURATED_READ_ALONG_FONTS
        .iter()
        .find(|font| font.family == family_name)
        .map(|font| font.label)
        .unwrap_or(family_name)
}

/// Line height used where the design says `normal` for interface text.
const UI_LEADING: f32 = 1.25;

/// A complete text style: family, size, weight, leading and figure style.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeStyle {
    /// Font family name.
    pub family: &'static str,
    /// Size in points.
    pub size: f32,
    /// Weight.
    pub weight: FontWeight,
    /// Line height as a multiple of the size.
    pub leading: f32,
    /// Whether digits use tabular (fixed-width) figures.
    pub tabular: bool,
}

impl TypeStyle {
    /// Interface text (Allo) at `size`, regular weight.
    pub const fn ui(size: f32) -> Self {
        Self {
            family: family::UI,
            size,
            weight: FontWeight::NORMAL,
            leading: UI_LEADING,
            tabular: false,
        }
    }

    /// Literata at `size` with the given leading.
    pub const fn book(size: f32, leading: f32) -> Self {
        Self {
            family: family::BOOK,
            size,
            weight: FontWeight::NORMAL,
            leading,
            tabular: false,
        }
    }

    /// Medium (500) weight.
    pub const fn medium(self) -> Self {
        Self {
            weight: FontWeight::MEDIUM,
            ..self
        }
    }

    /// Semibold (600) weight.
    pub const fn semibold(self) -> Self {
        Self {
            weight: FontWeight::SEMIBOLD,
            ..self
        }
    }

    /// The same style at `factor` times the size; leading stays proportional.
    pub fn scaled(self, factor: f32) -> Self {
        Self {
            size: self.size * factor,
            ..self
        }
    }

    /// Tabular figures, for times and counters that update in place.
    pub const fn tabular(self) -> Self {
        Self {
            tabular: true,
            ..self
        }
    }
}

/// The type scale, named by role. Sizes and weights are the design's.
pub mod text {
    use super::TypeStyle;

    /// Toolbar page title (17, semibold).
    pub const PAGE_TITLE: TypeStyle = TypeStyle::ui(17.0).semibold();
    /// Shelf and section headings (20, semibold).
    pub const SECTION_TITLE: TypeStyle = TypeStyle::ui(20.0).semibold();
    /// Settings group headings (15, semibold).
    pub const GROUP_TITLE: TypeStyle = TypeStyle::ui(15.0).semibold();
    /// Lead text: hero credit, summary lines (15).
    pub const LEAD: TypeStyle = TypeStyle::ui(15.0);
    /// Banner blurb (15, 1.45 leading).
    pub const BLURB: TypeStyle = TypeStyle {
        leading: 1.45,
        ..TypeStyle::ui(15.0)
    };
    /// Row titles in settings and tiles (14, medium).
    pub const LABEL_STRONG: TypeStyle = TypeStyle::ui(14.0).medium();
    /// Secondary lines at 14 (credits on the field).
    pub const CALLOUT: TypeStyle = TypeStyle::ui(14.0);
    /// Default UI text (13).
    pub const BODY: TypeStyle = TypeStyle::ui(13.0);
    /// Emphasised UI text (13, medium): shelf titles, secondary buttons.
    pub const BODY_MEDIUM: TypeStyle = TypeStyle::ui(13.0).medium();
    /// Primary button labels (13, semibold).
    pub const BODY_STRONG: TypeStyle = TypeStyle::ui(13.0).semibold();
    /// Captions (12).
    pub const CAPTION: TypeStyle = TypeStyle::ui(12.0);
    /// Emphasised captions and chips (12, medium).
    pub const CAPTION_MEDIUM: TypeStyle = TypeStyle::ui(12.0).medium();
    /// Small print: footnotes, scrubber times (11).
    pub const FOOTNOTE: TypeStyle = TypeStyle::ui(11.0);
    /// Sidebar group headers and key hints (11, semibold).
    pub const FOOTNOTE_STRONG: TypeStyle = TypeStyle::ui(11.0).semibold();
    /// Key hint (11, medium).
    pub const KEY_HINT: TypeStyle = TypeStyle::ui(11.0).medium();

    /// Library hero title (Literata 44 / 1.05).
    pub const BOOK_DISPLAY: TypeStyle = TypeStyle::book(44.0, 1.05);
    /// Explore banner title (Literata 38 / 1.05).
    pub const BOOK_BANNER: TypeStyle = TypeStyle::book(38.0, 1.05);
    /// A long title, or one beside a smaller cover, on the Library page.
    pub const BOOK_HEADLINE: TypeStyle = TypeStyle::book(30.0, 1.15);
    /// Now Playing title (Literata 24 / 1.2).
    pub const BOOK_TITLE: TypeStyle = TypeStyle::book(24.0, 1.2);
    /// In progress row title (Literata 20 / 1.15).
    pub const BOOK_ROW: TypeStyle = TypeStyle::book(20.0, 1.15);
    /// Now Playing caption under the numeral (Literata 19 / 1.4).
    pub const BOOK_CAPTION: TypeStyle = TypeStyle::book(19.0, 1.4);
    /// The listening sentence in the Library hero (Literata 17 / 1.45).
    pub const BOOK_SENTENCE: TypeStyle = TypeStyle::book(17.0, 1.45);
    /// Popover title (Literata 16 / 1.2).
    pub const BOOK_SMALL: TypeStyle = TypeStyle::book(16.0, 1.2);
    /// Read along in Now Playing (Literata 26 / 1.3).
    pub const BOOK_LYRIC: TypeStyle = TypeStyle::book(26.0, 1.3);
    /// Read along in the mini player (Literata 18 / 1.38).
    pub const BOOK_READ_ALONG: TypeStyle = TypeStyle::book(18.0, 1.38);
    /// Mini player title (Literata 15 / 1.2).
    pub const BOOK_MINI: TypeStyle = TypeStyle::book(15.0, 1.2);

    /// In progress percentage (Allo 17 / 1.15, semibold, tabular).
    pub const STAT: TypeStyle = TypeStyle {
        leading: 1.15,
        ..TypeStyle::ui(17.0).semibold().tabular()
    };
    /// Speed picker value (Allo 22 / 1.15, semibold, tabular).
    pub const SPEED: TypeStyle = TypeStyle {
        leading: 1.15,
        ..TypeStyle::ui(22.0).semibold().tabular()
    };
}

/// Applies a [`TypeStyle`] to any styled element.
pub trait TypographyExt: Styled + Sized {
    /// Sets family, size, weight, leading and figure style in one call.
    fn type_style(self, style: TypeStyle) -> Self {
        let el = self
            .font_family(style.family)
            .text_size(px(style.size))
            .font_weight(style.weight)
            .line_height(relative(style.leading));
        if style.tabular {
            el.font_features(tabular_figures())
        } else {
            el
        }
    }
}

impl<T: Styled> TypographyExt for T {}

/// OpenType features enabling tabular figures.
pub fn tabular_figures() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// The bundled font files (OFL; licences next to them in `assets/fonts`).
const FONT_FILES: [&[u8]; 9] = [
    include_bytes!("../../../assets/fonts/allo/Allo-Regular.otf"),
    include_bytes!("../../../assets/fonts/allo/Allo-Medium.otf"),
    include_bytes!("../../../assets/fonts/allo/Allo-SemiBold.otf"),
    include_bytes!("../../../assets/fonts/literata/Literata-Regular.ttf"),
    include_bytes!("../../../assets/fonts/source-serif-4/SourceSerif4-Regular.ttf"),
    include_bytes!("../../../assets/fonts/newsreader/Newsreader-Regular.ttf"),
    include_bytes!("../../../assets/fonts/source-sans-3/SourceSans3-Regular.ttf"),
    include_bytes!(
        "../../../assets/fonts/atkinson-hyperlegible-next/AtkinsonHyperlegibleNext-Regular.ttf"
    ),
    include_bytes!("../../../assets/fonts/lexend/Lexend-Regular.ttf"),
];

/// GPUI panics when it can't draw a font (an emoji or symbol font, say) and none
/// of the fonts it falls back on is installed, as on a minimal Linux desktop.
/// This is the first of those.
#[cfg(target_os = "linux")]
const FALLBACK_FONT: &[&[u8]] = &[include_bytes!(
    "../../../assets/fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf"
)];
#[cfg(not(target_os = "linux"))]
const FALLBACK_FONT: &[&[u8]] = &[];

/// Registers the bundled fonts with GPUI's text system.
pub fn register_fonts(cx: &mut App) -> anyhow::Result<()> {
    cx.text_system().add_fonts(
        FONT_FILES
            .iter()
            .chain(FALLBACK_FONT)
            .map(|bytes| Cow::Borrowed(*bytes))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_font_offered_is_in_the_app() {
        for font in CURATED_READ_ALONG_FONTS {
            let name: Vec<u8> = font
                .family
                .encode_utf16()
                .flat_map(u16::to_be_bytes)
                .collect();
            assert!(
                FONT_FILES
                    .iter()
                    .any(|file| file.windows(name.len()).any(|part| part == name)),
                "{}",
                font.family
            );
        }
    }
}
