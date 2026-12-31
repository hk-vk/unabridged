//! Progress displays: the seekable scrubber and chapter-segmented progress.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::{
    AccessibleAction, App, Bounds, BoxShadow, ElementId, Hsla, InteractiveElement, IntoElement,
    MouseButton, MouseMoveEvent, MouseUpEvent, Orientation, ParentElement, Pixels, RenderOnce,
    Role, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div,
    prelude::FluentBuilder as _, relative,
};

use super::focus::{SLIDER_CONTEXT, apply_focus_ring, field_focus_ring, window_focus_ring};
use crate::color::{hex, with_alpha};
use crate::metrics::size;
use crate::px;
use crate::theme::{ActiveTheme, BookPalette};
use crate::tokens::mono;

/// Seek handler: receives the fraction (0..=1) the user picked.
pub type SeekHandler = Rc<dyn Fn(f32, &mut Window, &mut App)>;

/// Colours of a [`Scrubber`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrubberColors {
    /// Unplayed track.
    pub track: Hsla,
    /// Played fill.
    pub fill: Hsla,
    /// Knob.
    pub knob: Hsla,
    /// Keyboard focus ring colour.
    pub focus_ring: Hsla,
    /// Whether the knob casts a small shadow (on fields).
    pub knob_shadow: bool,
}

impl ScrubberColors {
    /// Scrubber on the window (floating player).
    pub fn window(cx: &App) -> Self {
        let c = cx.theme().colors;
        Self {
            track: c.hairline,
            fill: c.ink_secondary,
            knob: c.ink,
            focus_ring: window_focus_ring(cx),
            knob_shadow: false,
        }
    }

    /// Scrubber on a book field.
    pub fn field(book: &BookPalette, knob_shadow: bool) -> Self {
        Self {
            track: book.on_field_track,
            fill: book.on_field,
            knob: book.on_field,
            focus_ring: field_focus_ring(book),
            knob_shadow,
        }
    }
}

/// Knob shadow alpha on fields (`0 1px 4px` black 35%).
const KNOB_SHADOW: (f32, f32, f32) = (1.0, 4.0, 0.35);

/// A horizontal playback position bar with a round knob. Click, drag, or use
/// arrow keys / Home / End when focused to seek.
#[derive(IntoElement)]
pub struct Scrubber {
    id: ElementId,
    fraction: f32,
    colors: ScrubberColors,
    track: f32,
    knob: f32,
    hit: f32,
    step: f32,
    large_step: f32,
    aria_label: Option<SharedString>,
    aria_value: Option<SharedString>,
    on_seek: Option<SeekHandler>,
}

impl Scrubber {
    /// A scrubber at `fraction` (clamped to 0..=1).
    pub fn new(id: impl Into<ElementId>, fraction: f32, colors: ScrubberColors) -> Self {
        Self {
            id: id.into(),
            fraction: fraction.clamp(0.0, 1.0),
            colors,
            track: size::SCRUBBER_TRACK,
            knob: size::SCRUBBER_KNOB,
            hit: 0.0,
            step: 0.05,
            large_step: 0.10,
            aria_label: None,
            aria_value: None,
            on_seek: None,
        }
    }

    /// Track thickness and knob diameter.
    pub fn thickness(mut self, track: f32, knob: f32) -> Self {
        self.track = track;
        self.knob = knob;
        self
    }

    /// Makes the clickable strip at least `height` tall, centred on the track.
    pub fn hit_area(mut self, height: f32) -> Self {
        self.hit = height;
        self
    }

    /// Sets the fraction step for arrow keys and VoiceOver increment/decrement.
    pub fn step(mut self, step: f32) -> Self {
        self.step = step.clamp(0.005, 0.5);
        self.large_step = (self.step * 2.0).max(self.large_step).min(0.5);
        self
    }

    /// Sets the accessibility label announced by screen readers (e.g. "Chapter progress").
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    /// Sets the spoken current value (e.g. "12:34 of 45:00" or "80%").
    pub fn aria_value(mut self, value: impl Into<SharedString>) -> Self {
        self.aria_value = Some(value.into());
        self
    }

    /// Sets the seek handler.
    pub fn on_seek(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_seek = Some(Rc::new(handler));
        self
    }
}

fn fraction_at(bounds: Bounds<Pixels>, x: Pixels) -> f32 {
    let width = f32::from(bounds.size.width);
    if width <= 0.0 {
        return 0.0;
    }
    (f32::from(x - bounds.origin.x) / width).clamp(0.0, 1.0)
}

impl RenderOnce for Scrubber {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.colors;
        let bounds: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::default();
        // Kept between frames: a drag redraws the bar as it goes.
        let dragging = window
            .use_keyed_state(
                SharedString::from(format!("scrubber-drag-{:?}", self.id)),
                cx,
                |_, _| Rc::new(Cell::new(false)),
            )
            .read(cx)
            .clone();
        let knob_shadow = c.knob_shadow.then(|| {
            vec![
                BoxShadow::new(
                    px(0.0),
                    px(KNOB_SHADOW.0),
                    with_alpha(hex(mono::BLACK), KNOB_SHADOW.2),
                )
                .blur_radius(px(KNOB_SHADOW.1)),
            ]
        });
        let ring = c.focus_ring;
        let fraction = self.fraction;
        let step = self.step;
        let large_step = self.large_step;
        let a11y_label = self
            .aria_label
            .unwrap_or_else(|| SharedString::from("Progress"));
        let a11y_value = self.aria_value.unwrap_or_else(|| {
            SharedString::from(format!("{}%", (fraction * 100.0).round() as u32))
        });

        let height = self.hit.max(self.knob);
        let overhang = px(-self.knob / 2.0);
        let grab_selector = format!("{}-grab", self.id);
        div()
            .id(self.id)
            .relative()
            .w_full()
            .h(px(height))
            .rounded_full()
            .flex()
            .items_center()
            .child({
                let bounds = bounds.clone();
                let dragging = dragging.clone();
                let handler = self.on_seek.clone();
                canvas(
                    move |b, _, _| bounds.set(Some(b)),
                    // A drag that began on the bar follows the pointer anywhere in
                    // the window, so it needn't stay on the thin strip.
                    move |b, _, window, _| {
                        let Some(handler) = handler else { return };
                        let released = dragging.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            if !phase.bubble() || !dragging.get() {
                                return;
                            }
                            if event.pressed_button == Some(MouseButton::Left) {
                                handler(fraction_at(b, event.position.x), window, cx);
                            } else {
                                dragging.set(false);
                            }
                        });
                        window.on_mouse_event(move |_: &MouseUpEvent, _, _, _| released.set(false));
                    },
                )
                .absolute()
                .size_full()
            })
            .child(
                div()
                    .w_full()
                    .h(px(self.track))
                    .rounded_full()
                    .bg(c.track)
                    .child(
                        div()
                            .h_full()
                            .w(relative(fraction))
                            .rounded_full()
                            .bg(c.fill),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .top(px((height - self.knob) / 2.0))
                    .left(relative(fraction))
                    .ml(px(-self.knob / 2.0))
                    .size(px(self.knob))
                    .rounded_full()
                    .bg(c.knob)
                    .when_some(knob_shadow, |el, shadow| el.shadow(shadow)),
            )
            .when_some(self.on_seek, |el, handler| {
                let down = handler.clone();
                let down_bounds = bounds.clone();
                let key_handler = handler.clone();
                let inc_handler = handler.clone();
                let dec_handler = handler.clone();
                let set_handler = handler.clone();
                el.cursor_pointer()
                    .role(Role::Slider)
                    .aria_orientation(Orientation::Horizontal)
                    .aria_label(a11y_label)
                    .aria_value(a11y_value)
                    .aria_numeric_value(f64::from((fraction * 100.0).round()))
                    .aria_min_numeric_value(0.0)
                    .aria_max_numeric_value(100.0)
                    .aria_numeric_value_step(f64::from(step * 100.0))
                    .focusable()
                    .tab_index(0)
                    .key_context(SLIDER_CONTEXT)
                    .focus_visible(move |style| apply_focus_ring(style, ring, None))
                    .on_key_down(move |event, window, cx| {
                        let shift = event.keystroke.modifiers.shift;
                        let other_mods = event.keystroke.modifiers.control
                            || event.keystroke.modifiers.alt
                            || event.keystroke.modifiers.platform
                            || event.keystroke.modifiers.function;
                        if other_mods {
                            return;
                        }
                        let delta = if shift { large_step } else { step };
                        let next = match event.keystroke.key.as_str() {
                            "left" | "down" => Some((fraction - delta).clamp(0.0, 1.0)),
                            "right" | "up" => Some((fraction + delta).clamp(0.0, 1.0)),
                            "pagedown" => Some((fraction - large_step).clamp(0.0, 1.0)),
                            "pageup" => Some((fraction + large_step).clamp(0.0, 1.0)),
                            "home" => Some(0.0),
                            "end" => Some(1.0),
                            _ => None,
                        };
                        if let Some(next) = next {
                            cx.stop_propagation();
                            key_handler(next, window, cx);
                        }
                    })
                    .on_a11y_action(AccessibleAction::Increment, move |_, window, cx| {
                        inc_handler((fraction + step).clamp(0.0, 1.0), window, cx);
                    })
                    .on_a11y_action(AccessibleAction::Decrement, move |_, window, cx| {
                        dec_handler((fraction - step).clamp(0.0, 1.0), window, cx);
                    })
                    .on_a11y_action(AccessibleAction::SetValue, move |data, window, cx| {
                        if let Some(gpui_kit::accesskit::ActionData::NumericValue(v)) = data {
                            set_handler((*v as f32 / 100.0).clamp(0.0, 1.0), window, cx);
                        }
                    })
                    // As wide as the knob reaches: half of it hangs past each end.
                    .child(
                        div()
                            .debug_selector(|| grab_selector)
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(overhang)
                            .right(overhang)
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                                window.prevent_default();
                                dragging.set(true);
                                if let Some(b) = down_bounds.get() {
                                    down(fraction_at(b, event.position.x), window, cx);
                                }
                            }),
                    )
            })
    }
}

/// Chapter-segmented progress: finished chapters, the current chapter (with its
/// own fill), and the chapters still to come, separated by small gaps.
///
/// The three weights are flex-grow factors, so `done` and `rest` are chapter
/// counts and the current chapter counts as one.
#[derive(IntoElement)]
pub struct SegmentedProgress {
    done: f32,
    current: f32,
    rest: f32,
    fill: Option<Hsla>,
    track: Option<Hsla>,
}

impl SegmentedProgress {
    /// `done` and `rest` chapter counts, and the fraction of the current chapter played.
    pub fn new(done: f32, current: f32, rest: f32) -> Self {
        Self {
            done: done.max(0.0),
            current: current.clamp(0.0, 1.0),
            rest: rest.max(0.0),
            fill: None,
            track: None,
        }
    }

    /// Overrides the fill and track colours (accent and hairline by default).
    pub fn colors(mut self, fill: Hsla, track: Hsla) -> Self {
        self.fill = Some(fill);
        self.track = Some(track);
        self
    }
}

fn segment(weight: f32) -> gpui_kit::Div {
    let mut el = div()
        .h_full()
        .rounded_full()
        .flex_basis(px(0.0))
        .min_w(px(0.0));
    el.style().flex_grow = Some(weight);
    el
}

impl RenderOnce for SegmentedProgress {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let fill = self.fill.unwrap_or(theme.accent.fill);
        let track = self.track.unwrap_or(theme.colors.hairline);
        div()
            .flex()
            .w_full()
            .h(px(size::SEGMENTS))
            .gap(px(size::SEGMENT_GAP))
            .when(self.done > 0.0, |el| el.child(segment(self.done).bg(fill)))
            .child(
                // GPUI clips to rectangles, so the fill rounds its own leading
                // corners instead of relying on the segment's overflow clip.
                segment(1.0).bg(track).child(
                    div()
                        .h_full()
                        .w(relative(self.current))
                        .rounded_l_full()
                        .bg(fill),
                ),
            )
            .when(self.rest > 0.0, |el| el.child(segment(self.rest).bg(track)))
    }
}
