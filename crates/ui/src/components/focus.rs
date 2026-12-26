//! Shared keyboard focus, focus-ring styling and arrow-key navigation helpers.

use gpui_kit::{
    App, BoxShadow, ElementId, FocusHandle, Hsla, KeyContext, KeyDownEvent, MouseButton, Role,
    SharedString, StatefulInteractiveElement, StyleRefinement, Styled, Window, px,
};

use crate::theme::{ActiveTheme, BookPalette};

/// Key context on focusable controls (buttons, switches, rows, chips).
///
/// Lets global shortcuts (like bare Space for play/pause) step aside while a
/// control owns keyboard focus, so Space activates the focused control instead.
pub const CONTROL_CONTEXT: &str = "UiControl";

/// Key context on horizontal sliders ([`super::Scrubber`]).
///
/// Lets global Left/Right skip shortcuts step aside while a scrubber owns
/// keyboard focus, so arrow keys scrub instead.
pub const SLIDER_CONTEXT: &str = "UiSlider";

/// Key context on horizontally arrow-navigable lists (book shelves, tile rows).
///
/// Lets global Left/Right skip shortcuts step aside while focus sits inside a
/// horizontal shelf or row.
pub const HORIZONTAL_LIST_CONTEXT: &str = "UiHorizontalList";

/// Focus ring colour on the main window surface.
///
/// Uses `accent.text`, which is resolved to clear ≥3:1 contrast against the
/// window surface in both light and dark modes.
pub fn window_focus_ring(cx: &App) -> Hsla {
    cx.theme().accent.text
}

/// Focus ring colour on a dark book field (Now Playing, mini player, banners).
pub fn field_focus_ring(palette: &BookPalette) -> Hsla {
    palette.on_field
}

/// Focus ring shadows: an offset outer ring, plus an optional inner contrast
/// band so filled controls (like primary buttons) stay distinct from their ring.
pub fn focus_ring_shadows(ring: Hsla, inner_contrast: Option<Hsla>) -> Vec<BoxShadow> {
    let mut shadows = vec![BoxShadow::new(px(0.), px(0.), ring).spread_radius(px(2.5))];
    if let Some(inner) = inner_contrast {
        shadows.push(
            BoxShadow::new(px(0.), px(0.), inner)
                .spread_radius(px(1.5))
                .inset(),
        );
    }
    shadows
}

/// Applies the visible keyboard focus ring to a [`StyleRefinement`].
pub fn apply_focus_ring(
    style: StyleRefinement,
    ring: Hsla,
    inner_contrast: Option<Hsla>,
) -> StyleRefinement {
    style.shadow(focus_ring_shadows(ring, inner_contrast))
}

/// Axis along which arrow keys move focus between sibling items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavDirection {
    /// Up and Down arrows (sidebars, book lists, menus).
    Vertical,
    /// Left and Right arrows (shelves, genre rows).
    Horizontal,
}

/// Returns `count` stable [`FocusHandle`]s keyed by `id`, persisted across
/// frames in `window` state so arrow-key lists keep focus on the same row.
pub fn nav_handles(
    id: impl Into<ElementId>,
    count: usize,
    window: &mut Window,
    cx: &mut App,
) -> Vec<FocusHandle> {
    let state = window.use_keyed_state(id.into(), cx, |_, _| Vec::<FocusHandle>::new());
    state.update(cx, |handles, cx| {
        if handles.len() < count {
            handles.resize_with(count, || cx.focus_handle());
        } else if handles.len() > count {
            handles.truncate(count);
        }
        handles.clone()
    })
}

/// Moves focus to the neighbouring handle when an arrow, Home or End key is
/// pressed. Returns `true` if the key was handled.
pub fn handle_nav_key(
    event: &KeyDownEvent,
    handles: &[FocusHandle],
    index: usize,
    direction: NavDirection,
    wrap: bool,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    if handles.is_empty() || event.keystroke.modifiers.number_of_modifiers() != 0 {
        return false;
    }
    let len = handles.len();
    let (prev_key, next_key) = match direction {
        NavDirection::Vertical => ("up", "down"),
        NavDirection::Horizontal => ("left", "right"),
    };
    let target = match event.keystroke.key.as_str() {
        key if key == prev_key => {
            if index > 0 {
                index - 1
            } else if wrap {
                len - 1
            } else {
                0
            }
        }
        key if key == next_key => {
            if index + 1 < len {
                index + 1
            } else if wrap {
                0
            } else {
                len - 1
            }
        }
        "home" => 0,
        "end" => len - 1,
        _ => return false,
    };
    handles[target].focus(window, cx);
    true
}

/// Shared keyboard-focus and accessibility wiring for interactive elements.
pub trait AccessibleControlExt: StatefulInteractiveElement + Sized {
    /// Makes an element a keyboard-focusable, VoiceOver-labelled control with a
    /// visible keyboard focus ring and mouse-down focus suppression (so pointer
    /// clicks keep keyboard shortcuts on the window surface).
    fn accessible_control(
        self,
        role: Role,
        label: impl Into<SharedString>,
        ring: Hsla,
        inner_contrast: Option<Hsla>,
        focus_handle: Option<&FocusHandle>,
    ) -> Self {
        let el = self
            .role(role)
            .aria_label(label)
            .key_context(CONTROL_CONTEXT)
            .focus_visible(move |style| apply_focus_ring(style, ring, inner_contrast))
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                window.prevent_default();
            });
        match focus_handle {
            Some(handle) => el.track_focus(&handle.clone().tab_index(0).tab_stop(true)),
            None => el.focusable().tab_index(0),
        }
    }

    /// Wires arrow-key (plus Home/End) focus movement across `handles`.
    fn arrow_nav(
        self,
        handles: Vec<FocusHandle>,
        index: usize,
        direction: NavDirection,
        wrap: bool,
    ) -> Self {
        let el = if direction == NavDirection::Horizontal {
            let mut context = KeyContext::default();
            context.add(CONTROL_CONTEXT);
            context.add(HORIZONTAL_LIST_CONTEXT);
            self.key_context(context)
        } else {
            self
        };
        el.on_key_down(move |event, window, cx| {
            if handle_nav_key(event, &handles, index, direction, wrap, window, cx) {
                cx.stop_propagation();
            }
        })
    }
}

impl<E: StatefulInteractiveElement + Sized> AccessibleControlExt for E {}
