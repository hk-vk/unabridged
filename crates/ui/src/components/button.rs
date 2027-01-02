//! Push buttons and plain glyph buttons.

use std::rc::Rc;

use gpui_kit::{
    App, ClickEvent, ElementId, FocusHandle, Hsla, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Toggled, Window, div,
    prelude::FluentBuilder as _, relative,
};

use gpui_kit::component::tooltip::Tooltip;

use super::focus::{AccessibleControlExt as _, field_focus_ring, window_focus_ring};
use crate::elevation::{Elevation, ElevationExt};
use crate::icon::{Icon, icon};
use crate::metrics::{radius, size};
use crate::px;
use crate::theme::{ActiveTheme, BookPalette};
use crate::typography::{TypeStyle, TypographyExt, text};

/// Click handler shared by the interactive components.
pub type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Opacity of a control while pressed.
pub(crate) const PRESSED_OPACITY: f32 = 0.82;

/// Horizontal padding and icon gap of a labelled regular button.
const REGULAR_PADDING: (f32, f32) = (16.0, 7.0);
/// Primary buttons are a touch wider, as in the design.
const PRIMARY_PADDING: f32 = 18.0;
/// Horizontal padding and icon gap of a toolbar button.
const TOOLBAR_PADDING: (f32, f32) = (11.0, 6.0);
/// Glyph size inside regular buttons.
const REGULAR_ICON: f32 = 12.0;
/// Glyph size inside toolbar buttons.
const TOOLBAR_ICON: f32 = 14.0;

/// Visual treatment of a [`Button`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ButtonVariant {
    /// Accent gradient, for the one main action in a view.
    Primary,
    /// Neutral raised button.
    Secondary,
    /// Ink (dark) button; round play/pause on the window.
    Ink,
    /// Light button on a book field.
    Light(BookPalette),
    /// Light button on a book field, large drop (72 pt play).
    LightLarge(BookPalette),
    /// Translucent button on a book field.
    Glass(BookPalette),
}

impl ButtonVariant {
    fn elevation(self) -> Elevation {
        match self {
            ButtonVariant::Primary => Elevation::ButtonPrimary,
            ButtonVariant::Secondary => Elevation::ButtonSecondary,
            ButtonVariant::Ink => Elevation::ButtonInk,
            ButtonVariant::Light(book) => Elevation::ButtonLight(book),
            ButtonVariant::LightLarge(book) => Elevation::ButtonLightLarge(book),
            ButtonVariant::Glass(book) => Elevation::ButtonGlass(book),
        }
    }

    fn label_style(self) -> TypeStyle {
        match self {
            ButtonVariant::Primary | ButtonVariant::Light(_) | ButtonVariant::LightLarge(_) => {
                text::BODY_STRONG
            }
            _ => text::BODY_MEDIUM,
        }
    }
}

/// Size and shape of a [`Button`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ButtonShape {
    /// 36 pt rounded rectangle.
    Regular,
    /// 30 pt toolbar rounded rectangle.
    Toolbar,
    /// Circle of the given diameter; `icon` is the glyph size.
    Circle {
        /// Diameter in points.
        diameter: f32,
        /// Glyph size in points.
        icon: f32,
    },
}

/// A push button: rounded rectangle or circle, with a label and/or a glyph.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: Option<SharedString>,
    aria_label: Option<SharedString>,
    toggled: Option<bool>,
    focus_handle: Option<FocusHandle>,
    icon: Option<Icon>,
    icon_color: Option<Hsla>,
    image: Option<std::sync::Arc<gpui_kit::Image>>,
    variant: ButtonVariant,
    shape: ButtonShape,
    width: Option<f32>,
    on_click: Option<ClickHandler>,
}

impl Button {
    /// A secondary regular button.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            aria_label: None,
            toggled: None,
            focus_handle: None,
            icon: None,
            icon_color: None,
            image: None,
            variant: ButtonVariant::Secondary,
            shape: ButtonShape::Regular,
            width: None,
            on_click: None,
        }
    }

    /// Sets the label.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Overrides the accessibility label announced by screen readers.
    ///
    /// Required for icon-only buttons; labelled buttons default to [`Self::label`].
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    /// Marks the button as a toggle button with the given pressed state.
    pub fn toggled(mut self, pressed: bool) -> Self {
        self.toggled = Some(pressed);
        self
    }

    /// Uses a caller-owned focus handle instead of an internal element focus handle.
    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.focus_handle = Some(handle.clone());
        self
    }

    /// Sets the leading glyph.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Tints the glyph differently from the label (e.g. an accent glyph).
    pub fn icon_color(mut self, color: Hsla) -> Self {
        self.icon_color = Some(color);
        self
    }

    /// Sets the variant.
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Shows `image`, such as a brand's own logo, where the glyph would be.
    pub fn image(mut self, image: std::sync::Arc<gpui_kit::Image>) -> Self {
        self.image = Some(image);
        self
    }

    /// Sets the shape.
    pub fn shape(mut self, shape: ButtonShape) -> Self {
        self.shape = shape;
        self
    }

    /// Fixes the width (labels centre).
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Sets the click handler.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (content, ring, inner_contrast) = match self.variant {
            ButtonVariant::Primary => (
                theme.accent.on_fill,
                window_focus_ring(cx),
                Some(theme.accent.on_fill),
            ),
            ButtonVariant::Secondary => (theme.colors.ink, window_focus_ring(cx), None),
            ButtonVariant::Ink => (
                theme.colors.on_ink,
                window_focus_ring(cx),
                Some(theme.colors.on_ink),
            ),
            ButtonVariant::Light(book) | ButtonVariant::LightLarge(book) => {
                (book.field, field_focus_ring(&book), Some(book.field))
            }
            ButtonVariant::Glass(book) => (book.on_field, field_focus_ring(&book), None),
        };
        let glyph_color = self.icon_color.unwrap_or(content);
        let a11y_label = self
            .aria_label
            .or_else(|| self.label.clone())
            .unwrap_or_default();

        let base = div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .text_color(content)
            .elevation(self.variant.elevation(), theme, window)
            .active(|style| style.opacity(PRESSED_OPACITY));

        let (base, glyph_size) = match self.shape {
            ButtonShape::Regular | ButtonShape::Toolbar => {
                let toolbar = self.shape == ButtonShape::Toolbar;
                let (padding, gap) = if toolbar {
                    TOOLBAR_PADDING
                } else if self.variant == ButtonVariant::Primary {
                    (PRIMARY_PADDING, REGULAR_PADDING.1)
                } else {
                    REGULAR_PADDING
                };
                let style = if toolbar {
                    text::CAPTION_MEDIUM
                } else {
                    self.variant.label_style()
                };
                let el = base
                    .h(px(if toolbar {
                        size::TOOLBAR_BUTTON
                    } else {
                        size::BUTTON
                    }))
                    .rounded(px(if toolbar {
                        radius::CHIP
                    } else {
                        radius::BUTTON
                    }))
                    .px(px(padding))
                    .gap(px(gap))
                    .type_style(style);
                (el, if toolbar { TOOLBAR_ICON } else { REGULAR_ICON })
            }
            ButtonShape::Circle { diameter, icon } => {
                (base.size(px(diameter)).rounded_full(), icon)
            }
        };

        base.when_some(self.width, |el, width| el.w(px(width)))
            .when_some(self.icon, |el, glyph| {
                el.child(
                    icon(glyph)
                        .flex_none()
                        .size(px(glyph_size))
                        .text_color(glyph_color),
                )
            })
            .when_some(self.image, |el, image| {
                el.child(
                    gpui_kit::img(image)
                        .flex_none()
                        .size(px(glyph_size + 2.))
                        .rounded(px(3.)),
                )
            })
            .when_some(self.label, |el, label| {
                el.child(div().line_height(relative(1.0)).child(label))
            })
            .when_some(self.on_click, |el, handler| {
                el.accessible_control(
                    Role::Button,
                    a11y_label,
                    ring,
                    inner_contrast,
                    self.focus_handle.as_ref(),
                )
                .when_some(self.toggled, |el, pressed| {
                    el.aria_toggled(if pressed {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                })
                .cursor_pointer()
                .hover(|style| style.opacity(0.86))
                .on_click(move |e, w, cx| handler(e, w, cx))
            })
    }
}

/// A bare glyph button (transport skips, utilities): no chrome, pressed dims.
///
/// Icon-only actions are the default for secondary commands; give every one a
/// [`IconButton::tooltip`] so the glyph is named on hover and to assistive tech.
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: Icon,
    size: f32,
    hit: Option<f32>,
    color: Option<Hsla>,
    hover_fill: Option<Hsla>,
    ring_color: Option<Hsla>,
    tooltip: Option<SharedString>,
    aria_label: Option<SharedString>,
    toggled: Option<bool>,
    shown_in: Option<SharedString>,
    focus_handle: Option<FocusHandle>,
    on_click: Option<ClickHandler>,
}

impl IconButton {
    /// A glyph button drawing `icon` at `size` points.
    pub fn new(id: impl Into<ElementId>, icon: Icon, size: f32) -> Self {
        Self {
            id: id.into(),
            icon,
            size,
            hit: None,
            color: None,
            hover_fill: None,
            ring_color: None,
            tooltip: None,
            aria_label: None,
            toggled: None,
            shown_in: None,
            focus_handle: None,
            on_click: None,
        }
    }

    /// Shows the button only while the group is hovered or the button has
    /// keyboard focus. It keeps its room, so nothing moves.
    pub fn shown_in(mut self, group: impl Into<SharedString>) -> Self {
        self.shown_in = Some(group.into());
        self
    }

    /// Square hit target around the glyph, in points (defaults to the glyph size).
    pub fn hit_area(mut self, side: f32) -> Self {
        self.hit = Some(side);
        self
    }

    /// Rounded fill shown behind the glyph on hover.
    pub fn hover_fill(mut self, fill: Hsla) -> Self {
        self.hover_fill = Some(fill);
        self
    }

    /// Names the action on hover and to assistive technology.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Overrides the accessibility label (defaults to [`Self::tooltip`]).
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    /// Marks the icon button as a toggle button with the given pressed state.
    pub fn toggled(mut self, pressed: bool) -> Self {
        self.toggled = Some(pressed);
        self
    }

    /// Uses a caller-owned focus handle instead of an internal element focus handle.
    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.focus_handle = Some(handle.clone());
        self
    }

    /// Glyph colour; defaults to secondary ink.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// Overrides the keyboard focus ring colour (e.g. on dark book fields).
    pub fn focus_ring_color(mut self, color: Hsla) -> Self {
        self.ring_color = Some(color);
        self
    }

    /// Sets the click handler.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or(cx.theme().colors.ink_secondary);
        let hover_fill = self.hover_fill;
        let a11y_label = self
            .aria_label
            .or_else(|| self.tooltip.clone())
            .unwrap_or_default();
        let ring = self.ring_color.unwrap_or_else(|| window_focus_ring(cx));
        div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(self.hit.unwrap_or(self.size).max(self.size)))
            .rounded(px(radius::POPUP))
            .active(|style| style.opacity(PRESSED_OPACITY))
            .child(icon(self.icon).size(px(self.size)).text_color(color))
            .when_some(self.tooltip, |el, text| {
                el.tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
            })
            .when_some(self.on_click, |el, handler| {
                el.accessible_control(
                    Role::Button,
                    a11y_label,
                    ring,
                    None,
                    self.focus_handle.as_ref(),
                )
                .when_some(self.toggled, |el, pressed| {
                    el.aria_toggled(if pressed {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                })
                .cursor_pointer()
                .hover(move |style| match hover_fill {
                    Some(fill) => style.bg(fill),
                    None => style.opacity(0.86),
                })
                .on_click(move |e, w, cx| handler(e, w, cx))
            })
            .when_some(self.shown_in, |el, group| {
                el.opacity(0.)
                    .group_hover(group, |style| style.opacity(1.))
                    .focus_visible(move |style| {
                        super::focus::apply_focus_ring(style.opacity(1.), ring, None)
                    })
            })
    }
}

/// A quiet navigation link: chevron plus label, no chrome ("‹ Library").
#[derive(IntoElement)]
pub struct BackLink {
    id: ElementId,
    label: SharedString,
    color: Option<Hsla>,
    ring_color: Option<Hsla>,
    on_click: Option<ClickHandler>,
}

impl BackLink {
    /// A back link reading `label` (the destination, not "Back").
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            color: None,
            ring_color: None,
            on_click: None,
        }
    }

    /// Text and glyph colour; defaults to secondary ink.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// Overrides the keyboard focus ring colour (e.g. on dark book fields).
    pub fn focus_ring_color(mut self, color: Hsla) -> Self {
        self.ring_color = Some(color);
        self
    }

    /// Sets the click handler.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for BackLink {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or(cx.theme().colors.ink_secondary);
        let ring = self.ring_color.unwrap_or_else(|| window_focus_ring(cx));
        let a11y_label = format!("Back to {}", self.label);
        div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .h(px(size::POPUP))
            .px(px(4.))
            .ml(px(-4.))
            .rounded(px(radius::POPUP))
            .text_color(color)
            .type_style(text::BODY)
            .active(|style| style.opacity(PRESSED_OPACITY))
            .child(
                icon(Icon::ArrowLeft)
                    .flex_none()
                    .size(px(16.))
                    .text_color(color),
            )
            .child(self.label)
            .when_some(self.on_click, |el, handler| {
                el.accessible_control(Role::Button, a11y_label, ring, None, None)
                    .cursor_pointer()
                    .hover(|style| style.opacity(0.72))
                    .on_click(move |e, w, cx| handler(e, w, cx))
            })
    }
}
