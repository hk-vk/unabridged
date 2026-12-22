//! The import row at the top of On this Mac: drop or choose audiobook
//! files, then see what was found and answer the questions an import
//! couldn't settle on its own.
use crate::library::{ImportReview, LocalImport};
use crate::local::{ChapterSource, Found};
use crate::*;

const FORMATS: &str = "MP3, M4B, M4A, AAC, WAV, FLAC or AIFF";

impl Shell {
    pub(crate) fn local_import_view(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let accent = cx.theme().accent.text;
        let hover_fill = cx.theme().colors.fill;
        let content = match &self.import {
            LocalImport::Idle => import_row(
                "Add your own audiobooks",
                format!(
                    "Drop files or folders here: {FORMATS}. Chapters come from the files, a Libby download or a cue sheet."
                ),
                Some(
                    Button::new("add-local-books")
                        .label("Choose…")
                        .on_click(cx.listener(|this, _, _, cx| this.add_local_books(cx)))
                        .into_any_element(),
                ),
                cx,
            ),
            LocalImport::Reading => import_row(
                "Adding audiobooks…",
                "Reading the files and their chapters.".into(),
                None,
                cx,
            ),
            LocalImport::Done(review) => self.import_review(review, cx),
        };
        div()
            .id("import-audio")
            .w_full()
            .p(px(12.))
            .rounded(px(12.))
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .when(!matches!(self.import, LocalImport::Reading), |area| {
                area.drag_over::<gpui_kit::ExternalPaths>(move |style, _, _, _| {
                    style.bg(hover_fill).border_color(accent)
                })
                .on_drop(cx.listener(
                    |this, files: &gpui_kit::ExternalPaths, _, cx| {
                        this.import_local_books(files.paths().to_vec(), cx);
                    },
                ))
            })
            .child(content)
            .into_any_element()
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
        let (headline, hint) = match (summary.is_empty(), found.unreadable.is_empty()) {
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
            let ask = (book.source == ChapterSource::Missing && answer.is_none()).then(|| {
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
        let unreadable = found.unreadable.iter().take(3).map(|name| {
            div()
                .type_style(ui::text::CAPTION)
                .text_color(color)
                .child(format!("Couldn’t read {name}. The file may be damaged."))
        });
        let more = found.unreadable.len().saturating_sub(3);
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
            .children(groups)
            .children(books)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .when(!found.unreadable.is_empty(), |list| list.pt(px(10.)))
                    .children(unreadable)
                    .when(more > 0, |list| {
                        list.child(div().type_style(ui::text::CAPTION).text_color(color).child(
                            format!(
                                "{} more couldn’t be read.",
                                model::format::plural(more as u64, "file")
                            ),
                        ))
                    }),
            )
            .into_any_element()
    }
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
