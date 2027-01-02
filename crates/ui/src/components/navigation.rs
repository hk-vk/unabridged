//! Window chrome pieces: sidebar rows and headers, the toolbar, section headers.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Toggled,
    Window, div, prelude::FluentBuilder as _,
};

use super::button::ClickHandler;
use super::focus::{AccessibleControlExt as _, NavDirection, window_focus_ring};
use crate::icon::{Icon, icon};
use crate::metrics::{icon as icon_size, radius, size};
use crate::px;
use crate::theme::ActiveTheme;
use crate::typography::{TypographyExt, text};

/// Horizontal padding inside sidebar rows and headers.
pub const SIDEBAR_ROW_PADDING: f32 = 10.0;
/// Gap between a sidebar glyph and its label.
const SIDEBAR_ROW_GAP: f32 = 8.0;
/// Bottom padding under a sidebar group header.
const SIDEBAR_HEADER_BOTTOM: f32 = 4.0;
/// Horizontal padding of the toolbar.
pub const TOOLBAR_PADDING: f32 = 28.0;
/// Gap between toolbar items.
const TOOLBAR_GAP: f32 = 14.0;

/// One row in the sidebar: glyph and label, accent tint when selected.
#[derive(IntoElement)]
pub struct SidebarItem {
    id: ElementId,
    icon: Icon,
    label: SharedString,
    aria_label: Option<SharedString>,
    selected: bool,
    trailing: Option<AnyElement>,
    focus_handle: Option<FocusHandle>,
    arrow_nav: Option<(std::rc::Rc<[FocusHandle]>, usize)>,
    on_click: Option<ClickHandler>,
}

impl SidebarItem {
    /// A row with `icon` and `label`.
    pub fn new(id: impl Into<ElementId>, icon: Icon, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            aria_label: None,
            selected: false,
            trailing: None,
            focus_handle: None,
            arrow_nav: None,
            on_click: None,
        }
    }

    /// Overrides the accessibility label announced by screen readers.
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    /// Marks the row as the current destination.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Puts a small accessory (a status dot, a count) at the row's end.
    pub fn trailing(mut self, element: impl IntoElement) -> Self {
        self.trailing = Some(element.into_any_element());
        self
    }

    /// Wires Up/Down/Home/End focus movement across the sidebar's `handles`.
    pub fn nav(mut self, handles: std::rc::Rc<[FocusHandle]>, index: usize) -> Self {
        self.focus_handle = handles.get(index).cloned();
        self.arrow_nav = Some((handles, index));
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

impl RenderOnce for SidebarItem {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let dark = theme.appearance == crate::theme::Appearance::Dark;
        let ring = window_focus_ring(cx);
        // In dark mode, keep inactive sidebar rows calm and neutral so only
        // the active destination pulls focus (Apple macOS sidebar hierarchy).
        let (row_bg, icon_color, label_color, style) = if self.selected {
            if dark {
                (
                    Some(crate::color::with_alpha(theme.colors.highlight, 0.085)),
                    theme.accent.text,
                    theme.colors.ink,
                    text::BODY_MEDIUM,
                )
            } else {
                (
                    Some(theme.accent.tint),
                    theme.accent.text,
                    theme.accent.on_tint,
                    text::BODY_MEDIUM,
                )
            }
        } else if dark {
            (
                None,
                theme.colors.ink_secondary,
                theme.colors.ink.opacity(0.84),
                text::BODY,
            )
        } else {
            (None, theme.accent.text, theme.colors.ink, text::BODY)
        };
        let a11y_label = self.aria_label.unwrap_or_else(|| self.label.clone());
        div()
            .id(self.id)
            .flex()
            .items_center()
            .h(px(size::SIDEBAR_ROW))
            .px(px(SIDEBAR_ROW_PADDING))
            .gap(px(SIDEBAR_ROW_GAP))
            .rounded(px(radius::ROW))
            .when_some(row_bg, |el, bg| el.bg(bg))
            .child(
                icon(self.icon)
                    .flex_none()
                    .size(px(icon_size::MEDIUM))
                    .text_color(icon_color),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(label_color)
                    .type_style(style)
                    .child(self.label),
            )
            .children(self.trailing)
            .when_some(self.on_click, |el, handler| {
                // The selected row already has its pill; other rows show a
                // subtle neutral fill under the pointer.
                let selected = self.selected;
                let fill = theme.colors.fill;
                el.accessible_control(
                    Role::Button,
                    a11y_label,
                    ring,
                    None,
                    self.focus_handle.as_ref(),
                )
                .aria_selected(selected)
                .aria_toggled(if selected {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .when_some(self.arrow_nav, |el, (handles, index)| {
                    el.arrow_nav(handles, index, NavDirection::Vertical, false)
                })
                .cursor_pointer()
                .hover(move |style| {
                    if selected {
                        style.opacity(0.92)
                    } else {
                        style.bg(fill)
                    }
                })
                .on_click(move |e, w, cx| handler(e, w, cx))
            })
    }
}

/// A sidebar group header ("Your library", "Browse"). The caller sets top spacing.
#[derive(IntoElement)]
pub struct SidebarHeader(SharedString);

impl SidebarHeader {
    /// A header reading `label`.
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self(label.into())
    }
}

impl RenderOnce for SidebarHeader {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let label = self.0.clone();
        let color = if theme.appearance == crate::theme::Appearance::Dark {
            theme.colors.ink_secondary.opacity(0.85)
        } else {
            theme.colors.ink_secondary
        };
        div()
            .id(SharedString::from(format!("sidebar-header-{}", self.0)))
            .role(Role::Heading)
            .aria_level(2)
            .aria_label(label)
            .px(px(SIDEBAR_ROW_PADDING))
            .pb(px(SIDEBAR_HEADER_BOTTOM))
            .text_color(color)
            .type_style(text::FOOTNOTE_STRONG)
            .child(self.0)
    }
}

/// The content toolbar: page title on the left, controls on the right.
#[derive(IntoElement)]
pub struct Toolbar {
    title: SharedString,
    trailing: Vec<AnyElement>,
}

impl Toolbar {
    /// A toolbar titled `title`.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            trailing: Vec::new(),
        }
    }

    /// Appends a trailing control.
    pub fn trailing(mut self, element: impl IntoElement) -> Self {
        self.trailing.push(element.into_any_element());
        self
    }
}

impl RenderOnce for Toolbar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let title_label = self.title.clone();
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(size::TOOLBAR))
            .px(px(TOOLBAR_PADDING))
            .gap(px(TOOLBAR_GAP))
            .child(
                div()
                    .id("toolbar-page-title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(title_label)
                    .min_w_0()
                    .truncate()
                    .text_color(cx.theme().colors.ink)
                    .type_style(text::PAGE_TITLE)
                    .child(self.title),
            )
            .child(div().flex_1())
            .children(self.trailing)
    }
}

/// A section heading with an optional trailing link ("See all").
#[derive(IntoElement)]
pub struct SectionHeader {
    id: ElementId,
    title: SharedString,
    detail: Option<SharedString>,
    action: Option<(SharedString, ClickHandler)>,
    trailing: Option<AnyElement>,
}

impl SectionHeader {
    /// A heading reading `title`.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            detail: None,
            action: None,
            trailing: None,
        }
    }

    /// Adds a quiet note after the title ("4 books · 25 hr left").
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Adds a trailing link.
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((label.into(), Rc::new(handler)));
        self
    }

    /// Adds controls at the far end, after any link.
    pub fn trailing(mut self, controls: impl IntoElement) -> Self {
        self.trailing = Some(controls.into_any_element());
        self
    }
}

impl RenderOnce for SectionHeader {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let ring = window_focus_ring(cx);
        let heading_label = match &self.detail {
            Some(detail) => SharedString::from(format!("{}, {}", self.title, detail)),
            None => self.title.clone(),
        };
        let heading_id = SharedString::from(format!("{:?}-heading", self.id));
        let section_title = self.title.clone();
        let centred = self.trailing.is_some();
        let id = self.id;
        let link = self.action.map(|(label, handler)| {
            let action_label = format!("{label}, {section_title}");
            div()
                .id(id)
                .px(px(6.))
                .py(px(2.))
                .mr(px(-6.))
                .rounded(px(radius::POPUP))
                .text_color(theme.accent.text)
                .type_style(text::BODY)
                .accessible_control(Role::Button, action_label, ring, None, None)
                .cursor_pointer()
                .hover(|style| style.opacity(0.75))
                .child(label)
                .on_click(move |e, w, cx| handler(e, w, cx))
        });
        div()
            .flex()
            .map(|el| {
                if centred {
                    el.items_center().gap(px(12.))
                } else {
                    el.items_baseline()
                }
            })
            .child(
                div()
                    .id(heading_id)
                    .flex_1()
                    .min_w_0()
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(heading_label)
                    .flex()
                    .items_baseline()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_color(theme.colors.ink)
                            .type_style(text::SECTION_TITLE)
                            .child(self.title),
                    )
                    .when_some(self.detail, |el, detail| {
                        el.child(
                            div()
                                .text_color(theme.colors.ink_secondary)
                                .type_style(text::CAPTION.tabular())
                                .child(detail),
                        )
                    }),
            )
            .children(link)
            .children(
                self.trailing
                    .map(|controls| div().flex_none().child(controls)),
            )
    }
}
