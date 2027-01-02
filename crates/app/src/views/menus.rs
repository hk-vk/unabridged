//! Pickers for the playback controls (chapters, sleep timer, speed): one
//! popover style with radio rows, in the colours of the surface it opens on.
use crate::*;
use gpui_kit::{
    Role, SharedString, Toggled, base::FocusTrapElement as _, component::popover::Popover,
};
use std::rc::Rc;
use ui::components::{
    AccessibleControlExt as _, MenuTrigger, NavDirection, nav_handles, window_focus_ring,
};

/// Sleep timer choices, in order.
pub(crate) const SLEEP_CHOICES: [&str; 6] = [
    "Off",
    "15 minutes",
    "30 minutes",
    "45 minutes",
    "1 hour",
    "End of chapter",
];

/// Playback speed presets.
pub(crate) const SPEEDS: [f32; 8] = [0.75, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5];
/// Fine speed step for the − and + buttons.
const SPEED_STEP: f32 = 0.05;

/// Colours of a picker: the player's book field, or the window.
#[derive(Clone, Copy)]
pub(crate) struct PickerColors {
    surface: gpui_kit::Hsla,
    pub(super) ink: gpui_kit::Hsla,
    pub(super) muted: gpui_kit::Hsla,
    pub(super) selected: gpui_kit::Hsla,
    pub(super) hairline: gpui_kit::Hsla,
    pub(super) focus_ring: gpui_kit::Hsla,
}

impl PickerColors {
    pub(crate) fn field(palette: &ui::theme::BookPalette) -> Self {
        Self {
            surface: palette.field_deep,
            ink: palette.on_field,
            muted: palette.on_field_muted,
            selected: palette.on_field_track,
            hairline: palette.on_field_track,
            focus_ring: palette.on_field,
        }
    }

    pub(crate) fn window(cx: &gpui_kit::App) -> Self {
        let colors = cx.theme().colors;
        Self {
            surface: colors.surface_raised,
            ink: colors.ink,
            muted: colors.ink_secondary,
            selected: colors.fill,
            hairline: colors.border,
            focus_ring: window_focus_ring(cx),
        }
    }
}

/// What picking a row does to the shell.
pub(crate) type Pick = Rc<dyn Fn(&mut Shell, &mut Context<Shell>)>;

/// One row of a picker.
struct Choice {
    label: String,
    detail: Option<String>,
    selected: bool,
    pick: Pick,
    /// − and + under the row; `None` for a step that can't go further.
    stepper: Option<Stepper>,
    /// How the row reads.
    style: RowStyle,
    /// Steps in from the left, for sections under a chapter.
    indent: u8,
    /// A disclosure chevron: whether it is open, and what toggling does.
    /// Toggling keeps the picker open.
    expand: Option<(bool, Pick)>,
    /// Optional font family override for rendering `label` in its own typeface.
    font_family: Option<SharedString>,
}

/// How a picker row reads.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RowStyle {
    /// A radio dot before the label: one of a set of settings.
    Radio,
    /// A plain row; the selected one is highlighted.
    Plain,
    /// A plain row in muted ink, for deeper sections.
    Quiet,
    /// A small heading over the rows after it, still clickable (a part).
    Heading,
    /// A caption between groups of radio rows; not clickable.
    Section,
    /// A group's row: its name, the choice made in it, and a chevron.
    /// Clicking it opens or closes the group and keeps the picker open.
    Disclosure,
}

struct Stepper {
    less: Option<Pick>,
    more: Option<Pick>,
}

type Choices = Rc<dyn Fn(&Shell) -> Vec<Choice>>;
type Header = Rc<dyn Fn(&Shell, PickerColors, gpui_kit::WeakEntity<Shell>) -> gpui_kit::AnyElement>;

/// A radio dot: a ring, filled with a centre dot when selected.
fn radio(selected: bool, colors: PickerColors) -> gpui_kit::Div {
    div()
        .flex_none()
        .size(px(18.))
        .rounded_full()
        .border_1()
        .border_color(if selected {
            colors.ink
        } else {
            colors.muted.opacity(0.6)
        })
        .flex()
        .items_center()
        .justify_center()
        .when(selected, |dot| {
            dot.bg(colors.ink)
                .child(div().size(px(7.)).rounded_full().bg(colors.surface))
        })
}

/// Dismiss callback invoked when a non-disclosure picker row is chosen.
type Dismiss = Rc<dyn Fn(&mut Window, &mut gpui_kit::App)>;

/// Builds the inner scrollable menu body shared by both `Popover` pickers and
/// right-click context menus. `rows` and `header_el` are built by the caller so
/// this works both from `Popover::content` and directly inside `Shell::render`
/// without re-entering `Entity<Shell>`.
#[allow(clippy::too_many_arguments)]
fn picker_body(
    id: &'static str,
    colors: PickerColors,
    header_el: Option<gpui_kit::AnyElement>,
    rows: Vec<Choice>,
    scroll: Option<gpui_kit::ScrollHandle>,
    focus: gpui_kit::FocusHandle,
    shell: gpui_kit::WeakEntity<Shell>,
    dismiss: Dismiss,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> gpui_kit::AnyElement {
    let interactive_count = rows
        .iter()
        .filter(|choice| choice.style != RowStyle::Section)
        .count();
    let handles = nav_handles(
        SharedString::from(format!("picker-rows-{id}")),
        interactive_count,
        window,
        cx,
    );
    let selected_nav_index = rows
        .iter()
        .filter(|choice| choice.style != RowStyle::Section)
        .position(|choice| choice.selected)
        .unwrap_or(0);
    let mut list = div()
        .id(SharedString::from(format!("picker-rows-{id}")))
        .role(Role::Menu)
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(px(4.))
        .max_h(px(380.))
        .overflow_y_scroll();
    if let Some(handle) = &scroll {
        list = list.track_scroll(handle);
    }
    let mut nav_index = 0usize;
    for (index, choice) in rows.into_iter().enumerate() {
        if choice.style == RowStyle::Section {
            list = list.child(
                div()
                    .px(px(10.))
                    .pt(px(12.))
                    .pb(px(4.))
                    .type_style(ui::text::FOOTNOTE_STRONG)
                    .text_color(colors.muted)
                    .child(choice.label),
            );
            continue;
        }
        let row_nav = nav_index;
        nav_index += 1;
        let stepper = choice.stepper;
        let pick = choice.pick.clone();
        let weak = shell.clone();
        let dismiss = dismiss.clone();
        let style = choice.style;
        let heading = style == RowStyle::Heading;
        let expanded_state = choice.expand.as_ref().map(|(open, _)| *open);
        let expand_for_keys = choice.expand.clone();
        let row_a11y_label = match (&choice.detail, style != RowStyle::Radio && choice.selected) {
            (Some(detail), true) => format!("{}, {detail}, current", choice.label),
            (Some(detail), false) => format!("{}, {detail}", choice.label),
            (None, true) => format!("{}, current", choice.label),
            (None, false) => choice.label.clone(),
        };
        let row_role = if style == RowStyle::Radio {
            Role::MenuItemRadio
        } else {
            Role::MenuItem
        };
        let disclosure = (style != RowStyle::Radio && choice.indent == 0 && !heading).then(|| {
            match choice.expand {
                Some((open, toggle)) => {
                    let glyph = ui::icon(if open {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    })
                    .size(px(12.))
                    .text_color(colors.muted);
                    if style == RowStyle::Disclosure {
                        div()
                            .flex_none()
                            .size(px(20.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(glyph)
                            .into_any_element()
                    } else {
                        let weak = shell.clone();
                        div()
                            .id(("picker-expand", index))
                            .flex_none()
                            .size(px(20.))
                            .rounded(px(ui::metrics::radius::POPUP))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(colors.selected))
                            .child(glyph)
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                let _ = weak.update(cx, |shell, cx| toggle(shell, cx));
                            })
                            .into_any_element()
                    }
                }
                None => div().flex_none().size(px(20.)).into_any_element(),
            }
        });
        let key_weak = shell.clone();
        list = list.child(
            div()
                .id(("picker-row", index))
                .flex()
                .items_center()
                .gap(px(if style == RowStyle::Radio { 10. } else { 6. }))
                .min_h(px(if heading { 28. } else { 36. }))
                .pl(px(match choice.indent {
                    _ if style == RowStyle::Radio || heading => 10.,
                    0 => 4.,
                    indent => 30. + f32::from(indent) * 14.,
                }))
                .pr(px(10.))
                .py(px(6.))
                .when(heading, |row| row.mt(px(8.)))
                .rounded(px(9.))
                .accessible_control(
                    row_role,
                    row_a11y_label,
                    colors.focus_ring,
                    None,
                    handles.get(row_nav),
                )
                .arrow_nav(handles.clone(), row_nav, NavDirection::Vertical, true)
                .when_some(expand_for_keys, |row, (open, toggle)| {
                    row.on_key_down(move |event, _, cx| {
                        if event.keystroke.modifiers.number_of_modifiers() != 0 {
                            return;
                        }
                        let want_toggle = matches!(
                            (event.keystroke.key.as_str(), open),
                            ("right", false) | ("left", true)
                        );
                        if want_toggle {
                            cx.stop_propagation();
                            let _ = key_weak.update(cx, |shell, cx| toggle(shell, cx));
                        }
                    })
                })
                .aria_selected(choice.selected)
                .when(style == RowStyle::Radio, |row| {
                    row.aria_toggled(if choice.selected {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                })
                .when_some(expanded_state, |row, open| row.aria_expanded(open))
                .cursor_pointer()
                .when(choice.selected, |row| row.bg(colors.selected))
                .when(!choice.selected, |row| {
                    row.hover(move |style| style.bg(colors.selected.opacity(0.5)))
                })
                .active(|style| style.opacity(0.8))
                .on_click(move |_, window, cx| {
                    let _ = weak.update(cx, |shell, cx| pick(shell, cx));
                    if style != RowStyle::Disclosure {
                        dismiss(window, cx);
                    }
                })
                .when(style == RowStyle::Radio, |row| {
                    row.child(radio(choice.selected, colors))
                })
                .children(disclosure)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .type_style(match style {
                            RowStyle::Heading => ui::text::FOOTNOTE_STRONG,
                            _ if choice.selected => ui::text::BODY_STRONG,
                            RowStyle::Plain if choice.indent == 0 => ui::text::BODY_MEDIUM,
                            _ => ui::text::BODY,
                        })
                        .when_some(choice.font_family, |el, family| el.font_family(family))
                        .text_color(match style {
                            RowStyle::Heading | RowStyle::Quiet if !choice.selected => colors.muted,
                            _ => colors.ink,
                        })
                        .child(choice.label),
                )
                .children(choice.detail.map(|detail| {
                    div()
                        .flex_none()
                        .type_style(ui::text::CAPTION.tabular())
                        .text_color(colors.muted)
                        .child(detail)
                })),
        );
        if let Some(stepper) = stepper {
            let step = |id: &'static str, icon: Icon, tooltip: &'static str, pick: Option<Pick>| {
                let button = IconButton::new((id, index), icon, 14.)
                    .hit_area(28.)
                    .focus_ring_color(colors.focus_ring)
                    .tooltip(tooltip);
                match pick {
                    Some(pick) => {
                        let weak = shell.clone();
                        button
                            .color(colors.ink)
                            .hover_fill(colors.selected)
                            .on_click(move |_, _, cx| {
                                let _ = weak.update(cx, |shell, cx| pick(shell, cx));
                            })
                    }
                    None => button
                        .color(colors.muted.opacity(0.4))
                        .on_click(|_, _, _| {}),
                }
            };
            list = list.child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(4.))
                    .px(px(4.))
                    .child(step(
                        "picker-less",
                        Icon::Minus,
                        "Fewer chapters",
                        stepper.less,
                    ))
                    .child(step(
                        "picker-more",
                        Icon::Plus,
                        "More chapters",
                        stepper.more,
                    )),
            );
        }
    }
    let nav_handles_for_open = handles;
    div()
        .id(SharedString::from(format!("picker-body-{id}")))
        .track_focus(&focus)
        .focus_trap(SharedString::from(format!("picker-trap-{id}")), &focus)
        .flex()
        .flex_col()
        .gap(px(4.))
        .on_key_down(move |event, window, cx| {
            if event.keystroke.modifiers.number_of_modifiers() != 0
                || nav_handles_for_open.is_empty()
            {
                return;
            }
            let target = match event.keystroke.key.as_str() {
                "down" | "up" => Some(selected_nav_index.min(nav_handles_for_open.len() - 1)),
                "home" => Some(0),
                "end" => Some(nav_handles_for_open.len() - 1),
                _ => None,
            };
            if let Some(target) = target {
                cx.stop_propagation();
                nav_handles_for_open[target].focus(window, cx);
            }
        })
        .children(header_el)
        .child(list)
        .into_any_element()
}

/// A popover of radio rows opened from `trigger`. Rows are rebuilt from the
/// shell on every render, so the selection stays live; picking one closes it.
#[allow(clippy::too_many_arguments)]
fn picker(
    id: &'static str,
    anchor: gpui_kit::Anchor,
    width: f32,
    colors: PickerColors,
    trigger: impl IntoElement,
    trigger_label: impl Into<SharedString>,
    header: Option<Header>,
    choices: Choices,
    scroll: Option<gpui_kit::ScrollHandle>,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> impl IntoElement {
    let shell = cx.entity().downgrade();
    let on_open_scroll = scroll.clone();
    let choices_for_open = choices.clone();
    let shell_for_open = shell.clone();
    let trigger_label: SharedString = trigger_label.into();
    let container_focus = window
        .use_keyed_state(
            SharedString::from(format!("picker-focus-{id}")),
            cx,
            |_, cx| cx.focus_handle(),
        )
        .read(cx)
        .clone();
    let content_focus = container_focus.clone();
    Popover::new(id)
        .anchor(anchor)
        .track_focus(&container_focus)
        .trigger(
            MenuTrigger::new(format!("{id}-trigger"), trigger)
                .aria_label(trigger_label)
                .focus_ring_color(colors.focus_ring),
        )
        .w(px(width))
        .p(px(6.))
        .rounded(px(14.))
        .bg(colors.surface)
        .border_1()
        .border_color(colors.hairline)
        .on_open_change(move |open, _, cx| {
            // Open on the selected row.
            if *open
                && let Some(handle) = &on_open_scroll
                && let Some(shell) = shell_for_open.upgrade()
                && let Some(index) = choices_for_open(shell.read(cx))
                    .iter()
                    .position(|choice| choice.selected)
            {
                handle.scroll_to_top_of_item(index.saturating_sub(2));
            }
        })
        .content(move |_, window, cx| {
            let Some(entity) = shell.upgrade() else {
                return div().into_any_element();
            };
            let rows = choices(entity.read(cx));
            let header_el = header
                .as_ref()
                .map(|header| header(entity.read(cx), colors, shell.clone()));
            let popover = cx.entity();
            let dismiss: Dismiss = Rc::new(move |window, cx| {
                popover.update(cx, |state, cx| state.dismiss(window, cx));
            });
            picker_body(
                id,
                colors,
                header_el,
                rows,
                scroll.clone(),
                content_focus.clone(),
                shell.clone(),
                dismiss,
                window,
                cx,
            )
        })
}

/// A popover with its own contents, opened from `trigger`, that stays open while
/// they are used. `content` gets the handle to focus when it opens.
/// `trigger_focus` lets something else put the focus back on the trigger.
#[allow(clippy::too_many_arguments)]
pub(super) fn panel(
    id: &'static str,
    width: f32,
    trigger: impl IntoElement,
    trigger_label: impl Into<SharedString>,
    trigger_focus: Option<gpui_kit::FocusHandle>,
    content: impl Fn(
        &gpui_kit::Entity<Shell>,
        PickerColors,
        &mut Window,
        &mut gpui_kit::App,
    ) -> gpui_kit::Div
    + 'static,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> impl IntoElement {
    let colors = PickerColors::window(cx);
    let shell = cx.entity().downgrade();
    let focus = window
        .use_keyed_state(
            SharedString::from(format!("panel-focus-{id}")),
            cx,
            |_, cx| cx.focus_handle(),
        )
        .read(cx)
        .clone();
    Popover::new(id)
        .anchor(gpui_kit::Anchor::TopRight)
        .track_focus(&focus)
        .trigger(
            MenuTrigger::new(format!("{id}-trigger"), trigger)
                .rounded(ui::metrics::radius::FIELD)
                .aria_label(trigger_label)
                .focus_ring_color(colors.focus_ring)
                .when_some(trigger_focus, MenuTrigger::focus_handle),
        )
        .w(px(width))
        .p(px(6.))
        .rounded(px(12.))
        // Its shadow already draws the edge.
        .border_0()
        .bg(colors.surface)
        .content(move |_, window, cx| {
            let Some(shell) = shell.upgrade() else {
                return div().into_any_element();
            };
            content(&shell, colors, window, cx)
                .id(SharedString::from(format!("panel-{id}")))
                .track_focus(&focus)
                .focus_trap(SharedString::from(format!("panel-trap-{id}")), &focus)
                .into_any_element()
        })
}

/// The local time `after` from now, like "11:45 PM".
fn wall_clock_in(after: std::time::Duration) -> String {
    let at = chrono::Local::now() + chrono::Duration::from_std(after).unwrap_or_default();
    at.format("%-I:%M %p").to_string()
}

/// A small caption above the rows.
pub(super) fn title(text: &'static str, colors: PickerColors) -> gpui_kit::AnyElement {
    div()
        .px(px(10.))
        .pt(px(6.))
        .pb(px(4.))
        .type_style(ui::text::FOOTNOTE_STRONG)
        .text_color(colors.muted)
        .child(text)
        .into_any_element()
}

/// The button that opens a picker above a list of books.
pub(super) fn picker_trigger(label: String, window: &Window, cx: &gpui_kit::App) -> gpui_kit::Div {
    let theme = cx.theme();
    div()
        .h(px(ui::metrics::size::TOOLBAR_BUTTON))
        .pl(px(11.))
        .pr(px(9.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .rounded(px(ui::metrics::radius::CHIP))
        .elevation(Elevation::Chip, theme, window)
        .type_style(ui::text::CAPTION_MEDIUM)
        .text_color(theme.colors.ink)
        .whitespace_nowrap()
        .child(label)
        .child(
            ui::icon(Icon::ChevronDown)
                .size(px(13.))
                .text_color(theme.colors.ink_secondary),
        )
}

/// One row of [`Shell::option_picker`]: its label, whether it's the choice
/// now, and what choosing it does.
pub(crate) struct PickerOption {
    pub(crate) label: String,
    pub(crate) selected: bool,
    pub(crate) pick: Pick,
}

impl Shell {
    /// A button naming the current choice that opens a list of them.
    /// `purpose` says what is being chosen, for screen readers.
    pub(crate) fn option_picker(
        &self,
        id: &'static str,
        purpose: &str,
        anchor: gpui_kit::Anchor,
        options: impl Fn(&Shell) -> Vec<PickerOption> + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let current = options(self)
            .into_iter()
            .find(|option| option.selected)
            .map(|option| option.label)
            .unwrap_or_default();
        let trigger = picker_trigger(current.clone(), window, cx);
        let choices: Choices = Rc::new(move |shell: &Shell| {
            options(shell)
                .into_iter()
                .map(|option| Choice {
                    label: option.label,
                    detail: None,
                    selected: option.selected,
                    pick: option.pick,
                    stepper: None,
                    style: RowStyle::Radio,
                    indent: 0,
                    expand: None,
                    font_family: None,
                })
                .collect()
        });
        picker(
            id,
            anchor,
            270.,
            PickerColors::window(cx),
            trigger,
            format!("{purpose}, {current}"),
            None,
            choices,
            None,
            window,
            cx,
        )
    }

    /// The chapter picker: every chapter, the playing one selected.
    pub(crate) fn chapter_picker(
        &self,
        id: &'static str,
        anchor: gpui_kit::Anchor,
        colors: PickerColors,
        trigger: impl IntoElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let choices: Choices = Rc::new(|shell: &Shell| {
            let Some(active) = &shell.player else {
                return Vec::new();
            };
            let current = active.timeline().chapter.map(|(index, _)| index);
            let duration = active.player.duration().max(1.);
            let name = |index: usize, title: &str| {
                if title.is_empty() {
                    format!("Chapter {}", index + 1)
                } else {
                    title.to_string()
                }
            };
            let seek = |start_ms: u64| -> Pick {
                let target = (start_ms as f64 / 1000. / duration).clamp(0., 1.) as f32;
                Rc::new(move |shell, cx| shell.seek_fraction(target, cx))
            };
            // Without an outline (it hasn't loaded), one plain row each.
            if active.outline.len() != active.chapters.len() {
                return active
                    .chapters
                    .iter()
                    .enumerate()
                    .map(|(index, chapter)| Choice {
                        label: name(index, &chapter.title),
                        detail: Some(model::format::clock(std::time::Duration::from_millis(
                            chapter.length_ms,
                        ))),
                        selected: current == Some(index),
                        pick: seek(chapter.start_offset_ms),
                        stepper: None,
                        style: RowStyle::Plain,
                        indent: 0,
                        expand: None,
                        font_family: None,
                    })
                    .collect();
            }
            // The chapter playing is open; others show one row until opened.
            let playing = current.map(|index| active.outline[index].chapter);
            let is_open = |chapter: usize| {
                (playing == Some(chapter)) != shell.chapters_toggled.contains(&chapter)
            };
            let has_sections = |chapter: usize| {
                active.outline.iter().any(|entry| {
                    entry.chapter == chapter && matches!(entry.level, Level::Section(_))
                })
            };
            active
                .chapters
                .iter()
                .zip(&active.outline)
                .enumerate()
                .filter(|(_, (_, entry))| match entry.level {
                    Level::Section(_) => is_open(entry.chapter),
                    _ => true,
                })
                .map(|(index, (chapter, entry))| {
                    let (style, indent) = match entry.level {
                        Level::Part => (RowStyle::Heading, 0),
                        Level::Chapter => (RowStyle::Plain, 0),
                        Level::Section(1) => (RowStyle::Plain, 1),
                        Level::Section(depth) => (RowStyle::Quiet, depth.min(3)),
                    };
                    let number = entry.chapter;
                    let expand = (entry.level == Level::Chapter && has_sections(number)).then(
                        || -> (bool, Pick) {
                            (
                                is_open(number),
                                Rc::new(move |shell: &mut Shell, cx: &mut Context<Shell>| {
                                    if !shell.chapters_toggled.remove(&number) {
                                        shell.chapters_toggled.insert(number);
                                    }
                                    cx.notify();
                                }),
                            )
                        },
                    );
                    Choice {
                        label: name(index, &chapter.title),
                        // The entry's own playing time, not its span: the
                        // player counts down the leaf alone, so a chapter or
                        // section holding smaller ones shows only its own
                        // stretch before the first of them.
                        detail: (chapter.length_ms > 0).then(|| {
                            model::format::clock(std::time::Duration::from_millis(
                                chapter.length_ms,
                            ))
                        }),
                        selected: current == Some(index),
                        pick: seek(chapter.start_offset_ms),
                        stepper: None,
                        style,
                        indent,
                        expand,
                        font_family: None,
                    }
                })
                .collect()
        });
        let trigger_label = self
            .player
            .as_ref()
            .and_then(|active| {
                let (index, name) = active.timeline().chapter?;
                let (number, total) = active.chapter_number(index);
                Some(format!("Chapters, {name}, {number} of {total}"))
            })
            .unwrap_or_else(|| "Chapters".to_string());
        picker(
            id,
            anchor,
            380.,
            colors,
            trigger,
            trigger_label,
            Some(Rc::new(|_, colors, _| title("Chapters", colors))),
            choices,
            Some(self.chapter_picker_scroll.clone()),
            window,
            cx,
        )
    }

    /// The sleep timer picker, with when each choice would stop playback.
    pub(crate) fn sleep_picker(
        &self,
        id: &'static str,
        anchor: gpui_kit::Anchor,
        colors: PickerColors,
        trigger: impl IntoElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let choices: Choices = Rc::new(|shell: &Shell| {
            let current = if matches!(shell.sleep, SleepTimer::Off) {
                "Off"
            } else {
                shell.sleep_choice
            };
            let count = shell.sleep_chapters();
            // Chapters left (this one included) and time to the end of `count`.
            let chapters = shell.chapter_sleep_span(count);
            SLEEP_CHOICES
                .into_iter()
                .filter(|choice| *choice != "End of chapter" || chapters.is_some())
                .map(|choice| {
                    let minutes = match choice {
                        "15 minutes" => Some(15),
                        "30 minutes" => Some(30),
                        "45 minutes" => Some(45),
                        "1 hour" => Some(60),
                        _ => None,
                    };
                    let detail = match (choice, minutes) {
                        (_, Some(minutes)) => Some(format!(
                            "until {}",
                            wall_clock_in(std::time::Duration::from_secs(minutes * 60))
                        )),
                        ("End of chapter", _) => chapters.map(|(_, left)| {
                            format!(
                                "in {}",
                                model::format::clock(model::format::at_speed(
                                    std::time::Duration::from_secs(left as u64),
                                    shell.listening_rate()
                                ))
                            )
                        }),
                        _ => None,
                    };
                    let chapter_row = choice == "End of chapter";
                    let label = if chapter_row && count > 1 {
                        format!("End of {count} chapters")
                    } else {
                        choice.to_string()
                    };
                    let stepper = chapters.filter(|_| chapter_row).map(|(left, _)| Stepper {
                        less: (count > 1).then(|| -> Pick {
                            Rc::new(move |shell, cx| shell.set_sleep_chapters(count - 1, cx))
                        }),
                        more: (count < left).then(|| -> Pick {
                            Rc::new(move |shell, cx| shell.set_sleep_chapters(count + 1, cx))
                        }),
                    });
                    Choice {
                        label,
                        detail,
                        selected: choice == current,
                        pick: Rc::new(move |shell, cx| shell.set_sleep(choice, cx)),
                        stepper,
                        style: RowStyle::Radio,
                        indent: 0,
                        expand: None,
                        font_family: None,
                    }
                })
                .collect()
        });
        let trigger_label = self.sleep.label(std::time::Instant::now());
        picker(
            id,
            anchor,
            260.,
            colors,
            trigger,
            trigger_label,
            Some(Rc::new(|_, colors, _| title("Stop playing", colors))),
            choices,
            None,
            window,
            cx,
        )
    }

    /// Shared header and rows for both the `Aa` popover and the right-click
    /// context menu on Read along lines.
    fn read_along_view_parts(cx: &gpui_kit::App) -> (Header, Choices) {
        let settings = cx.theme().settings.clone();
        let active_font = settings.read_along_font_family();
        let choices_settings = settings.clone();
        let choices_active_font = active_font.clone();
        let choices: Choices = Rc::new(move |shell: &Shell| {
            let radio = |label: &str, selected: bool, pick: Pick| Choice {
                label: label.to_string(),
                detail: None,
                selected,
                pick,
                stepper: None,
                style: RowStyle::Radio,
                indent: 0,
                expand: None,
                font_family: None,
            };
            // Disclosure groups, each showing its current choice and opening
            // to its options; one open at a time keeps the menu short.
            let group = |which: u8, label: &str, choice: &str| {
                let open = shell.read_along_menu_open == Some(which);
                let toggle: Pick = Rc::new(move |shell: &mut Shell, cx: &mut Context<Shell>| {
                    shell.read_along_menu_open =
                        (shell.read_along_menu_open != Some(which)).then_some(which);
                    shell.confirm_retranscribe_book = false;
                    cx.notify();
                });
                Choice {
                    label: label.to_string(),
                    detail: Some(choice.to_string()),
                    selected: false,
                    pick: toggle.clone(),
                    stepper: None,
                    style: RowStyle::Disclosure,
                    indent: 0,
                    expand: Some((open, toggle)),
                    font_family: None,
                }
            };
            let style = |on: bool| if on { "Word by word" } else { "Sentences" };
            let active_font_label =
                ui::typography::read_along_font_label(choices_active_font.as_ref());
            let mut rows = vec![group(3, "Font", active_font_label)];
            if shell.read_along_menu_open == Some(3) {
                for entry in fonts::picker_fonts(
                    choices_active_font.as_ref(),
                    &shell.recent_fonts,
                    &shell.custom_fonts,
                    &shell.system_fonts,
                ) {
                    let fam = SharedString::from(entry.family);
                    rows.push(Choice {
                        label: entry.label,
                        detail: entry.detail,
                        selected: entry.selected,
                        pick: Rc::new({
                            let fam = fam.clone();
                            move |shell, cx| shell.set_read_along_font(fam.clone(), cx)
                        }),
                        stepper: None,
                        style: RowStyle::Radio,
                        indent: 0,
                        expand: None,
                        font_family: Some(fam),
                    });
                }
                rows.push(Choice {
                    label: "Search & add fonts…".to_string(),
                    detail: Some(views::font_picker::font_picker_shortcut_hint().to_string()),
                    selected: false,
                    pick: Rc::new(|shell, cx| shell.open_font_picker(cx)),
                    stepper: None,
                    style: RowStyle::Quiet,
                    indent: 0,
                    expand: None,
                    font_family: None,
                });
            }
            rows.push(group(
                2,
                "Style",
                style(choices_settings.read_along_word_by_word),
            ));
            if shell.read_along_menu_open == Some(2) {
                rows.extend([false, true].into_iter().map(|on| {
                    radio(
                        style(on),
                        choices_settings.read_along_word_by_word == on,
                        Rc::new(move |shell, cx| shell.set_read_along_word_by_word(on, cx)),
                    )
                }));
            }
            rows.push(group(
                0,
                "Current line",
                choices_settings.read_along_anchor.label(),
            ));
            if shell.read_along_menu_open == Some(0) {
                rows.extend(ui::theme::ReadAlongAnchor::ALL.into_iter().map(|place| {
                    radio(
                        place.label(),
                        choices_settings.read_along_anchor == place,
                        Rc::new(move |shell, cx| shell.set_read_along_anchor(place, cx)),
                    )
                }));
            }
            rows.push(group(
                1,
                "Lines ahead",
                choices_settings.read_along_ahead.label(),
            ));
            if shell.read_along_menu_open == Some(1) {
                rows.extend(ui::theme::ReadAlongAhead::ALL.into_iter().map(|ahead| {
                    radio(
                        ahead.label(),
                        choices_settings.read_along_ahead == ahead,
                        Rc::new(move |shell, cx| shell.set_read_along_ahead(ahead, cx)),
                    )
                }));
            }
            let can_transcribe = shell.read_along.as_ref().is_some_and(|read| {
                !read.locale.is_empty()
                    && !read.downloading
                    && read.job.lock().is_ok_and(|job| {
                        !matches!(
                            job.phase,
                            transcript::Phase::NeedsModel
                                | transcript::Phase::Downloading(_)
                                | transcript::Phase::Unsupported(_)
                        )
                    })
            });
            if can_transcribe {
                let (done, total) = shell.chapter_transcription_counts();
                let all_done = total > 0 && done >= total;
                let streamed = shell.active_book_is_streamed();
                let active_whole = !all_done
                    && !streamed
                    && shell.player.as_ref().is_some_and(|p| {
                        shell.transcribe_whole_book_asin.as_ref() == Some(&p.asin)
                    });
                let status = if all_done {
                    "Book ready".to_string()
                } else if active_whole || (done > 0 && total > 1) {
                    format!("{done} / {total}")
                } else {
                    String::new()
                };
                rows.push(group(4, "Transcribe", &status));
                if shell.read_along_menu_open == Some(4) {
                    rows.push(Choice {
                        label: "This chapter".to_string(),
                        detail: Some("Re-transcribe".to_string()),
                        selected: false,
                        pick: Rc::new(|shell, cx| {
                            shell.read_along_menu_open = None;
                            shell.retranscribe_chapter(cx);
                        }),
                        stepper: None,
                        style: RowStyle::Quiet,
                        indent: 0,
                        expand: None,
                        font_family: None,
                    });
                    if !streamed && total > 1 {
                        if all_done {
                            let toggle_confirm: Pick = Rc::new(|shell, cx| {
                                shell.confirm_retranscribe_book = !shell.confirm_retranscribe_book;
                                cx.notify();
                            });
                            rows.push(Choice {
                                label: "Re-transcribe book".to_string(),
                                detail: None,
                                selected: false,
                                pick: toggle_confirm.clone(),
                                stepper: None,
                                style: RowStyle::Disclosure,
                                indent: 0,
                                expand: Some((shell.confirm_retranscribe_book, toggle_confirm)),
                                font_family: None,
                            });
                            if shell.confirm_retranscribe_book {
                                rows.push(Choice {
                                    label: "Clear all & re-transcribe".to_string(),
                                    detail: None,
                                    selected: false,
                                    pick: Rc::new(|shell, cx| {
                                        shell.read_along_menu_open = None;
                                        shell.transcribe_whole_book(cx);
                                    }),
                                    stepper: None,
                                    style: RowStyle::Quiet,
                                    indent: 1,
                                    expand: None,
                                    font_family: None,
                                });
                            }
                        } else if active_whole {
                            rows.push(Choice {
                                label: "Stop whole book".to_string(),
                                detail: Some(format!("{done} / {total}")),
                                selected: false,
                                pick: Rc::new(|shell, cx| {
                                    shell.read_along_menu_open = None;
                                    shell.stop_transcribe_whole_book(cx);
                                }),
                                stepper: None,
                                style: RowStyle::Quiet,
                                indent: 0,
                                expand: None,
                                font_family: None,
                            });
                        } else {
                            rows.push(Choice {
                                label: "Whole book".to_string(),
                                detail: Some("From playhead".to_string()),
                                selected: false,
                                pick: Rc::new(|shell, cx| {
                                    shell.read_along_menu_open = None;
                                    shell.transcribe_whole_book(cx);
                                }),
                                stepper: None,
                                style: RowStyle::Quiet,
                                indent: 0,
                                expand: None,
                                font_family: None,
                            });
                        }
                    }
                }
            }
            rows
        });
        // Text size on top: − and + round buttons either side of a sample
        // "Aa" at the current size, with a dot per step below.
        let step_now = usize::from(settings.read_along_step);
        let at_min = settings.with_read_along_step(-1) == settings;
        let at_max = settings.with_read_along_step(1) == settings;
        let header_font = active_font;
        let header: Header = Rc::new(move |_: &Shell, colors, weak| {
            let step = |id: &'static str, icon: Icon, delta: i8, off: bool| {
                let weak = weak.clone();
                let label = if delta < 0 {
                    "Smaller read along text"
                } else {
                    "Larger read along text"
                };
                div()
                    .id(id)
                    .flex_none()
                    .size(px(32.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(if off {
                        colors.hairline
                    } else {
                        colors.muted.opacity(0.6)
                    })
                    .child(ui::icon(icon).size(px(14.)).text_color(if off {
                        colors.muted.opacity(0.35)
                    } else {
                        colors.ink
                    }))
                    .accessible_control(Role::Button, label, colors.focus_ring, None, None)
                    .when(!off, |el| {
                        el.cursor_pointer()
                            .hover(|style| style.bg(colors.selected))
                            .active(|style| style.opacity(0.72))
                            .on_click(move |_, _, cx| {
                                let _ = weak
                                    .update(cx, |shell, cx| shell.step_read_along_size(delta, cx));
                            })
                    })
            };
            let scale =
                ui::theme::READ_ALONG_SCALES[step_now.min(ui::theme::READ_ALONG_SCALES.len() - 1)];
            div()
                .px(px(6.))
                .pt(px(6.))
                .pb(px(8.))
                .mb(px(2.))
                .border_b_1()
                .border_color(colors.hairline)
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .px(px(4.))
                        .type_style(ui::text::FOOTNOTE_STRONG)
                        .text_color(colors.muted)
                        .child("Text size"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(step("read-along-smaller", Icon::Minus, -1, at_min))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .h(px(40.))
                                        .flex()
                                        .items_center()
                                        .font_family(header_font.clone())
                                        .text_size(px(16. * scale))
                                        .text_color(colors.ink)
                                        .child("Aa"),
                                )
                                .child(div().flex().gap(px(4.)).children(
                                    (0..ui::theme::READ_ALONG_SCALES.len()).map(|index| {
                                        div().size(px(4.)).rounded_full().bg(if index <= step_now {
                                            colors.ink
                                        } else {
                                            colors.muted.opacity(0.35)
                                        })
                                    }),
                                )),
                        )
                        .child(step("read-along-larger", Icon::Plus, 1, at_max)),
                )
                .into_any_element()
        });
        (header, choices)
    }

    /// Read along's view: text size, font, sentences or word by word, where
    /// the spoken line sits, and whether the lines ahead of it show.
    pub(crate) fn read_along_view_picker(
        &self,
        id: &'static str,
        anchor: gpui_kit::Anchor,
        colors: PickerColors,
        trigger: impl IntoElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (header, choices) = Self::read_along_view_parts(cx);
        picker(
            id,
            anchor,
            258.,
            colors,
            trigger,
            "Read along text and display options",
            Some(header),
            choices,
            None,
            window,
            cx,
        )
    }

    /// Opens the Read along options context menu at `position` (right-click on
    /// Read along transcript lines).
    pub(crate) fn open_read_along_context_menu(
        &mut self,
        position: gpui_kit::Point<gpui_kit::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.read_along_context_menu_return_focus = window.focused(cx);
        self.read_along_context_menu = Some(position);
        self.read_along_context_menu_needs_focus = true;
        cx.notify();
    }

    pub(crate) fn close_read_along_context_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.read_along_context_menu = None;
        self.read_along_context_menu_needs_focus = false;
        if let Some(previous) = self.read_along_context_menu_return_focus.take() {
            previous.focus(window, cx);
        }
        cx.notify();
    }

    /// Renders the Read along right-click context menu anchored at the click
    /// point, showing the exact same controls as the `Aa` popover.
    pub(crate) fn read_along_context_menu_view(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let position = self.read_along_context_menu?;
        let container_focus = window
            .use_keyed_state("read-along-context-menu-focus", cx, |_, cx| {
                cx.focus_handle()
            })
            .read(cx)
            .clone();
        if self.read_along_context_menu_needs_focus {
            self.read_along_context_menu_needs_focus = false;
            container_focus.focus(window, cx);
        }
        let cover_palette = self
            .player
            .as_ref()
            .and_then(|active| self.palettes.get(&active.asin).copied());
        let palette = cx.theme().book_palette(cover_palette);
        let colors = PickerColors::field(&palette);
        let (header, choices) = Self::read_along_view_parts(cx);
        let shell = cx.entity().downgrade();
        let dismiss_shell = shell.clone();
        let dismiss: Dismiss = Rc::new(move |window, cx| {
            let _ = dismiss_shell.update(cx, |this, cx| {
                this.close_read_along_context_menu(window, cx);
            });
        });
        let rows = choices(self);
        let header_el = Some(header(self, colors, shell.clone()));
        let body = picker_body(
            "read-along-context-menu",
            colors,
            header_el,
            rows,
            None,
            container_focus,
            shell,
            dismiss,
            window,
            cx,
        );
        let menu = div()
            .id("read-along-context-menu-surface")
            // The lines underneath seek when clicked and scroll with the wheel,
            // and Space and the arrows drive playback outside a menu.
            .occlude()
            .key_context("BookMenu")
            .w(px(258.))
            .p(px(6.))
            .rounded(px(14.))
            .bg(colors.surface)
            .text_color(colors.ink)
            .font_family(ui::typography::family::UI)
            .border_1()
            .border_color(colors.hairline)
            .shadow_lg()
            .on_key_down(
                cx.listener(|this, event: &gpui_kit::KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape"
                        && event.keystroke.modifiers.number_of_modifiers() == 0
                    {
                        cx.stop_propagation();
                        this.close_read_along_context_menu(window, cx);
                    }
                }),
            )
            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                this.close_read_along_context_menu(window, cx);
            }))
            .child(body);

        Some(
            gpui_kit::deferred(
                gpui_kit::anchored()
                    .position(position)
                    .snap_to_window_with_margin(px(8.))
                    .child(menu),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    /// The speed picker: the exact rate with − and + for fine steps, over
    /// common presets.
    pub(crate) fn speed_picker(
        &self,
        id: &'static str,
        anchor: gpui_kit::Anchor,
        colors: PickerColors,
        trigger: impl IntoElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let choices: Choices = Rc::new(|shell: &Shell| {
            let rate = shell.player.as_ref().map(|active| active.player.rate());
            SPEEDS
                .into_iter()
                .map(|speed| Choice {
                    label: model::format::speed(speed),
                    detail: (speed == 1.0).then(|| "Normal".to_string()),
                    selected: rate.is_some_and(|rate| (rate - speed).abs() < 0.01),
                    pick: Rc::new(move |shell, cx| shell.set_speed(speed, cx)),
                    stepper: None,
                    style: RowStyle::Radio,
                    indent: 0,
                    expand: None,
                    font_family: None,
                })
                .collect()
        });
        let header: Header = Rc::new(|shell: &Shell, colors, weak| {
            let rate = shell
                .player
                .as_ref()
                .map(|active| active.player.rate())
                .unwrap_or(1.);
            let step =
                |id: &'static str, icon: Icon, delta: f32, weak: gpui_kit::WeakEntity<Shell>| {
                    IconButton::new(id, icon, 14.)
                        .hit_area(32.)
                        .color(colors.ink)
                        .focus_ring_color(colors.focus_ring)
                        .hover_fill(colors.selected)
                        .tooltip(if delta < 0. { "Slower" } else { "Faster" })
                        .on_click(move |_, _, cx| {
                            let next = ((rate + delta) * 100.).round() / 100.;
                            let _ = weak
                                .update(cx, |shell, cx| shell.set_speed(next.clamp(0.5, 3.0), cx));
                        })
                };
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(6.))
                .pt(px(6.))
                .pb(px(8.))
                .mb(px(2.))
                .border_b_1()
                .border_color(colors.hairline)
                .child(step("speed-slower", Icon::Minus, -SPEED_STEP, weak.clone()))
                .child(
                    div()
                        .type_style(ui::text::SPEED)
                        .text_color(colors.ink)
                        .child(model::format::speed(rate)),
                )
                .child(step("speed-faster", Icon::Plus, SPEED_STEP, weak))
                .into_any_element()
        });
        let rate = self
            .player
            .as_ref()
            .map(|active| active.player.rate())
            .unwrap_or(1.);
        picker(
            id,
            anchor,
            220.,
            colors,
            trigger,
            format!("Playback speed, {}", model::format::speed(rate)),
            Some(header),
            choices,
            None,
            window,
            cx,
        )
    }
}
