//! Library's filters: the menu that ticks them, and a pill for each one that's on.
use super::menus::PickerColors;
use crate::library_view::{Filter, is_podcast};
use crate::*;
use gpui_kit::{AnyElement, FocusHandle, Role, Toggled};
use ui::components::{
    AccessibleControlExt as _, NavDirection, handle_nav_key, nav_handles, window_focus_ring,
};

impl Shell {
    pub(super) fn toggle_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.library_filters.toggle(filter);
        cx.notify();
    }

    /// Filters apart from the two groups, each shown only when it has something
    /// to find, or is on and needs a way off.
    fn other_filters(&self) -> Vec<Filter> {
        let Account::Ready(library) = &self.account else {
            return Vec::new();
        };
        let podcasts = library
            .items
            .iter()
            .any(|item| self.prefs.source_filter.keeps(item) && is_podcast(item));
        let hidden = self.hidden_books(library).next().is_some();
        [(Filter::Podcasts, podcasts), (Filter::Hidden, hidden)]
            .into_iter()
            .filter(|(filter, any)| *any || self.library_filters.has(*filter))
            .map(|(filter, _)| filter)
            .collect()
    }

    /// The line at the end of the library that leads to its hidden books, in place
    /// of whatever was filtered. They show from `top`, with the focus on `menu`.
    pub(super) fn hidden_line(
        &self,
        library: &backend::Library,
        menu: FocusHandle,
        top: gpui_kit::ScrollAnchor,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let count = self.hidden_books(library).count();
        if count == 0 || self.library_filters.has(Filter::Hidden) {
            return None;
        }
        let text = model::format::plural(count as u64, "hidden book");
        Some(
            div()
                .flex()
                .justify_center()
                .child(
                    div()
                        .id("see-hidden")
                        .debug_selector(|| "see-hidden".into())
                        .accessible_control(
                            Role::Button,
                            format!("See {text}"),
                            window_focus_ring(cx),
                            None,
                            None,
                        )
                        .px(px(12.))
                        .py(px(8.))
                        .flex()
                        .gap(px(8.))
                        .rounded(px(8.))
                        .type_style(ui::text::BODY)
                        .text_color(cx.theme().colors.ink_secondary)
                        .cursor_pointer()
                        .hover(|style| style.opacity(0.86))
                        .child(text)
                        .child(
                            div()
                                .type_style(ui::text::BODY_MEDIUM)
                                .text_color(cx.theme().accent.text)
                                .child("See"),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.library_filters = Default::default();
                            this.library_filters.toggle(Filter::Hidden);
                            menu.focus(window, cx);
                            top.scroll_to(window, cx);
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }

    /// Whether the page lists hidden books, each with a button to show it again.
    pub(super) fn lists_hidden(&self) -> bool {
        self.page == Page::Library && self.library_filters.has(Filter::Hidden)
    }

    /// Shows the hidden book at `index` of `handles` again. The keyboard goes on to
    /// the book that takes its place.
    pub(super) fn show_again_button(
        &self,
        item: &audible::models::LibraryItem,
        index: usize,
        handles: &std::rc::Rc<[FocusHandle]>,
        cx: &mut Context<Self>,
    ) -> Button {
        let asin = item.asin.clone();
        let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
        let last = handles.len().saturating_sub(1);
        let next = if index < last {
            index
        } else {
            index.saturating_sub(1)
        };
        let next = handles.get(next).cloned();
        Button::new(format!("show-again-{asin}"))
            .label("Show again")
            .aria_label(format!("Show {title} again"))
            .shape(ButtonShape::Toolbar)
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(next) = &next {
                    next.focus(window, cx);
                }
                this.hide_book(asin.clone(), &title, false, cx);
            }))
    }

    /// Opens the filters, which stay open while they're ticked.
    pub(super) fn filter_menu(
        &self,
        focus: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut text = "Filter".to_owned();
        let mut label = text.clone();
        if !self.library_filters.is_empty() {
            text = format!("Filter · {}", self.library_filters.iter().len());
            for filter in self.library_filters.iter() {
                label = format!("{label}, {}", filter.label());
            }
        }
        let trigger = super::menus::picker_trigger(text, window, cx);
        super::menus::panel(
            "library-filter",
            210.,
            trigger,
            label,
            Some(focus),
            filter_panel,
            window,
            cx,
        )
        .into_any_element()
    }

    /// A pill for each filter that's on, to take it off, then Clear. Taking off
    /// the last one with the keyboard goes back to `menu`.
    pub(super) fn filter_pills(
        &self,
        menu: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.library_filters.is_empty() {
            return None;
        }
        let colors = cx.theme().colors;
        let accent = cx.theme().accent.text;
        let ring = window_focus_ring(cx);
        let count = self.library_filters.iter().len();
        let handles = nav_handles("filter-pills", count + 1, window, cx);
        let pill = || {
            div()
                .h(px(ui::metrics::size::CHIP))
                .px(px(10.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .rounded_full()
                .type_style(ui::text::CAPTION_MEDIUM)
                .cursor_pointer()
                .hover(|style| style.opacity(0.86))
        };
        let pills = self
            .library_filters
            .iter()
            .enumerate()
            .map(|(index, filter)| {
                let (menu, handle) = (menu.clone(), handles[index].clone());
                pill()
                    .id(("filter-pill", index))
                    .accessible_control(
                        Role::Button,
                        format!("Remove {} filter", filter.label()),
                        ring,
                        None,
                        handles.get(index),
                    )
                    .bg(colors.fill)
                    .text_color(colors.ink)
                    .child(filter.label())
                    .child(
                        ui::icon(Icon::Cancel)
                            .size(px(10.))
                            .text_color(colors.ink_secondary),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if count == 1 && handle.is_focused(window) {
                            menu.focus(window, cx);
                        }
                        this.toggle_filter(filter, cx);
                    }))
                    .into_any_element()
            });
        let pills: Vec<_> = pills.collect();
        let (menu, handle) = (menu.clone(), handles[count].clone());
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .children(pills)
                .child(
                    pill()
                        .id("clear-filters")
                        .accessible_control(
                            Role::Button,
                            "Clear filters",
                            ring,
                            None,
                            handles.get(count),
                        )
                        .text_color(accent)
                        .child("Clear")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if handle.is_focused(window) {
                                menu.focus(window, cx);
                            }
                            this.library_filters = Default::default();
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }
}

/// What the Filter menu shows: a tick box for each filter, by kind.
fn filter_panel(
    entity: &gpui_kit::Entity<Shell>,
    colors: PickerColors,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> gpui_kit::Div {
    let shell = entity.read(cx);
    let on = shell.library_filters.clone();
    let others = shell.other_filters();
    let count = Filter::PROGRESS.len() + Filter::DOWNLOADS.len() + others.len();
    let handles = nav_handles("library-filter-rows", count, window, cx);
    let accent = cx.theme().accent;
    let row = |index: usize, filter: Filter| {
        let ticked = on.has(filter);
        let entity = entity.clone();
        div()
            .id(("library-filter-row", index))
            .accessible_control(
                Role::MenuItemCheckBox,
                filter.label(),
                colors.focus_ring,
                None,
                handles.get(index),
            )
            .arrow_nav(handles.clone(), index, NavDirection::Vertical, true)
            .aria_toggled(if ticked {
                Toggled::True
            } else {
                Toggled::False
            })
            .h(px(32.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(7.))
            .cursor_pointer()
            .hover(move |style| style.bg(colors.selected))
            .child(
                div()
                    .flex_none()
                    .size(px(16.))
                    .rounded(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|tick| {
                        if ticked {
                            tick.bg(accent.fill).child(
                                ui::icon(Icon::Tick)
                                    .size(px(12.))
                                    .text_color(accent.on_fill),
                            )
                        } else {
                            tick.border_1().border_color(colors.muted)
                        }
                    }),
            )
            .child(
                div()
                    .type_style(ui::text::BODY)
                    .text_color(colors.ink)
                    .child(filter.label()),
            )
            .on_click(move |_, _, cx| {
                entity.update(cx, |shell, cx| shell.toggle_filter(filter, cx))
            })
    };
    let group = |label: &'static str, filters: &[Filter], first: usize| {
        div()
            .id(label)
            .role(Role::Group)
            .aria_label(label)
            .flex()
            .flex_col()
            .child(super::menus::title(label, colors))
            .children(
                filters
                    .iter()
                    .enumerate()
                    .map(|(index, filter)| row(first + index, *filter)),
            )
    };
    let downloads = Filter::PROGRESS.len();
    let rest = downloads + Filter::DOWNLOADS.len();
    let menu = div()
        .id("library-filter-menu")
        .role(Role::Menu)
        .aria_label("Filter")
        .flex()
        .flex_col()
        .child(group("Progress", &Filter::PROGRESS, 0))
        .child(group("Downloads", &Filter::DOWNLOADS, downloads))
        .when(!others.is_empty(), |menu| {
            menu.child(div().h(px(1.)).mx(px(8.)).my(px(6.)).bg(colors.hairline))
        })
        .children(
            others
                .iter()
                .enumerate()
                .map(|(index, filter)| row(rest + index, *filter)),
        );
    // It opens with the focus on the menu itself. The arrow keys go to its rows.
    div()
        .on_key_down(move |event, window, cx| {
            let end = if event.keystroke.key == "up" {
                0
            } else {
                count - 1
            };
            if handle_nav_key(
                event,
                &handles,
                end,
                NavDirection::Vertical,
                true,
                window,
                cx,
            ) {
                cx.stop_propagation();
            }
        })
        .child(menu)
}
