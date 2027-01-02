//! Picking several books in Library, to download, finish or hide them together.
use crate::*;
use gpui_kit::{AnyElement, ClickEvent, Modifiers, MouseButton, Role, SharedString};
use std::collections::HashSet;
use ui::components::{AccessibleControlExt as _, window_focus_ring};

/// How wide the circle on a book is.
const CIRCLE: f32 = 26.;

#[derive(Default)]
pub(crate) struct Selection {
    books: HashSet<audible::Asin>,
    /// The book last clicked by itself, where a Shift-click starts from.
    from: Option<audible::Asin>,
}

impl Selection {
    fn toggle(&mut self, asin: &audible::Asin) {
        if !self.books.remove(asin) {
            self.books.insert(asin.clone());
        }
        self.from = Some(asin.clone());
    }

    /// Adds every book of `shown` between the last one clicked and `asin`.
    fn extend_to(&mut self, asin: &audible::Asin, shown: &[audible::Asin]) {
        let at = |asin| shown.iter().position(|one| one == asin);
        match (self.from.as_ref().and_then(at), at(asin)) {
            (Some(from), Some(to)) => {
                let between = &shown[from.min(to)..=from.max(to)];
                self.books.extend(between.iter().cloned());
            }
            _ => {
                self.books.insert(asin.clone());
                self.from = Some(asin.clone());
            }
        }
    }
}

/// The picked books that Library lists now, by what can be done with them.
#[derive(Default)]
struct Picked {
    books: Vec<(audible::Asin, String)>,
    /// Every book listed is picked.
    all: bool,
    to_download: Vec<(audible::Asin, String)>,
    downloaded: Vec<audible::Asin>,
    unfinished: Vec<(audible::Asin, String)>,
    finished: Vec<(audible::Asin, String)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Download,
    RemoveDownloads,
    Finish(bool),
    Hide(bool),
}

impl Act {
    /// The button's text, and a shorter one for a narrow window.
    fn labels(self) -> (&'static str, &'static str) {
        match self {
            Act::Download => ("Download", "Download"),
            Act::RemoveDownloads => ("Remove downloads", "Remove"),
            Act::Finish(true) => ("Mark as finished", "Finished"),
            Act::Finish(false) => ("Mark as unfinished", "Unfinished"),
            Act::Hide(true) => ("Hide", "Hide"),
            Act::Hide(false) => ("Show again", "Show again"),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Act::Download => Icon::Download,
            Act::RemoveDownloads => Icon::Delete,
            Act::Finish(true) => Icon::CheckmarkCircle,
            Act::Finish(false) | Act::Hide(false) => Icon::Reset,
            Act::Hide(true) => Icon::Cancel,
        }
    }
}

impl Shell {
    /// Only the list of all books in Library can be picked from.
    pub(super) fn can_select(&self) -> bool {
        self.page == Page::Library
    }

    pub(super) fn selecting(&self) -> bool {
        self.can_select() && self.selection.is_some()
    }

    pub(super) fn is_selected(&self, asin: &audible::Asin) -> bool {
        self.selecting()
            && self
                .selection
                .as_ref()
                .is_some_and(|selection| selection.books.contains(asin))
    }

    pub(crate) fn stop_selecting(&mut self, cx: &mut Context<Self>) {
        if self.selection.take().is_some() {
            cx.notify();
        }
    }

    /// Picks a book or drops it. With `range`, picks everything up to it. Dropping
    /// the last one ends selecting.
    pub(super) fn select_book(
        &mut self,
        asin: &audible::Asin,
        range: bool,
        cx: &mut Context<Self>,
    ) {
        let shown: Vec<_> = match &self.account {
            Account::Ready(library) if range => {
                let books = self.library_books(library).into_iter();
                books.map(|item| item.asin.clone()).collect()
            }
            _ => Vec::new(),
        };
        let selection = self.selection.get_or_insert_default();
        if range {
            selection.extend_to(asin, &shown);
        } else {
            selection.toggle(asin);
        }
        if selection.books.is_empty() {
            self.selection = None;
        }
        cx.notify();
    }

    /// Takes a click on a book as picking it. False when the click should open it.
    pub(super) fn click_selects(
        &mut self,
        asin: &audible::Asin,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) -> bool {
        let picks = self.selecting() || modifiers.secondary(cx) || modifiers.shift;
        if picks {
            self.select_book(asin, modifiers.shift, cx);
        }
        picks
    }

    /// The circle on a book: there when the pointer is, and on every book while
    /// selecting, when a click anywhere on the book picks it.
    pub(super) fn select_circle(
        &self,
        asin: &audible::Asin,
        title: &str,
        group: SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors;
        let selected = self.is_selected(asin);
        let circle = div()
            .absolute()
            .size(px(CIRCLE))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .border_2()
            .map(|el| {
                if selected {
                    el.bg(colors.ink)
                        .border_color(colors.window)
                        .child(ui::icon(Icon::Tick).size(px(15.)).text_color(colors.window))
                } else {
                    el.bg(gpui_kit::black().opacity(0.42))
                        .border_color(gpui_kit::white().opacity(0.85))
                }
            });
        if self.selecting() {
            return circle.into_any_element();
        }
        let asin = asin.clone();
        circle
            .id(format!("select-{asin}"))
            .debug_selector(|| format!("select-{asin}"))
            .role(Role::Button)
            .aria_label(format!("Select {title}"))
            .opacity(0.)
            .group_hover(group, |style| style.opacity(1.))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.select_book(&asin, event.modifiers().shift, cx);
            }))
            .into_any_element()
    }

    fn picked(&self) -> Picked {
        let (Some(selection), Account::Ready(library)) = (&self.selection, &self.account) else {
            return Picked::default();
        };
        let here: HashSet<_> = backend::downloaded_books(&library.account_key)
            .into_iter()
            .map(|book| book.asin)
            .collect();
        let shown = self.library_books(library);
        let mut picked = Picked::default();
        for item in &shown {
            if !selection.books.contains(&item.asin) {
                continue;
            }
            let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
            let book = (item.asin.clone(), title);
            picked.books.push(book.clone());
            // A podcast is a list of episodes, which are downloaded and finished one by one.
            if podcasts::has_episodes(item) {
                continue;
            }
            if here.contains(&item.asin) {
                picked.downloaded.push(item.asin.clone());
            } else if !crate::local::is_local(&item.asin) {
                picked.to_download.push(book.clone());
            }
            if book_finished(item) {
                picked.finished.push(book);
            } else {
                picked.unfinished.push(book);
            }
        }
        picked.all = picked.books.len() == shown.len();
        picked
    }

    fn do_to_picked(&mut self, act: Act, cx: &mut Context<Self>) {
        let picked = self.picked();
        self.stop_selecting(cx);
        match act {
            Act::Download => self.download_books(picked.to_download, cx),
            Act::RemoveDownloads => self.remove_downloads(picked.downloaded, cx),
            Act::Finish(true) => self.finish_books(picked.unfinished, true, cx),
            Act::Finish(false) => self.finish_books(picked.finished, false, cx),
            Act::Hide(hidden) => self.hide_books(picked.books, hidden, cx),
        }
    }

    /// What to do with the picked books, in place of the page's end.
    pub(super) fn selection_bar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.selecting() {
            return None;
        }
        let picked = self.picked();
        let colors = cx.theme().colors;
        let ring = window_focus_ring(cx);
        let narrow = ui::scale::design(window.viewport_size().width) < 1000.;
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .accessible_control(Role::Button, label, ring, None, None)
                .h(px(32.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(7.))
                .rounded(px(8.))
                .type_style(ui::text::BODY_MEDIUM)
                .text_color(colors.ink)
        };
        let usable = |el: gpui_kit::Stateful<gpui_kit::Div>| {
            el.cursor_pointer()
                .hover(move |style| style.bg(colors.fill))
        };
        let line = || div().w(px(1.)).h(px(20.)).mx(px(4.)).bg(colors.hairline);

        let hidden = self.lists_hidden();
        let download = if picked.to_download.is_empty() && !picked.downloaded.is_empty() {
            (Act::RemoveDownloads, true)
        } else {
            (Act::Download, !picked.to_download.is_empty())
        };
        let finish = if picked.unfinished.is_empty() && !picked.finished.is_empty() {
            (Act::Finish(false), true)
        } else {
            (Act::Finish(true), !picked.unfinished.is_empty())
        };
        let hide = (Act::Hide(!hidden), !picked.books.is_empty());
        let acts = if hidden {
            [
                ("selection-hide", hide),
                ("selection-download", download),
                ("selection-finish", finish),
            ]
        } else {
            [
                ("selection-download", download),
                ("selection-finish", finish),
                ("selection-hide", hide),
            ]
        };
        let acts: Vec<_> = acts
            .into_iter()
            .map(|(id, (act, works))| {
                let (label, short) = act.labels();
                let el = button(id, label)
                    .child(
                        ui::icon(act.icon())
                            .size(px(15.))
                            .text_color(colors.ink_secondary),
                    )
                    .child(if narrow { short } else { label });
                if works {
                    usable(el)
                        .on_click(cx.listener(move |this, _, _, cx| this.do_to_picked(act, cx)))
                } else {
                    el.opacity(0.38)
                }
            })
            .collect();
        let all = picked.all;
        let bar = div()
            .id("selection-bar")
            .debug_selector(|| "selection-bar".into())
            .role(Role::Toolbar)
            .aria_label("Selected books")
            .occlude()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .p(px(5.))
            .rounded(px(12.))
            .bg(colors.surface_raised)
            .border_1()
            .border_color(colors.border)
            .shadow_lg()
            .whitespace_nowrap()
            .child({
                let count = format!("{} selected", picked.books.len());
                div()
                    .id("selection-count")
                    .role(Role::Status)
                    .aria_label(count.clone())
                    .px(px(10.))
                    .type_style(ui::text::BODY_MEDIUM.tabular())
                    .text_color(colors.ink)
                    .child(count)
            })
            .child(
                usable(button(
                    "selection-all",
                    if all { "Clear" } else { "Select all" },
                ))
                .child(if all { "Clear" } else { "Select all" })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if all {
                        this.stop_selecting(cx);
                    } else {
                        this.select_all_books(cx);
                    }
                })),
            )
            .child(line())
            .children(acts)
            .child(line())
            .child(
                IconButton::new("stop-selecting", Icon::Cancel, 13.)
                    .hit_area(30.)
                    .hover_fill(colors.fill)
                    .tooltip("Stop selecting")
                    .on_click(cx.listener(|this, _, _, cx| this.stop_selecting(cx))),
            );
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                // Clear of the player.
                .bottom(px(if self.player.is_some() { 108. } else { 20. }))
                .flex()
                .justify_center()
                .child(bar)
                .into_any_element(),
        )
    }

    /// Picks every book Library lists with the filters that are on.
    fn select_all_books(&mut self, cx: &mut Context<Self>) {
        let Account::Ready(library) = &self.account else {
            return;
        };
        let books: Vec<_> = self
            .library_books(library)
            .into_iter()
            .map(|item| item.asin.clone())
            .collect();
        let selection = self.selection.get_or_insert_default();
        selection.books.extend(books);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_runs_either_way_from_the_last_book_clicked() {
        let shown = ["BOOK000001", "BOOK000002", "BOOK000003", "BOOK000004"]
            .map(|id| audible::Asin::new(id).unwrap());
        let has = |selection: &Selection| shown.clone().map(|one| selection.books.contains(&one));

        let mut selection = Selection::default();
        selection.extend_to(&shown[2], &shown);
        assert_eq!(has(&selection), [false, false, true, false]);
        selection.extend_to(&shown[1], &shown);
        assert_eq!(has(&selection), [false, true, true, false]);
        selection.extend_to(&shown[3], &shown);
        assert_eq!(has(&selection), [false, true, true, true]);

        // A filter can take the book it would start from off the page.
        selection.toggle(&shown[3]);
        selection.extend_to(&shown[0], &shown[..2]);
        assert_eq!(has(&selection), [true, true, true, false]);
    }
}
