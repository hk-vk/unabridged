//! Book pages for library and catalog titles.
use crate::*;
use gpui_kit::Role;
use ui::components::{AccessibleControlExt as _, window_focus_ring};

impl Shell {
    /// A book page: back link, hero (cover, title, credit, optional sentence,
    /// actions), then the publisher's blurb and a short list of facts.
    pub(crate) fn book_detail(
        &self,
        back_id: &'static str,
        product: &audible::models::Product,
        sentence: Option<String>,
        actions: gpui_kit::AnyElement,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.colors.ink_secondary;
        let title = product.title.clone().unwrap_or_else(|| "Untitled".into());
        let credits =
            super::credits(product, ui::text::CALLOUT, muted, theme.colors.ink).mt(px(10.));
        let blurb = product
            .merchandising_summary
            .as_deref()
            .or(product.publisher_summary.as_deref())
            .map(blurb_paragraphs)
            .filter(|paragraphs| !paragraphs.is_empty());
        let mut facts: Vec<(&'static str, String)> = Vec::new();
        if let Some(minutes) = product.runtime_length_min {
            facts.push((
                "Length",
                model::format::hours_minutes(std::time::Duration::from_secs(
                    u64::from(minutes) * 60,
                )),
            ));
        }
        facts.push((
            "From",
            library_view::book_source_label(&product.asin).to_string(),
        ));
        if let Some(series) = product.series.first().and_then(|s| {
            let title = s.title.as_ref()?.trim();
            if title.is_empty() {
                return None;
            }
            Some(
                match s
                    .sequence
                    .as_deref()
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                {
                    Some(seq) => format!("{title}, book {seq}"),
                    None => title.to_string(),
                },
            )
        }) {
            facts.push(("Series", series));
        }
        if let Some(date) = product.release_date.clone() {
            // Audible sends ISO dates; show them the way people say them.
            let date = chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d")
                .map(|d| d.format("%-d %B %Y").to_string())
                .unwrap_or(date);
            facts.push(("Released", date));
        }
        if let Some(publisher) = product.publisher_name.clone() {
            facts.push(("Publisher", publisher));
        }
        if let Some(meta) = crate::abs::book_meta(&product.asin) {
            if let Some(lang) = meta.language.filter(|s| !s.trim().is_empty()) {
                let mut chars = lang.trim().chars();
                let pretty = chars
                    .next()
                    .map(|c| c.to_uppercase().chain(chars).collect::<String>())
                    .unwrap_or(lang);
                facts.push(("Language", pretty));
            }
            if !meta.genres.is_empty() {
                facts.push(("Genres", meta.genres.join(", ")));
            }
            if !meta.tags.is_empty() {
                facts.push(("Tags", meta.tags.join(", ")));
            }
            let mut audio_parts: Vec<String> = Vec::new();
            if let Some(fmt) = meta.audio_format.filter(|s| !s.is_empty()) {
                audio_parts.push(fmt.to_uppercase());
            }
            if let Some(codec) = meta.audio_codec.filter(|s| !s.is_empty()) {
                let up = codec.to_uppercase();
                if !audio_parts.iter().any(|p| p.eq_ignore_ascii_case(&up)) {
                    audio_parts.push(up);
                }
            }
            if let Some(bps) = meta.audio_bit_rate.filter(|&b| b > 0) {
                audio_parts.push(format!("{} kbps", bps / 1000));
            }
            if let Some(n) = meta.num_audio_files.filter(|&n| n > 1) {
                audio_parts.push(format!("{n} files"));
            }
            if !audio_parts.is_empty() {
                facts.push(("Audio", audio_parts.join(" · ")));
            }
            if meta.size_bytes > 0 {
                facts.push(("Size", backend::size_label(meta.size_bytes)));
            }
            let mut flags: Vec<&'static str> = Vec::new();
            if meta.abridged == Some(true) {
                flags.push("Abridged");
            } else if meta.abridged == Some(false) {
                flags.push("Unabridged");
            }
            if meta.explicit == Some(true) {
                flags.push("Explicit");
            }
            if !flags.is_empty() {
                facts.push(("Edition", flags.join(" · ")));
            }
            if meta.has_ebook {
                let label = meta
                    .ebook_format
                    .map(|f| format!("Included ({})", f.to_uppercase()))
                    .unwrap_or_else(|| "Included".into());
                facts.push(("Ebook", label));
            }
            if let Some(isbn) = meta.isbn.filter(|s| !s.trim().is_empty()) {
                facts.push(("ISBN", isbn));
            }
            if let Some(cat_asin) = meta.catalog_asin.filter(|s| !s.trim().is_empty()) {
                facts.push(("ASIN", cat_asin));
            }
        }
        div()
            .flex()
            .flex_col()
            .gap(px(28.))
            .child(
                div().flex().child(
                    BackLink::new(back_id, self.back_label())
                        .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(36.))
                    .child(self.listing_cover(
                        &product.asin,
                        220.,
                        ui::metrics::radius::COVER_LARGE,
                        Elevation::CoverHero,
                        cx,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .id("book-detail-title")
                                    .role(Role::Heading)
                                    .aria_level(1)
                                    .aria_label(title.clone())
                                    .type_style(ui::text::BOOK_DISPLAY)
                                    .child(title),
                            )
                            .children(product.subtitle.clone().map(|subtitle| {
                                // The display title's descenders need room.
                                div()
                                    .mt(px(12.))
                                    .type_style(ui::text::LEAD)
                                    .text_color(muted)
                                    .child(subtitle)
                            }))
                            .child(credits)
                            .children(sentence.map(|sentence| {
                                div()
                                    .mt(px(18.))
                                    .type_style(ui::text::BOOK_SENTENCE)
                                    .child(sentence)
                            }))
                            .child(div().mt(px(20.)).flex().child(actions)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(48.))
                    .children(blurb.map(|paragraphs| {
                        div()
                            .flex_1()
                            .min_w_0()
                            .max_w(px(620.))
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .type_style(ui::text::BLURB)
                            .children(
                                paragraphs
                                    .into_iter()
                                    .map(|paragraph| div().child(paragraph)),
                            )
                    }))
                    .when(!facts.is_empty(), |el: gpui_kit::Div| {
                        el.child(div().w(px(240.)).flex_none().flex().flex_col().children(
                            facts.into_iter().map(|(label, value)| {
                                div()
                                    .flex()
                                    .justify_between()
                                    .gap(px(16.))
                                    .py(px(9.))
                                    .border_b_1()
                                    .border_color(theme.colors.hairline)
                                    .type_style(ui::text::BODY)
                                    .child(div().text_color(muted).child(label))
                                    .child(div().min_w_0().truncate().child(value))
                            }),
                        ))
                    }),
            )
            .into_any_element()
    }

    /// A book's companion PDF: every page in one scrolling column, fitted
    /// to the window, with a way to open it in the system's PDF viewer.
    pub(crate) fn book_pdf_view(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.colors.ink_secondary;
        let Some(view) = &self.book_pdf else {
            return page_base()
                .child(heading("PDF not found"))
                .into_any_element();
        };
        let total = view.pages.len();
        let status = if let Some(error) = &view.error {
            error.clone()
        } else if view.file.is_none() {
            "Getting the companion PDF from Audible…".into()
        } else if total == 0 {
            "Preparing pages…".into()
        } else {
            format!(
                "Extras that come with the audiobook · Page {} of {total}",
                view.page.get().min(total - 1) + 1
            )
        };
        let loading = view.error.is_none() && total == 0;
        let viewer_label = if cfg!(target_os = "macos") {
            "Open in Preview"
        } else {
            "Open in PDF viewer"
        };
        // One slim row, so the pages get the height: back, what this is, and
        // the way out to the system viewer.
        let header = div()
            .flex_none()
            .px(px(36.))
            .pt(px(4.))
            .pb(px(12.))
            .flex()
            .items_center()
            .gap(px(16.))
            .child(
                BackLink::new("pdf-back", self.back_label())
                    .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_baseline()
                    .gap(px(8.))
                    .type_style(ui::text::CAPTION)
                    .child(
                        div()
                            .flex_none()
                            .max_w(px(320.))
                            .truncate()
                            .text_color(theme.colors.ink)
                            .child(view.title.clone()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(muted)
                            .child(if loading {
                                ShimmerText::new(status).into_any_element()
                            } else {
                                status.into_any_element()
                            }),
                    ),
            )
            .when(total > 0, |row| {
                let zoom = view.zoom;
                row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.))
                        .child(
                            IconButton::new("pdf-zoom-out", Icon::Minus, 14.)
                                .hit_area(28.)
                                .color(theme.colors.ink)
                                .hover_fill(theme.colors.fill)
                                .tooltip("Zoom out")
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.step_pdf_zoom(false, cx)),
                                ),
                        )
                        .child(
                            div()
                                .id("pdf-zoom-fit")
                                .w(px(48.))
                                .rounded(px(ui::metrics::radius::POPUP))
                                .text_center()
                                .type_style(ui::text::CAPTION)
                                .text_color(muted)
                                .accessible_control(
                                    Role::Button,
                                    format!("Zoom {:.0}%, fit to window", zoom * 100.),
                                    window_focus_ring(cx),
                                    None,
                                    None,
                                )
                                .cursor_pointer()
                                .tooltip(|window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new("Fit to window")
                                        .build(window, cx)
                                })
                                .on_click(cx.listener(|this, _, _, cx| this.zoom_pdf(1., cx)))
                                .child(format!("{:.0}%", zoom * 100.)),
                        )
                        .child(
                            IconButton::new("pdf-zoom-in", Icon::Plus, 14.)
                                .hit_area(28.)
                                .color(theme.colors.ink)
                                .hover_fill(theme.colors.fill)
                                .tooltip("Zoom in")
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.step_pdf_zoom(true, cx)),
                                ),
                        ),
                )
            })
            .children(view.file.clone().map(|file| {
                Button::new("pdf-open")
                    .label(viewer_label)
                    .icon(Icon::External)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(error) = crate::file_browser::open(&file, false) {
                            this.download_notice = Some(format!("Could not open the PDF: {error}"));
                            cx.notify();
                        }
                    }))
            }));
        // Fitted, the page fills the area up to PAGE_MAX; zoomed, it grows
        // from there and the area scrolls sideways when it's wider.
        let area = view.area_width.get();
        let page_width = crate::shell::pdf_page_width(view);
        let content_width = (page_width + 72.).max(area);
        // The sharper drawing only while zoomed in: at fit it's twice the
        // memory for nothing.
        let pages = view
            .sharp
            .clone()
            .filter(|_| view.zoom > 1.)
            .unwrap_or_else(|| view.pages.clone());
        let hairline = theme.colors.hairline;
        let press_shell = cx.entity().downgrade();
        let text = view.text.clone();
        let selection = view
            .selection
            .map(|(anchor, focus)| (anchor.min(focus), anchor.max(focus)));
        // The system's text selection blue, see-through over the page.
        let selected = gpui_kit::hsla(211. / 360., 0.9, 0.5, 0.28);
        let body = (total > 0).then(|| {
            let pages = gpui_kit::list(view.list.clone(), move |index, _, _| {
                let press_shell = press_shell.clone();
                let Some(page) = pages.get(index) else {
                    return div().into_any_element();
                };
                let page_height = page_width * page.height as f32 / page.width.max(1) as f32;
                let page_text = text.get(index);
                let highlight = selection
                    .filter(|(start, end)| (start.page..=end.page).contains(&index))
                    .zip(page_text)
                    .map(|((start, end), glyphs)| {
                        let from = if start.page == index { start.index } else { 0 };
                        let to = if end.page == index {
                            end.index
                        } else {
                            usize::MAX
                        };
                        crate::pdf::highlight(glyphs, from, to)
                    })
                    .unwrap_or_default();
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .px(px(36.))
                    .pb(px(20.))
                    .child(
                        div()
                            .id(("pdf-page", index))
                            .relative()
                            .flex_none()
                            .w(px(page_width))
                            .h(px(page_height))
                            .rounded(px(4.))
                            .overflow_hidden()
                            .border_1()
                            .border_color(hairline)
                            .bg(gpui_kit::white())
                            .when(page_text.is_some_and(|glyphs| !glyphs.is_empty()), |page| {
                                page.cursor_text()
                            })
                            .on_mouse_down(gpui_kit::MouseButton::Left, move |event, _, cx| {
                                let _ = press_shell.update(cx, |this, cx| {
                                    this.pdf_press(event.position, event.click_count, cx);
                                });
                            })
                            .child(gpui_kit::img(page.path.clone()).size_full())
                            .children(highlight.into_iter().map(|[x, y, width, height]| {
                                div()
                                    .absolute()
                                    .left(px(x * page_width))
                                    .top(px(y * page_height))
                                    .w(px(width * page_width))
                                    .h(px(height * page_height))
                                    .bg(selected)
                            })),
                    )
                    .into_any_element()
            })
            .size_full();
            let measured = view.area_width.clone();
            let shell = cx.entity().downgrade();
            let wheel_shell = shell.clone();
            div()
                .image_cache(crate::pdf::PageImagesProvider)
                .id("pdf-pages")
                .relative()
                .flex_1()
                .min_h_0()
                .overflow_x_scroll()
                // Notes the area's width as it's laid out; the first time,
                // and when the window is resized, the pages refit to it.
                .child(
                    gpui_kit::canvas(
                        move |bounds, _, cx| {
                            let width = ui::scale::design(bounds.size.width);
                            if (measured.replace(width) - width).abs() > 0.5 {
                                let _ = shell.update(cx, |this, cx| {
                                    if let Some(view) = &this.book_pdf {
                                        view.list.remeasure();
                                    }
                                    cx.notify();
                                });
                            }
                        },
                        // ⌘ (Ctrl) with the scroll wheel zooms. Caught on the way
                        // in, before the list below takes it as a scroll.
                        move |bounds, _, window, _| {
                            window.on_mouse_event(
                                move |event: &gpui_kit::ScrollEvent, phase, window, cx| {
                                    let zooming =
                                        event.modifiers.platform || event.modifiers.control;
                                    if phase != gpui_kit::DispatchPhase::Capture
                                        || !zooming
                                        || !bounds.contains(&event.position)
                                    {
                                        return;
                                    }
                                    cx.stop_propagation();
                                    let delta =
                                        f32::from(event.delta.pixel_delta(window.line_height()).y);
                                    let _ = wheel_shell.update(cx, |this, cx| {
                                        if let Some(zoom) =
                                            this.book_pdf.as_ref().map(|view| view.zoom)
                                        {
                                            this.zoom_pdf(zoom * (1. + delta / 300.), cx);
                                        }
                                    });
                                },
                            );
                        },
                    )
                    .absolute()
                    .size_full(),
                )
                .child(div().h_full().w(px(content_width)).child(pages))
                // Selecting by dragging, across pages too.
                .on_mouse_move(
                    cx.listener(|this, event: &gpui_kit::MouseMoveEvent, _, cx| {
                        if event.dragging() {
                            this.pdf_drag(event.position, cx);
                        }
                    }),
                )
                .on_mouse_up(
                    gpui_kit::MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.pdf_release(cx)),
                )
                // Pinch on a trackpad, or ⌘ (Ctrl) with the scroll wheel.
                .on_pinch(cx.listener(|this, event: &gpui_kit::PinchEvent, _, cx| {
                    if let Some(zoom) = this.book_pdf.as_ref().map(|view| view.zoom) {
                        this.zoom_pdf(zoom * (1. + event.delta), cx);
                    }
                }))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .children(body)
            .into_any_element()
    }

    pub(crate) fn catalog_book_view(
        &self,
        library: &backend::Library,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let base = page_base;
        let Some(item) = &self.selected_catalog_book else {
            return base().child(heading("Book not found")).into_any_element();
        };
        let url = Marketplace::ALL
            .iter()
            .find(|market| market.display_name() == library.marketplace)
            .map(|market| format!("https://www.audible.{}/pd/{}", market.domain(), item.asin));
        let asin = item.asin.clone();
        let included = item.is_included();
        let free = item.is_free();
        let adding = self.adding_to_library.as_ref() == Some(&item.asin);
        let waiting = self.pending_purchase.as_ref() == Some(&item.asin);
        let muted = cx.theme().colors.ink_secondary;
        let primary = if included {
            let fallback_url = url.clone();
            let add_asin = asin.clone();
            Some(
                Button::new("add-to-library")
                    .label(if adding {
                        "Adding…"
                    } else {
                        "Add to library"
                    })
                    .icon(Icon::Plus)
                    .variant(ButtonVariant::Primary)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.add_to_library(add_asin.clone(), fallback_url.clone(), cx);
                    })),
            )
        } else {
            url.map(|url| {
                Button::new("buy-on-audible")
                    .label("Buy on Audible")
                    .icon(Icon::External)
                    .variant(ButtonVariant::Primary)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.open_url(&url);
                        this.pending_purchase = Some(asin.clone());
                        cx.notify();
                    }))
            })
        };
        let actions = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .children(primary)
                    .children(waiting.then(|| {
                        Button::new("check-purchase")
                            .label(if self.refreshing {
                                "Checking…"
                            } else if included {
                                "I added it"
                            } else {
                                "I bought it"
                            })
                            .icon(Icon::Refresh)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.library_fetched = None;
                                this.refresh_library(cx);
                            }))
                    })),
            )
            .children(included.then(|| {
                div()
                    .type_style(ui::text::CAPTION)
                    .text_color(muted)
                    .child(if free {
                        "Free on Audible"
                    } else {
                        "Included with membership"
                    })
            }))
            .children(waiting.then(|| {
                div().type_style(ui::text::CAPTION).text_color(muted).child(
                    if included {
                        "Once you add it on Audible, come back here and it will appear in your library."
                    } else {
                        "Once you buy it, come back here. The book moves to your library on its own."
                    },
                )
            }));
        self.book_detail(
            "catalog-book-back",
            item,
            None,
            actions.into_any_element(),
            cx,
        )
    }

    pub(crate) fn book_view(
        &self,
        library: &backend::Library,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let base = page_base;
        let Some(item) = self
            .selected_book
            .as_ref()
            .and_then(|asin| library.find(asin))
        else {
            return base()
                .child(heading("Book not found"))
                .child(
                    BackLink::new("book-back-missing", "Library")
                        .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
                )
                .into_any_element();
        };
        if podcasts::has_episodes(item) {
            return self.podcast_view(library, item, window, cx);
        }
        let local_path = backend::downloaded_path(&library.account_key, &item.asin);
        let sentence = if book_finished(item) {
            Some("You finished this book.".to_string())
        } else {
            item.listening_status
                .as_ref()
                .and_then(|status| status.time_remaining_seconds)
                .filter(|_| book_progress(item).unwrap_or(0.) > 0.)
                .map(|seconds| {
                    format!(
                        "{}.",
                        model::format::book_left_long(self.listening_left(seconds))
                    )
                })
        };
        let actions = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(self.resume_action("book", &library.account_key, item, true, cx))
            .child({
                let finished = book_finished(item);
                let asin = item.asin.clone();
                Button::new("book-finished")
                    .label(if finished {
                        "Mark as unfinished"
                    } else {
                        "Mark as finished"
                    })
                    .icon(Icon::CheckmarkCircle)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_finished(asin.clone(), !finished, cx);
                    }))
            })
            .children(item.pdf_url.is_some().then(|| {
                let asin = item.asin.clone();
                let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
                Button::new("book-pdf")
                    .label("Companion PDF")
                    .icon(Icon::Pdf)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_book_pdf(asin.clone(), title.clone(), cx);
                    }))
            }))
            .children(local_path.clone().map(|path| {
                Button::new("book-reveal")
                    .label(crate::file_browser::SHOW_LABEL)
                    .icon(Icon::Folder)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(error) = crate::file_browser::open(&path, true) {
                            this.download_notice = Some(format!(
                                "Could not open {}: {error}",
                                crate::file_browser::NAME
                            ));
                            cx.notify();
                        }
                    }))
            }))
            .children(
                (local_path.is_some()
                    && !crate::local::is_local(&item.asin)
                    && !self.in_use(&item.asin))
                .then(|| {
                    let asin = item.asin.clone();
                    Button::new("book-remove-download")
                        .label("Remove download")
                        .icon(Icon::Delete)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove_download(asin.clone(), cx);
                        }))
                }),
            )
            .children(crate::local::is_local(&item.asin).then(|| {
                let asin = item.asin.clone();
                Button::new("book-remove")
                    .label("Remove from library")
                    .icon(Icon::Delete)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.remove_local_book(asin.clone(), cx);
                    }))
            }));
        self.book_detail("book-back", item, sentence, actions.into_any_element(), cx)
    }
}
