//! Book cover art with the cover elevation.

use gpui_kit::{
    App, ElementId, ImageSource, InteractiveElement as _, IntoElement, ObjectFit, ParentElement,
    RenderOnce, Resource, Role, SharedString, StatefulInteractiveElement as _, Styled,
    StyledImage as _, Window, canvas, div, img, relative,
};

use crate::elevation::{Elevation, ElevationExt};
use crate::px;
use crate::theme::ActiveTheme;

/// How a [`Cover`] is sized.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CoverSize {
    /// A square of the given side.
    Square(f32),
    /// Full width of the parent at a fixed height (shelf grids).
    FillWidth {
        /// Height in points.
        height: f32,
    },
}

/// Cover art: an image cropped to fill, with rounded corners, a hairline edge
/// and the shadow of its elevation level.
#[derive(IntoElement)]
pub struct Cover {
    id: Option<ElementId>,
    alt: Option<SharedString>,
    source: ImageSource,
    size: CoverSize,
    radius: f32,
    elevation: Elevation,
    fade: bool,
}

impl Cover {
    /// A cover loaded from `source` (an asset path, URL or file path).
    pub fn new(source: impl Into<ImageSource>, size: CoverSize, radius: f32) -> Self {
        Self {
            id: None,
            alt: None,
            source: source.into(),
            size,
            radius,
            elevation: Elevation::Cover,
            fade: false,
        }
    }

    /// Exposes this cover as an accessible image with the given description
    /// (use for standalone covers; omit inside an already-labelled book button).
    pub fn alt(mut self, id: impl Into<ElementId>, alt: impl Into<SharedString>) -> Self {
        self.id = Some(id.into());
        self.alt = Some(alt.into());
        self
    }

    /// Fade in newly decoded artwork.
    pub fn fade_in(mut self, enabled: bool) -> Self {
        self.fade = enabled;
        self
    }

    /// Sets the elevation level (one of the `Cover*` levels).
    pub fn elevation(mut self, level: Elevation) -> Self {
        self.elevation = level;
        self
    }
}

impl RenderOnce for Cover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let frame = div().flex_none().rounded(px(self.radius));
        let frame = match self.size {
            CoverSize::Square(side) => frame.size(px(side)),
            CoverSize::FillWidth { height } => frame.w(relative(1.0)).h(px(height)),
        };
        // Covers on disk go through the cover cache, decoded at the size drawn
        // and freed once off screen; see `cover_cache`.
        let mut opacity = 1.;
        let mut keep_loaded = None;
        let source = match &self.source {
            ImageSource::Resource(Resource::Path(path)) if !path.as_os_str().is_empty() => {
                let path = path.clone();
                let pixels = match self.size {
                    // Rounded up to 64 px steps, so a cover whose size animates
                    // (the mini player) reuses a few decodes, not one a frame.
                    CoverSize::Square(side) => {
                        ((side * window.scale_factor()).ceil() as u32).div_ceil(64) * 64
                    }
                    CoverSize::FillWidth { .. } => 0,
                };
                if self.fade {
                    opacity = super::cover_cache::opacity(&path, pixels, window, cx);
                }
                let shown = path.clone();
                keep_loaded = Some(
                    canvas(
                        move |bounds, window, cx| {
                            super::cover_cache::keep(&shown, pixels, bounds, window, cx)
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                );
                ImageSource::Custom(std::sync::Arc::new(move |window, cx| {
                    super::cover_cache::get(&path, pixels, window, cx)
                }))
            }
            _ => self.source,
        };
        // The ring is a border, which GPUI paints above children, so it outlines
        // the image edge; the image carries the same radius to clip its corners.
        let frame = frame
            .bg(cx.theme().colors.fill)
            .elevation(self.elevation, cx.theme(), window)
            .child(
                img(source)
                    .opacity(opacity)
                    .size_full()
                    .rounded(px(self.radius))
                    .object_fit(ObjectFit::Cover),
            )
            .children(keep_loaded);
        if let (Some(id), Some(alt)) = (self.id, self.alt) {
            frame
                .id(id)
                .role(Role::Image)
                .aria_label(alt)
                .into_any_element()
        } else {
            frame.into_any_element()
        }
    }
}
