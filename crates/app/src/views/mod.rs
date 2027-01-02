//! Views: one module per screen, plus the window frame. Each adds `Shell`
//! methods that build that screen from the current state.

#[cfg(test)]
mod a11y_tests;
mod book;
pub(crate) mod book_menu;
mod browse;
mod completed;
pub(crate) mod conversations;
pub(crate) mod discord;
pub(crate) mod explore;
pub(crate) mod feedback;
mod filter_menu;
pub(crate) mod font_picker;
mod frame;
mod grid;
mod home;
mod import;
mod long_list;
pub(crate) mod menus;
pub(crate) mod mini_player;
pub(crate) mod player;
mod podcast;
mod releases;
pub(crate) mod selecting;
pub(crate) mod settings;
pub(crate) mod trackers;
pub(crate) mod undo;
mod whats_new;

use crate::*;

/// A runtime as "9 hr 12 min".
pub(crate) fn length_label(minutes: u32) -> String {
    model::format::hours_minutes(std::time::Duration::from_secs(u64::from(minutes) * 60))
}

/// "By Cate Hall and Sasha Chapin   Read by Cate Hall": grey labels, names in
/// `names`. A sole author reading their own book is "the author". Wraps onto
/// two lines when narrow.
pub(crate) fn credits(
    product: &audible::models::Product,
    style: ui::TypeStyle,
    label: gpui_kit::Hsla,
    names: gpui_kit::Hsla,
) -> gpui_kit::Div {
    let authors: Vec<String> = product.authors.iter().map(|a| a.name.clone()).collect();
    let narrators: Vec<String> = product.narrators.iter().map(|n| n.name.clone()).collect();
    let narrator = if authors.len() == 1 && narrators == authors {
        "the author".to_string()
    } else {
        model::book::join_names(&narrators)
    };
    let part = |caption: &'static str, who: String| {
        // A long cast cuts off at the column's edge instead of running
        // under whatever sits beside it.
        div()
            .flex()
            .min_w_0()
            .max_w_full()
            .gap(px(5.))
            .child(div().flex_none().text_color(label).child(caption))
            .child(div().min_w_0().truncate().text_color(names).child(who))
    };
    div()
        .flex()
        .flex_wrap()
        .gap_x(px(18.))
        .gap_y(px(4.))
        .type_style(style)
        .when(!authors.is_empty(), |el| {
            el.child(part("By", model::book::join_names(&authors)))
        })
        .when(!narrators.is_empty(), |el| {
            el.child(part("Read by", narrator))
        })
}

/// Marks the listener's own files in lists that also hold Audible books.
pub(crate) const YOUR_FILE: &str = "Your file";

/// A page heading for empty and status states.
pub(crate) fn heading(title: &'static str) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(gpui_kit::SharedString::from(format!("heading-{title}")))
        .role(gpui_kit::Role::Heading)
        .aria_level(2)
        .aria_label(title)
        .type_style(ui::text::BOOK_TITLE)
        .child(title)
}

/// Secondary explanatory copy under a heading.
pub(crate) fn copy(text: String, color: gpui_kit::Hsla) -> gpui_kit::Div {
    div()
        .max_w(px(570.))
        .type_style(ui::text::CALLOUT)
        .text_color(color)
        .child(text)
}

/// The narrow column used by status and empty states.
pub(crate) fn page_base() -> gpui_kit::Div {
    div().flex().flex_col().gap(px(18.)).max_w(px(620.))
}

pub(crate) enum LoadingLayout {
    Shelves,
    Search,
    Bookmarks,
    /// Covers in a row, and the side of each.
    Grid((usize, f32)),
}

fn placeholder(width: f32, height: f32, cx: &Context<Shell>) -> gpui_kit::Div {
    let colors = &cx.theme().colors;
    div()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .rounded(px(if width == height {
            ui::metrics::radius::COVER
        } else {
            5.
        }))
        .bg(linear_gradient(
            115.,
            linear_color_stop(colors.fill, 0.),
            linear_color_stop(colors.ink.opacity(0.13), 1.),
        ))
}

fn pulse(content: gpui_kit::Div, cx: &Context<Shell>) -> gpui_kit::AnyElement {
    use gpui_kit::{Animation, AnimationExt, bounce, ease_in_out};
    if cx.reduce_motion() {
        return content.into_any_element();
    }
    content
        .with_animation(
            "loading-pulse",
            Animation::new(std::time::Duration::from_millis(1800))
                .repeat()
                .with_easing(bounce(ease_in_out)),
            |view, phase| view.opacity(0.65 + phase * 0.35),
        )
        .into_any_element()
}

pub(crate) fn loading_placeholders(
    label: impl Into<gpui_kit::SharedString>,
    layout: LoadingLayout,
    cx: &Context<Shell>,
) -> gpui_kit::AnyElement {
    let label: gpui_kit::SharedString = label.into();
    let mut content = div().flex().flex_col().gap(px(12.)).w_full();
    if matches!(layout, LoadingLayout::Shelves) {
        content = content
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(24.))
                    .child(placeholder(168., 168., cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(14.))
                            .child(placeholder(224., 20., cx))
                            .child(placeholder(144., 12., cx)),
                    ),
            )
            .child(
                div()
                    .mt(px(24.))
                    .flex()
                    .gap(px(20.))
                    .overflow_hidden()
                    .children((0..8).map(|i| {
                        div()
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap(px(10.))
                            .child(placeholder(160., 160., cx))
                            .child(placeholder([132., 104., 148.][i % 3], 13., cx))
                            .child(placeholder(82., 10., cx))
                    })),
            );
    } else if let LoadingLayout::Grid((columns, side)) = layout {
        content = content.child(grid::card_grid().children((0..columns * 3).map(|i| {
            div()
                .flex_none()
                .w(px(side))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(placeholder(side, side, cx))
                .child(placeholder(side * [0.8, 0.6, 0.9][i % 3], 11., cx))
                .child(placeholder(side * 0.5, 9., cx))
        })));
    } else {
        let search = matches!(layout, LoadingLayout::Search);
        for width in [192., 148., 218., 172., 206.] {
            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(18.))
                    .when(search, |row| row.child(placeholder(72., 72., cx)))
                    .when(!search, |row| row.pt(px(14.)))
                    .pb(px(16.))
                    .border_b_1()
                    .border_color(cx.theme().colors.hairline)
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(10.))
                            .child(placeholder(width, 14., cx))
                            .child(placeholder(
                                if search { width * 0.68 } else { 54. },
                                10.,
                                cx,
                            )),
                    )
                    .when(!search, |row| row.child(placeholder(76., 28., cx))),
            );
        }
    }
    div()
        .flex()
        .flex_col()
        .w_full()
        .overflow_hidden()
        .gap(px(18.))
        .child(
            div()
                .type_style(ui::text::BODY)
                .text_color(cx.theme().colors.ink_secondary)
                .child(label),
        )
        .child(pulse(content, cx))
        .into_any_element()
}

impl Shell {
    /// True when the loaded library contains books from more than one source.
    fn has_multiple_sources(&self) -> bool {
        let Account::Ready(library) = &self.account else {
            return false;
        };
        let has_audible = library
            .items
            .iter()
            .any(|i| !crate::local::is_local(&i.asin) && !crate::abs::is_abs(&i.asin));
        let has_abs = library.items.iter().any(|i| crate::abs::is_abs(&i.asin));
        let has_local = library
            .items
            .iter()
            .any(|i| crate::local::is_local(&i.asin));
        (has_audible as u8 + has_abs as u8 + has_local as u8) > 1
    }

    /// Whether a list should say this book is the listener's own file.
    pub(crate) fn says_your_file(&self, asin: &audible::Asin) -> bool {
        self.page != Page::OnThisMac
            && self.prefs.source_filter == library_view::SourceFilter::All
            && self.has_multiple_sources()
            && crate::local::is_local(asin)
    }

    /// Whether a list should show an Audiobookshelf badge on this book.
    pub(crate) fn says_audiobookshelf(&self, asin: &audible::Asin) -> bool {
        self.prefs.source_filter == library_view::SourceFilter::All
            && self.has_multiple_sources()
            && crate::abs::is_abs(asin)
    }

    /// Whether a list should show an Audible badge on this book (mixed All books view only).
    pub(crate) fn says_audible(&self, asin: &audible::Asin) -> bool {
        self.prefs.source_filter == library_view::SourceFilter::All
            && self.has_multiple_sources()
            && !crate::abs::is_abs(asin)
            && !crate::local::is_local(asin)
    }

    /// The line under a title in lists: its authors, and where it comes from.
    pub(crate) fn list_credit(&self, item: &audible::models::LibraryItem) -> String {
        let authors = item.author_names();
        let tag = if self.says_audiobookshelf(&item.asin) {
            Some("Audiobookshelf")
        } else if self.says_your_file(&item.asin) {
            Some(YOUR_FILE)
        } else if self.says_audible(&item.asin) {
            Some("Audible")
        } else {
            None
        };
        match tag {
            None => authors,
            Some(label) if authors.is_empty() => label.into(),
            Some(label) => format!("{authors} · {label}"),
        }
    }

    fn listing_cover(
        &self,
        asin: &audible::Asin,
        side: f32,
        radius: f32,
        elevation: Elevation,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        if let Some(path) = self.covers.get(asin) {
            return Cover::new(path.clone(), CoverSize::Square(side), radius)
                .fade_in(!cx.reduce_motion())
                .elevation(elevation)
                .into_any_element();
        }
        let block = placeholder(side, side, cx).rounded(px(radius));
        if self.covers_pending.contains(asin) {
            pulse(block, cx)
        } else if self.cover_urls.contains_key(asin) {
            let shell = cx.weak_entity();
            let asin = asin.clone();
            block
                .child(
                    gpui_kit::canvas(
                        move |bounds, window, cx| {
                            if bounds.intersects(&window.content_mask().bounds) {
                                let _ =
                                    shell.update(cx, |shell, cx| shell.request_cover(&asin, cx));
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .size_full(),
                )
                .into_any_element()
        } else {
            block.into_any_element()
        }
    }

    /// The scrolling content for the current page and account state.
    pub(crate) fn content_view(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        if self.page == Page::Settings {
            return self.settings_view(window, cx);
        }
        let library = match &self.account {
            Account::Ready(library) => library,
            _ => return self.account_status_view(cx),
        };
        match self.page {
            Page::Bookmarks => self.bookmarks_view(library, window, cx),
            Page::Library if library.is_own_files() && self.abs_connection.is_none() => {
                self.own_library_view(library, window, cx)
            }
            Page::Library if !library.items.is_empty() => self.home_view(library, window, cx),
            Page::Progress => self.progress_view(library, window, cx),
            Page::CatalogBook => self.catalog_book_view(library, cx),
            Page::Book => self.book_view(library, window, cx),
            Page::BookPdf => self.book_pdf_view(cx),
            Page::Explore => self.explore_view(window, cx),
            Page::NewReleases => self.releases_view(library, window, cx),
            Page::Authors | Page::Series => self.groups_view(library, window, cx),
            _ => self.book_list_view(library, window, cx),
        }
    }

    /// Connecting, signed out, signing in, or a connection error.
    fn account_status_view(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let color = cx.theme().colors.ink_secondary;
        let copy = |text: String| copy(text, color);
        let base = page_base;
        let status = |text: &'static str| {
            div()
                .type_style(ui::text::BODY)
                .text_color(color)
                .child(ShimmerText::new(text))
        };
        // A heading and its explanation read as one group; the gap to the
        // controls below is the page gap (18px), more than twice this one.
        let intro = |title: &'static str, text: &'static str| {
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(heading(title))
                .child(copy(text.into()))
        };
        match &self.account {
            Account::Loading if self.connecting_after_sign_in => base()
                .child(sign_in_steps(2, cx))
                .child(intro("Connecting to Audible", if cfg!(target_os = "macos") { "You’re signed in. Registering this Mac and loading your library; you can leave this window open." } else { "You’re signed in. Registering this PC and loading your library; you can leave this window open." }))
                .child(status("Loading your library…"))
                .into_any_element(),
            Account::Loading if self.own_files_only() || self.abs_connection.is_some() =>
                loading_placeholders("Loading your library…", LoadingLayout::Shelves, cx),
            Account::Loading => base().child(heading("Connecting to Audible"))
                .child(loading_placeholders("Loading your library…", LoadingLayout::Shelves, cx)).into_any_element(),
            Account::SignedOut => base()
                .child(sign_in_steps(0, cx))
                .child(intro("Your Audible library, here", if cfg!(target_os = "macos") { "Choose your Audible store, then sign in with Amazon in your browser. Your device credentials are stored in your Mac’s Keychain." } else if cfg!(target_os = "linux") { "Choose your Audible store, then sign in with Amazon in your browser. Your device credentials are stored in your keyring. If it can’t be used, you’re asked before they go in a file." } else { "Choose your Audible store, then sign in with Amazon in your browser. Your device credentials are stored in your private application data folder." }))
                .child(div().flex().flex_col().gap(px(8.))
                    .child(div().flex().items_center().gap(px(12.))
                        .child(div().w(px(220.)).child(
                            Select::new(&self.marketplace)
                                .placeholder("Choose store")
                                .accessibility_label("Audible store")
                                .h(px(ui::metrics::size::BUTTON))
                                .rounded(px(ui::metrics::radius::BUTTON))
                                .type_style(ui::text::BODY),
                        ))
                        .child(Button::new("sign-in").label("Sign in with Amazon").variant(ButtonVariant::Primary).on_click(cx.listener(|this, _, _, cx| this.begin_sign_in(cx)))))
                    .children(self.suggested_marketplace.map(|market| div().type_style(ui::text::CAPTION).text_color(color).child(format!("Suggested from your {} region: {}. Choose the store where you bought your books.", if cfg!(target_os = "macos") { "Mac’s" } else { "system’s" }, market.display_name()))))
                    .children(self.download_notice.iter().map(|message| div().type_style(ui::text::CAPTION).text_color(color).child(message.clone()))))
                .child(
                    div().mt(px(10.)).pt(px(18.)).border_t_1().border_color(cx.theme().colors.hairline)
                        .flex().flex_col().items_start().gap(px(12.))
                        .child(div().flex().flex_col().gap(px(4.))
                            .child(div().type_style(ui::text::BODY_MEDIUM).child("No Audible account?"))
                            .child(copy("Listen to audiobooks you already have: MP3, M4B, Libby downloads and more.".into())))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .child(
                                    Button::new("connect-abs-welcome")
                                        .label("Connect Audiobookshelf")
                                        .icon(Icon::Audiobookshelf)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.open_abs_connect(window, cx)
                                        })),
                                )
                                .child(
                                    Button::new("use-own-files")
                                        .label("Use my own files")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.use_own_files(cx)
                                        })),
                                ),
                        )
                )
                .into_any_element(),
            Account::SigningIn(_) => {
                let note = self.sign_in_note.clone().map(|(text, is_error)| {
                    let note_color = if is_error { cx.theme().accent.text } else { color };
                    div().flex().items_start().gap(px(8.)).max_w(px(570.))
                        .when(is_error, |row| row.child(ui::icon(Icon::Cancel).flex_none().size(px(14.)).mt(px(1.)).text_color(note_color)))
                        .child(div().type_style(ui::text::BODY).text_color(note_color).child(text))
                });
                base()
                    .child(sign_in_steps(1, cx))
                    .child(intro("Finish signing in", "Sign in with Amazon in your browser. When you’re done, Amazon shows an error page. That’s expected: this window continues by itself."))
                    .child(note.map_or_else(|| status("Waiting for Amazon…").into_any_element(), IntoElement::into_any_element))
                    .child(div().flex().gap(px(12.))
                        .child(Button::new("reopen").label("Open Amazon again").on_click(cx.listener(|this, _, _, cx| this.reopen_sign_in(cx))))
                        .child(Button::new("cancel").label("Cancel").on_click(cx.listener(|this, _, _, cx| this.cancel_sign_in(cx)))))
                    .child(if self.sign_in_manual {
                        // The other way in: paste the redirect address.
                        div().flex().flex_col().gap(px(10.)).max_w(px(570.)).mt(px(6.))
                            .child(copy("Not continuing? On Amazon’s error page (it looks like this), click the address bar, copy the address (⌘L, then ⌘C), and paste it here.".into()))
                            .child(gpui_kit::img(AMAZON_PAGE.clone()).w(px(570.)).h(px(182.)).rounded(px(8.)))
                            .child(div().flex().items_center().gap(px(12.))
                                .child(div().flex_1().min_w_0().child(TextField::new(&self.sign_in_address).aria_label("Amazon redirect address")))
                                .child(Button::new("sign-in-continue").label("Continue").variant(ButtonVariant::Primary).on_click(cx.listener(|this, _, _, cx| this.submit_sign_in_address(cx)))))
                            .into_any_element()
                    } else {
                        let accent = cx.theme().accent.text;
                        let ring = ui::components::window_focus_ring(cx);
                        use ui::components::AccessibleControlExt as _;
                        div()
                            .id("sign-in-manual")
                            .mt(px(6.))
                            .rounded(px(ui::metrics::radius::POPUP))
                            .accessible_control(
                                gpui_kit::Role::Button,
                                "Not continuing? Paste the address yourself",
                                ring,
                                None,
                                None,
                            )
                            .cursor_pointer()
                            .type_style(ui::text::BODY)
                            .text_color(accent)
                            .hover(|style| style.underline())
                            .child("Not continuing? Paste the address yourself")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sign_in_manual = true;
                                cx.notify();
                            }))
                            .into_any_element()
                    })
                    .into_any_element()
            }
            Account::Error(error) => base()
                .child(div().flex().flex_col().gap(px(8.)).child(heading("Could not connect")).child(copy(error.clone())))
                .child(div().flex().gap(px(12.))
                    .child(Button::new("retry").label("Try loading again").on_click(cx.listener(|this, _, _, cx| this.restore(cx))))
                    .child(Button::new("restart").label("Sign in again").on_click(cx.listener(|this, _, _, cx| { this.account = Account::SignedOut; cx.notify(); }))))
                .into_any_element(),
            Account::Ready(_) => div().into_any_element(),
        }
    }
}

/// What Amazon shows once sign-in finishes, with the address to copy
/// highlighted; shown beside the paste field.
static AMAZON_PAGE: std::sync::LazyLock<std::sync::Arc<gpui_kit::Image>> =
    std::sync::LazyLock::new(|| {
        std::sync::Arc::new(gpui_kit::Image::from_bytes(
            gpui_kit::ImageFormat::Png,
            include_bytes!("../../../../assets/images/amazon-not-found.png").to_vec(),
        ))
    });

/// Choose store → Sign in → Load library, ticking off the steps before
/// `current`.
fn sign_in_steps(current: usize, cx: &Context<Shell>) -> gpui_kit::Div {
    let colors = cx.theme().colors;
    let done_color: gpui_kit::Hsla = gpui_kit::rgb(0x3b8a4a).into();
    let mut row = div().flex().items_center().gap(px(10.)).mb(px(6.));
    for (index, label) in ["Choose store", "Sign in", "Load library"]
        .into_iter()
        .enumerate()
    {
        if index > 0 {
            let line = if index <= current {
                done_color
            } else {
                colors.hairline
            };
            row = row.child(div().h(px(1.)).w(px(32.)).bg(line));
        }
        let marker = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(18.))
            .rounded_full();
        let marker = if index < current {
            marker
                .bg(done_color)
                .child(ui::icon(Icon::Tick).size(px(10.)).text_color(colors.window))
        } else {
            let ink = if index == current {
                colors.ink
            } else {
                colors.ink_secondary
            };
            marker
                .border_1()
                .border_color(if index == current {
                    colors.ink
                } else {
                    colors.hairline
                })
                .child(
                    div()
                        .type_style(ui::text::FOOTNOTE_STRONG)
                        .text_color(ink)
                        .child((index + 1).to_string()),
                )
        };
        let style = if index == current {
            ui::text::CAPTION_MEDIUM
        } else {
            ui::text::CAPTION
        };
        let text = if index == current {
            colors.ink
        } else {
            colors.ink_secondary
        };
        row = row
            .child(marker)
            .child(div().type_style(style).text_color(text).child(label));
    }
    row
}
