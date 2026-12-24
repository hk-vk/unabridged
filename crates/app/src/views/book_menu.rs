//! A book's right-click menu: the actions of its book page, wherever the
//! book is listed.
use crate::*;

/// Opens the book's menu when `element` is right-clicked (or control-clicked).
pub(crate) fn on_right_click<E: gpui_kit::InteractiveElement>(
    element: E,
    asin: audible::Asin,
    cx: &mut Context<Shell>,
) -> E {
    element.on_mouse_down(
        gpui_kit::MouseButton::Right,
        cx.listener(move |this, event: &gpui_kit::MouseDownEvent, _, cx| {
            cx.stop_propagation();
            this.book_menu = Some((asin.clone(), event.position));
            cx.notify();
        }),
    )
}

impl Shell {
    pub(crate) fn book_menu_view(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let (asin, position) = self.book_menu.clone()?;
        let Account::Ready(library) = &self.account else {
            return None;
        };
        let item = library.items.iter().find(|item| item.asin == asin)?;
        let colors = cx.theme().colors;
        let key = library.account_key.clone();
        let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
        let finished = book_finished(item);
        let loaded = self.player.as_ref().filter(|p| p.asin == asin);
        let playing_here = loaded.is_some();
        let is_playing = loaded.is_some_and(|p| p.player.is_playing());
        let started = book_progress(item).unwrap_or(0.) > 0. && !finished;
        let downloaded = backend::downloaded_path(&key, &asin);

        type Action = Box<dyn Fn(&mut Shell, &mut Context<Shell>)>;
        let mut rows: Vec<(&'static str, Icon, Action)> = Vec::new();
        {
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
        {
            let asin = asin.clone();
            rows.push((
                "Details",
                Icon::External,
                Box::new(move |this, cx| this.open_book(asin.clone(), cx)),
            ));
        }
        {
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
        match downloaded {
            Some(path) => rows.push((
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
            )),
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
        if crate::local::is_local(&asin) {
            let asin = asin.clone();
            rows.push((
                "Remove from library",
                Icon::Delete,
                Box::new(move |this, cx| this.remove_local_book(asin.clone(), cx)),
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

        let menu = div()
            .id("book-menu")
            .occlude()
            .w(px(230.))
            .p(px(6.))
            .rounded(px(12.))
            .bg(colors.window)
            .border_1()
            .border_color(colors.hairline)
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(1.))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.book_menu = None;
                cx.notify();
            }))
            .children(
                rows.into_iter()
                    .enumerate()
                    .map(|(index, (label, icon, action))| {
                        div()
                            .id(("book-menu-row", index))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .px(px(10.))
                            .py(px(7.))
                            .rounded(px(7.))
                            .cursor_pointer()
                            .type_style(ui::text::BODY)
                            .text_color(colors.ink)
                            .hover(move |style| style.bg(colors.fill))
                            .child(
                                ui::icon(icon)
                                    .size(px(15.))
                                    .text_color(colors.ink_secondary),
                            )
                            .child(crate::device_copy(label))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.book_menu = None;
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
