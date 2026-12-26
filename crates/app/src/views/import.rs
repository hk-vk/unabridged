//! Adding your own audiobooks: drop files anywhere in the window or choose
//! them from On this Mac (or PC), then see what was found and answer the questions an
//! import couldn't settle on its own.
use crate::library::{ImportReview, LocalImport};
use crate::local::{ChapterSource, Found, Skip};
use crate::*;

const FORMATS: &str = "MP3, M4B, M4A, AAC, WAV, FLAC or AIFF";

impl Shell {
    pub(crate) fn local_import_view(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        match &self.import {
            LocalImport::Idle => import_row(
                "Add your own audiobooks",
                format!(
                    "Drop files or folders anywhere in this window: {FORMATS}. Chapters come from the files, a Libby download or a cue sheet."
                ),
                Some(choose_buttons(ButtonVariant::Secondary, cx)),
                cx,
            ),
            LocalImport::Reading => import_row(
                "Adding audiobooks…",
                "Reading the files and their chapters.".into(),
                None,
                cx,
            ),
            LocalImport::Done(review) => self.import_review(review, cx),
        }
    }

    /// Library for someone using only their own files: their books, with the
    /// way to add more below them. An import and its review come first.
    pub(crate) fn own_library_view(
        &self,
        library: &backend::Library,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let idle = matches!(self.import, LocalImport::Idle);
        if library.items.is_empty() && idle {
            let color = cx.theme().colors.ink_secondary;
            return super::page_base()
                .items_start()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(super::heading("Add your own audiobooks"))
                        .child(super::copy(
                            format!("Drop files or folders anywhere in this window, or choose them. {FORMATS}. Chapters come from the files, a Libby download or a cue sheet."),
                            color,
                        )),
                )
                .child(choose_buttons(ButtonVariant::Primary, cx))
                .into_any_element();
        }
        let import = self.local_import_view(cx);
        if library.items.is_empty() {
            return import;
        }
        let books = self.home_view(library, window, cx);
        let (first, second) = if idle {
            (books, import)
        } else {
            (import, books)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(40.))
            .child(first)
            .child(second)
            .into_any_element()
    }

    /// Covers the window, unseen until files are dragged over it. Dropping
    /// them adds them from any page.
    pub(crate) fn file_drop_area(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        if !matches!(self.account, Account::Ready(_)) || matches!(self.import, LocalImport::Reading)
        {
            return None;
        }
        let theme = cx.theme();
        let accent = theme.accent.text;
        Some(
            div()
                .id("drop-audiobooks")
                .absolute()
                .inset_0()
                .p(px(10.))
                .child(notice_drags_after_typing())
                .child(
                    div()
                        .size_full()
                        .rounded(px(ui::metrics::radius::WINDOW))
                        .border_2()
                        .border_color(accent)
                        .bg(theme.colors.window.opacity(0.9))
                        .flex()
                        .items_center()
                        .justify_center()
                        .type_style(ui::text::BOOK_TITLE)
                        .text_color(accent)
                        .child("Drop to add to your library"),
                )
                .opacity(0.)
                .drag_over::<gpui_kit::ExternalPaths>(|style, _, _, _| style.opacity(1.))
                .on_drop(cx.listener(|this, files: &gpui_kit::ExternalPaths, _, cx| {
                    this.import_local_books(files.paths().to_vec(), cx);
                }))
                .into_any_element(),
        )
    }

    fn import_review(&self, review: &ImportReview, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let color = cx.theme().colors.ink_secondary;
        let hairline = cx.theme().colors.hairline;
        let found = &review.found;
        let added = found.books.iter().filter(|b| !b.known).count() as u64;
        let known = found.books.len() as u64 - added;
        let mut summary = Vec::new();
        if added > 0 {
            summary.push(format!("Added {}", model::format::plural(added, "book")));
        }
        if known > 0 {
            summary.push(format!("{known} already in your library"));
        }
        let (headline, hint) = match (summary.is_empty(), found.skipped.is_empty()) {
            (false, _) => (summary.join(", "), None),
            (true, true) => (
                "No audiobooks found".to_owned(),
                Some(format!("Choose {FORMATS} files, or a folder of them.")),
            ),
            (true, false) => ("Nothing added".to_owned(), None),
        };
        let row = || {
            div()
                .flex()
                .gap(px(14.))
                .py(px(12.))
                .border_t_1()
                .border_color(hairline)
        };
        let question = |ask: String| {
            div()
                .mt(px(8.))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .child(div().type_style(ui::text::CAPTION).mr(px(4.)).child(ask))
        };
        let books = found.books.iter().map(|book| {
            let answer = review.split.get(&book.asin).copied();
            let cover = audible::Asin::new(book.asin.clone()).ok().map(|asin| {
                self.listing_cover(
                    &asin,
                    44.,
                    ui::metrics::radius::COVER,
                    Elevation::CoverThumb,
                    cx,
                )
            });
            // Other questions about this book come first, and a book shorter
            // than a part has nothing to split.
            let waiting = found
                .maybe_one
                .iter()
                .any(|group| group.asins.contains(&book.asin))
                || found
                    .part_of
                    .as_ref()
                    .is_some_and(|part| part.asin == book.asin);
            let ask = (book.source == ChapterSource::Missing
                && answer.is_none()
                && !waiting
                && book.duration_ms > crate::local::PART_MS)
                .then(|| {
                    let (split, whole) = (book.asin.clone(), book.asin.clone());
                    question("Split it into parts so you can skip around?".into())
                        .child(
                            Button::new(format!("split-{}", book.asin))
                                .label("Every 20 minutes")
                                .variant(ButtonVariant::Primary)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.answer_split(split.clone(), true, cx)
                                })),
                        )
                        .child(
                            Button::new(format!("whole-{}", book.asin))
                                .label("Keep as one")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.answer_split(whole.clone(), false, cx)
                                })),
                        )
                });
            row().children(cover).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .type_style(ui::text::BOOK_ROW)
                            .child(book.title.clone()),
                    )
                    .child(
                        div()
                            .type_style(ui::text::CAPTION)
                            .text_color(color)
                            .child(caption(book, answer)),
                    )
                    .children(ask),
            )
        });
        let part_of = found.part_of.as_ref().map(|part| {
            let title = found
                .books
                .iter()
                .find(|book| book.asin == part.asin)
                .map_or("This book", |book| book.title.as_str());
            let folder = part
                .folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let what = match part.part {
                Some(n) => format!("“{title}” looks like part {n} of {} in “{folder}”", part.of),
                None => format!("“{title}” has some of the {} files in “{folder}”", part.of),
            };
            row().child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(div().type_style(ui::text::BODY_MEDIUM).child(what))
                    .child(
                        question("Add the whole folder as one book?".into())
                            .child(
                                Button::new("add-part-folder")
                                    .label("Add folder")
                                    .variant(ButtonVariant::Primary)
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.add_part_folder(cx)),
                                    ),
                            )
                            .child(
                                Button::new("keep-part")
                                    .label("Keep this file alone")
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.keep_part_alone(cx)),
                                    ),
                            ),
                    ),
            )
        });
        let groups = found.maybe_one.iter().map(|group| {
            let count = group.asins.len() as u64;
            // A group is named by its books, which stay put when another
            // group's question is answered.
            let id = &group.asins[0];
            let (combine, separate) = (group.asins.clone(), group.asins.clone());
            let choice =
                if review.combining.is_some() {
                    question("Combining…".into())
                } else {
                    question("Are these one book?".into())
                        .child(
                            Button::new(format!("combine-{id}"))
                                .label("Combine into one")
                                .variant(ButtonVariant::Primary)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.combine_books(combine.clone(), cx)
                                })),
                        )
                        .child(
                            Button::new(format!("separate-{id}"))
                                .label(format!("Keep {}", model::format::plural(count, "book")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.keep_separate(&separate, cx)
                                })),
                        )
                };
            row().child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .type_style(ui::text::BODY_MEDIUM)
                            .child(format!("Found {count} books in “{}”", group.folder)),
                    )
                    .child(choice),
            )
        });
        let mut skipped: std::collections::BTreeMap<Skip, Vec<&str>> = Default::default();
        for file in &found.skipped {
            skipped.entry(file.why).or_default().push(&file.name);
        }
        let skipped = skipped.into_iter().map(|(why, names)| {
            div()
                .type_style(ui::text::CAPTION)
                .text_color(color)
                .child(skip_line(why, &names, self.own_files_only()))
        });
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .pb(px(10.))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(div().type_style(ui::text::BOOK_ROW).child(headline))
                            .children(hint.map(|hint| {
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(color)
                                    .child(hint)
                            })),
                    )
                    .child(
                        Button::new("import-done")
                            .label("Done")
                            .on_click(cx.listener(|this, _, _, cx| this.close_import_review(cx))),
                    ),
            )
            .children(part_of)
            .children(groups)
            .children(books)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .when(!found.skipped.is_empty(), |list| list.pt(px(10.)))
                    .children(skipped),
            )
            .into_any_element()
    }
}

/// Opens the file picker. One picker offers files and folders on macOS;
/// Windows and Linux need one for each.
fn choose_buttons(variant: ButtonVariant, cx: &mut Context<Shell>) -> gpui_kit::AnyElement {
    let one_picker = cfg!(target_os = "macos");
    div()
        .flex()
        .flex_none()
        .gap(px(8.))
        .child(
            Button::new("add-local-books")
                .label(if one_picker {
                    "Choose…"
                } else {
                    "Choose files…"
                })
                .variant(variant)
                .on_click(cx.listener(|this, _, _, cx| this.add_local_books(cx))),
        )
        .when(!one_picker, |row| {
            row.child(
                Button::new("add-local-folder")
                    .label("Choose folder…")
                    .on_click(cx.listener(|this, _, _, cx| this.add_local_folder(cx))),
            )
        })
        .into_any_element()
}

fn import_row(
    title: &str,
    detail: String,
    action: Option<gpui_kit::AnyElement>,
    cx: &mut Context<Shell>,
) -> gpui_kit::AnyElement {
    let color = cx.theme().colors.ink_secondary;
    div()
        .flex()
        .items_center()
        .gap(px(16.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(div().type_style(ui::text::BOOK_ROW).child(title.to_owned()))
                .child(
                    div()
                        .type_style(ui::text::CAPTION)
                        .text_color(color)
                        .child(detail),
                ),
        )
        .children(action)
        .into_any_element()
}

/// One line for the files skipped for one reason: what they are and what
/// to do instead.
fn skip_line(why: Skip, names: &[&str], own_files_only: bool) -> String {
    let many = names.len() > 1;
    let files = match names {
        [one] => (*one).to_owned(),
        [a, b] => format!("{a} and {b}"),
        [a, b, c] => format!("{a}, {b} and {c}"),
        [a, b, rest @ ..] => format!("{a}, {b} and {} more files", rest.len()),
        [] => String::new(),
    };
    let (one, several) = match why {
        Skip::Damaged => (
            "Couldn’t read {}. The file may be damaged.",
            "Couldn’t read {}. The files may be damaged.",
        ),
        Skip::Protected => (
            "{} is copy-protected and only plays in the app it came from.",
            "{} are copy-protected and only play in the app they came from.",
        ),
        Skip::Unsupported => (
            "Unabridged can’t play {} yet. Convert it to MP3 or M4B, then add it.",
            "Unabridged can’t play {} yet. Convert them to MP3 or M4B, then add them.",
        ),
        Skip::Archive => (
            "{} is compressed. Extract it first, then add the folder it makes.",
            "{} are compressed. Extract them first, then add the folders they make.",
        ),
        Skip::Audible if own_files_only => (
            "{} is a copy-protected Audible file. Connect Audible in Settings to listen to it.",
            "{} are copy-protected Audible files. Connect Audible in Settings to listen to them.",
        ),
        Skip::Audible => (
            "{} is a copy-protected Audible file. Your Audible books are already in Library.",
            "{} are copy-protected Audible files. Your Audible books are already in Library.",
        ),
        Skip::OverDrive => (
            "{} only tells OverDrive what to download. Download the book in Libby, then add its folder.",
            "{} only tell OverDrive what to download. Download the books in Libby, then add their folders.",
        ),
        Skip::Ebook => ("{} is an ebook, not audio.", "{} are ebooks, not audio."),
    };
    if many { several } else { one }.replacen("{}", &files, 1)
}

/// "29 files, 31 hr 16 min, 87 chapters from the Libby download".
fn caption(book: &Found, split: Option<bool>) -> String {
    let chapters = model::format::plural(book.chapters as u64, "chapter");
    let mut parts = Vec::new();
    if book.files > 1 {
        parts.push(format!("{} files", book.files));
    }
    parts.push(model::format::hours_minutes(
        std::time::Duration::from_millis(book.duration_ms),
    ));
    parts.push(match (book.source, split) {
        (ChapterSource::Files, _) => chapters,
        (ChapterSource::Libby, _) => format!("{chapters} from the Libby download"),
        (ChapterSource::CueSheet, _) => format!("{chapters} from the cue sheet"),
        (ChapterSource::PerFile, _) => format!("{chapters}, one for each file"),
        (ChapterSource::Missing, None) => "no chapters in the file".into(),
        (ChapterSource::Missing, Some(true)) => "split every 20 minutes".into(),
        (ChapterSource::Missing, Some(false)) => "one chapter".into(),
    });
    parts.join(", ")
}

/// Lets files be dropped right after a key press. GPUI treats nothing as under
/// the pointer from a key press until the pointer moves, and files dragged in
/// from another app don't count as it moving, on any platform.
fn notice_drags_after_typing() -> impl IntoElement {
    gpui_kit::canvas(
        |_, _, _| {},
        |_, _, window, _| {
            window.on_mouse_event(|event: &gpui_kit::MouseMoveEvent, phase, window, cx| {
                if phase.capture() && window.last_input_was_keyboard() && cx.has_active_drag() {
                    let moved = gpui_kit::PlatformInput::MouseMove(event.clone());
                    window.defer(cx, move |window, cx| {
                        window.dispatch_event(moved, cx);
                    });
                }
            });
        },
    )
    .absolute()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DropTarget {
        dropped: Vec<std::path::PathBuf>,
    }

    impl Render for DropTarget {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("target")
                .size_full()
                .child(notice_drags_after_typing())
                .on_drop(cx.listener(|this, files: &gpui_kit::ExternalPaths, _, _| {
                    this.dropped.extend(files.paths().iter().cloned());
                }))
        }
    }

    #[gpui::test]
    fn files_can_be_dropped_right_after_typing(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{FileDropEvent, PlatformInput};
        let (target, cx) = cx.add_window_view(|_, _| DropTarget {
            dropped: Vec::new(),
        });
        let book = std::path::PathBuf::from("Dune.m4b");
        let position = gpui_kit::point(px(50.), px(50.));
        let paths = || gpui_kit::ExternalPaths([book.clone()].into_iter().collect());
        for _ in 0..2 {
            cx.simulate_keystrokes("a");
            for event in [
                FileDropEvent::Entered {
                    position,
                    paths: paths(),
                },
                FileDropEvent::Submit { position },
                FileDropEvent::Ended,
            ] {
                cx.update(|window, cx| {
                    window.dispatch_event(PlatformInput::FileDrop(event), cx);
                });
                cx.run_until_parked();
            }
        }
        target.read_with(cx, |target, _| {
            assert_eq!(target.dropped, [book.clone(), book.clone()]);
        });
    }

    #[test]
    fn captions_say_where_chapters_came_from() {
        let book = |files, source| Found {
            asin: "LOCALX".into(),
            title: "Book".into(),
            files,
            duration_ms: (31 * 60 + 16) * 60_000,
            chapters: 87,
            source,
            known: false,
        };
        assert_eq!(
            caption(&book(29, ChapterSource::Libby), None),
            "29 files, 31 hr 16 min, 87 chapters from the Libby download"
        );
        let missing = book(1, ChapterSource::Missing);
        assert_eq!(
            caption(&missing, None),
            "31 hr 16 min, no chapters in the file"
        );
        assert_eq!(caption(&missing, Some(false)), "31 hr 16 min, one chapter");
    }

    #[test]
    fn skipped_files_say_what_to_do() {
        assert_eq!(
            skip_line(Skip::Archive, &["Dune.zip"], false),
            "Dune.zip is compressed. Extract it first, then add the folder it makes."
        );
        assert_eq!(
            skip_line(Skip::Ebook, &["a.epub", "b.pdf", "c.pdf", "d.pdf"], false),
            "a.epub, b.pdf and 2 more files are ebooks, not audio."
        );
        let audible = |own_files_only| skip_line(Skip::Audible, &["Dune.aax"], own_files_only);
        assert!(audible(true).ends_with("Connect Audible in Settings to listen to it."));
        assert!(audible(false).ends_with("Your Audible books are already in Library."));
    }
}
