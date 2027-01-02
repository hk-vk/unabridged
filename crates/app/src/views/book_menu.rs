//! A book's right-click / keyboard context menu: the actions of its book page,
//! wherever the book is listed.
use std::cell::Cell;
use std::rc::Rc;

use crate::*;
use gpui_kit::{Bounds, Pixels, Role, SharedString, base::FocusTrapElement as _, point};
use ui::components::{AccessibleControlExt as _, NavDirection, nav_handles, window_focus_ring};

/// Opens the book's menu when `element` is right-clicked (or control-clicked),
/// or when the focused element receives Control+Return, Shift+F10, or the
/// platform ContextMenu / Menu key.
pub(crate) fn on_right_click<E>(element: E, asin: audible::Asin, cx: &mut Context<Shell>) -> E
where
    E: gpui_kit::StatefulInteractiveElement + gpui_kit::ParentElement,
{
    let bounds: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::default();
    let measure = bounds.clone();
    let click_asin = asin.clone();
    let key_asin = asin;
    element
        .aria_description("Press Control+Return or Shift+F10 for more actions")
        .child(
            gpui_kit::canvas(move |b, _, _| measure.set(Some(b)), |_, _, _, _| {})
                .absolute()
                .size_full(),
        )
        .on_mouse_down(
            gpui_kit::MouseButton::Right,
            cx.listener(move |this, event: &gpui_kit::MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_book_menu(click_asin.clone(), event.position, window, cx);
            }),
        )
        .on_key_down(
            cx.listener(move |this, event: &gpui_kit::KeyDownEvent, window, cx| {
                let mods = event.keystroke.modifiers;
                let key = event.keystroke.key.as_str();
                let open_shortcut =
                    (key == "f10" && mods.shift && !mods.control && !mods.alt && !mods.platform)
                        || (key == "enter"
                            && mods.control
                            && !mods.shift
                            && !mods.alt
                            && !mods.platform)
                        || matches!(key, "contextmenu" | "menu");
                if open_shortcut {
                    cx.stop_propagation();
                    let position = bounds
                        .get()
                        .map(|b| b.origin + point(px(16.), b.size.height.min(px(40.))))
                        .unwrap_or_else(|| point(px(280.), px(140.)));
                    this.open_book_menu(key_asin.clone(), position, window, cx);
                }
            }),
        )
}

impl Shell {
    pub(crate) fn open_book_menu(
        &mut self,
        asin: audible::Asin,
        position: gpui_kit::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.book_menu_return_focus = window.focused(cx);
        self.book_menu = Some((asin, position));
        self.book_menu_needs_focus = true;
        cx.notify();
    }

    pub(crate) fn close_book_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.book_menu = None;
        self.book_menu_needs_focus = false;
        if let Some(previous) = self.book_menu_return_focus.take() {
            previous.focus(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn book_menu_view(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let (asin, position) = self.book_menu.clone()?;
        let Account::Ready(library) = &self.account else {
            return None;
        };
        let item = library.find(&asin)?;
        let colors = cx.theme().colors;
        let ring = window_focus_ring(cx);
        let key = library.account_key.clone();
        let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
        let finished = book_finished(item);
        let loaded = self.player.as_ref().filter(|p| p.asin == asin);
        let playing_here = loaded.is_some();
        let is_playing = loaded.is_some_and(|p| p.player.is_playing());
        let started = book_progress(item).unwrap_or(0.) > 0. && !finished;
        let downloaded = backend::downloaded_path(&key, &asin);

        let is_podcast_show = podcasts::has_episodes(item);
        let is_episode = item.parent_asin.is_some();
        type Action = Box<dyn Fn(&mut Shell, &mut Context<Shell>)>;
        let mut rows: Vec<(&'static str, Icon, Action)> = Vec::new();
        if !is_podcast_show {
            let (key, asin, title) = (key.clone(), asin.clone(), title.clone());
            rows.push((
                if is_playing {
                    "Pause"
                } else if started || playing_here {
                    "Resume"
                } else {
                    "Play"
                },
                if is_playing { Icon::Pause } else { Icon::Play },
                Box::new(move |this, cx| {
                    if playing_here {
                        this.toggle_playback(cx);
                    } else {
                        this.start_player(key.clone(), asin.clone(), title.clone(), cx);
                    }
                }),
            ));
        }
        let has_owned_parent = item.parent_asin.as_deref().is_some_and(|parent| {
            library
                .items
                .iter()
                .any(|b| b.asin.as_str() == parent && crate::podcasts::has_episodes(b))
        });
        if !is_episode || (self.page != Page::Book && has_owned_parent) {
            let asin = asin.clone();
            rows.push((
                if is_podcast_show || has_owned_parent {
                    "Episodes"
                } else {
                    "Details"
                },
                Icon::External,
                Box::new(move |this, cx| this.open_book(asin.clone(), cx)),
            ));
        }
        if self.can_select()
            && self
                .library_books(library)
                .iter()
                .any(|item| item.asin == asin)
        {
            let asin = asin.clone();
            rows.push((
                if self.is_selected(&asin) {
                    "Deselect"
                } else {
                    "Select"
                },
                Icon::Tick,
                Box::new(move |this, cx| this.select_book(&asin, false, cx)),
            ));
        }
        if !is_podcast_show {
            let asin = asin.clone();
            rows.push((
                if finished {
                    "Mark as unfinished"
                } else {
                    "Mark as finished"
                },
                Icon::CheckmarkCircle,
                Box::new(move |this, cx| this.set_finished(asin.clone(), !finished, cx)),
            ));
        }
        if !is_podcast_show {
            match downloaded {
                Some(path) => {
                    rows.push((
                        crate::file_browser::SHOW_LABEL,
                        Icon::Folder,
                        Box::new(move |this, cx| {
                            if let Err(error) = crate::file_browser::open(&path, true) {
                                this.download_notice = Some(format!(
                                    "Could not open {}: {error}",
                                    crate::file_browser::NAME
                                ));
                                cx.notify();
                            }
                        }),
                    ));
                    if !crate::local::is_local(&asin) && !self.in_use(&asin) {
                        let asin = asin.clone();
                        rows.push((
                            "Remove download",
                            Icon::Delete,
                            Box::new(move |this, cx| this.remove_download(asin.clone(), cx)),
                        ));
                    }
                }
                None if self.download.is_none() && !crate::local::is_local(&asin) => {
                    let (key, asin, title) = (key.clone(), asin.clone(), title.clone());
                    rows.push((
                        "Download to this Mac",
                        Icon::Download,
                        Box::new(move |this, cx| {
                            this.download(key.clone(), asin.clone(), title.clone(), cx)
                        }),
                    ));
                }
                None if crate::local::is_local(&asin) => {
                    let asin = asin.clone();
                    rows.push((
                        "Locate file…",
                        Icon::Folder,
                        Box::new(move |this, cx| this.locate_local_book(&asin, cx)),
                    ));
                }
                None => {}
            }
        }
        if crate::local::is_local(&asin) {
            let asin = asin.clone();
            rows.push((
                "Remove from library",
                Icon::Delete,
                Box::new(move |this, cx| this.remove_local_book(asin.clone(), cx)),
            ));
        }
        if self
            .prefs
            .set_aside
            .listening(library)
            .iter()
            .any(|item| item.asin == asin)
        {
            let asin = asin.clone();
            rows.push((
                "Remove from Still listening",
                Icon::Minus,
                Box::new(move |this, cx| this.remove_from_listening(asin.clone(), cx)),
            ));
        }
        if library.items.iter().any(|item| item.asin == asin) {
            let (asin, title) = (asin.clone(), title.clone());
            let hidden = self.prefs.set_aside.hides(&key, item);
            rows.push((
                if hidden {
                    "Show in library"
                } else {
                    "Hide from library"
                },
                if hidden { Icon::Reset } else { Icon::Cancel },
                Box::new(move |this, cx| this.hide_book(asin.clone(), &title, !hidden, cx)),
            ));
        }
        if item.pdf_url.is_some() {
            let (asin, title) = (asin.clone(), title.clone());
            rows.push((
                "Companion PDF",
                Icon::Pdf,
                Box::new(move |this, cx| this.open_book_pdf(asin.clone(), title.clone(), cx)),
            ));
        }
        if !is_podcast_show
            && !is_episode
            && let Some(logged) = self.is_logged(&asin)
        {
            let id = asin.to_string();
            rows.push((
                if logged {
                    "Don’t log this book"
                } else {
                    "Log this book"
                },
                Icon::Bookmark,
                Box::new(move |this, cx| this.log_book(&id, !logged, cx)),
            ));
        }
        if self.prefs.discord.enabled {
            let book_id = asin.to_string();
            let hidden = self.prefs.discord.is_book_hidden(&book_id);
            rows.push((
                if hidden {
                    "Show on Discord"
                } else {
                    "Hide from Discord"
                },
                Icon::Discord,
                Box::new(move |this, cx| {
                    let id = book_id.clone();
                    this.update_discord_prefs(
                        |d| {
                            d.toggle_book_hidden(&id);
                        },
                        cx,
                    );
                }),
            ));
        }

        let handles = nav_handles("book-menu-rows", rows.len(), window, cx);
        let menu_focus = window
            .use_keyed_state("book-menu-focus", cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        if self.book_menu_needs_focus {
            self.book_menu_needs_focus = false;
            if let Some(first) = handles.first() {
                first.focus(window, cx);
            }
        }

        let menu = div()
            .id("book-menu")
            .role(Role::Menu)
            .aria_label(SharedString::from(format!("Actions for {title}")))
            .key_context("BookMenu")
            .focus_trap("book-menu-trap", &menu_focus)
            .occlude()
            .w(px(244.))
            .p(px(6.))
            .rounded(px(12.))
            .bg(colors.surface_raised)
            .border_1()
            .border_color(colors.border)
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(1.))
            .on_key_down(
                cx.listener(|this, event: &gpui_kit::KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape"
                        && event.keystroke.modifiers.number_of_modifiers() == 0
                    {
                        cx.stop_propagation();
                        this.close_book_menu(window, cx);
                    }
                }),
            )
            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                this.close_book_menu(window, cx);
            }))
            .children(
                rows.into_iter()
                    .enumerate()
                    .map(|(index, (label, icon, action))| {
                        let text = crate::device_copy(label);
                        div()
                            .id(("book-menu-row", index))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .px(px(10.))
                            .py(px(7.))
                            .rounded(px(7.))
                            .accessible_control(
                                Role::MenuItem,
                                text.clone(),
                                ring,
                                None,
                                handles.get(index),
                            )
                            .arrow_nav(handles.clone(), index, NavDirection::Vertical, true)
                            .cursor_pointer()
                            .type_style(ui::text::BODY)
                            .text_color(colors.ink)
                            .hover(move |style| style.bg(colors.fill))
                            .child(
                                ui::icon(icon)
                                    .size(px(15.))
                                    .text_color(colors.ink_secondary),
                            )
                            .child(text)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.close_book_menu(window, cx);
                                action(this, cx);
                                cx.notify();
                            }))
                    }),
            );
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
}
