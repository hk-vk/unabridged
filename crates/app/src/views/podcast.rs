//! A podcast's page: what it is, and its episodes to play or download.
use crate::*;
use gpui_kit::Role;
use ui::components::{AccessibleControlExt as _, NavDirection, nav_handles, window_focus_ring};

const ROW_HEIGHT: f32 = 68.;

impl Shell {
    pub(crate) fn podcast_view(
        &self,
        library: &backend::Library,
        podcast: &audible::models::LibraryItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let muted = cx.theme().colors.ink_secondary;
        let page = self.podcast.as_ref().filter(|p| p.podcast == podcast.asin);
        let title = podcast.title.clone().unwrap_or_else(|| "Untitled".into());
        let mut about = vec![podcast.author_names()];
        about.extend(
            page.and_then(|page| page.total)
                .map(|total| model::format::plural(total as u64, "episode")),
        );
        about.retain(|part| !part.is_empty());
        let blurb = podcast
            .merchandising_summary
            .as_deref()
            .or(podcast.publisher_summary.as_deref())
            .map(blurb_paragraphs)
            .unwrap_or_default()
            .join(" ");

        div()
            .flex()
            .flex_col()
            .gap(px(28.))
            .child(
                div().flex().child(
                    BackLink::new("podcast-back", self.back_label())
                        .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(36.))
                    .child(self.listing_cover(
                        &podcast.asin,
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
                                    .id("podcast-title")
                                    .role(Role::Heading)
                                    .aria_level(1)
                                    .aria_label(title.clone())
                                    .type_style(ui::text::BOOK_DISPLAY)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .mt(px(10.))
                                    .type_style(ui::text::CALLOUT)
                                    .text_color(muted)
                                    .child(about.join(" · ")),
                            )
                            .when(!blurb.is_empty(), |el| {
                                el.child(
                                    div()
                                        .mt(px(14.))
                                        .max_w(px(620.))
                                        .line_clamp(3)
                                        .type_style(ui::text::BODY)
                                        .child(blurb),
                                )
                            })
                            .children(page.and_then(|page| {
                                self.podcast_action(library, page, cx)
                                    .map(|action| div().mt(px(20.)).flex().child(action))
                            })),
                    ),
            )
            .children(page.map(|page| self.episodes_view(library, page, window, cx)))
            .into_any_element()
    }

    /// The main button: the podcast's episode in the player, else the one last
    /// left unfinished, else the first listed that isn't finished.
    fn podcast_action(
        &self,
        library: &backend::Library,
        page: &podcasts::PodcastPage,
        cx: &mut Context<Self>,
    ) -> Option<Button> {
        let of_this = |item: &&audible::models::LibraryItem| {
            item.parent_asin.as_deref() == Some(page.podcast.as_str())
        };
        let button = Button::new("podcast-play").variant(ButtonVariant::Primary);
        if let Some(active) = &self.player
            && library.find(&active.asin).filter(of_this).is_some()
        {
            let playing = active.player.is_playing();
            return Some(
                button
                    .label(if playing { "Pause" } else { "Play" })
                    .icon(if playing { Icon::Pause } else { Icon::Play })
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_playback(cx))),
            );
        }
        let started = library
            .episodes
            .values()
            .filter(of_this)
            .filter(|item| book_progress(item).unwrap_or(0.) > 0. && !book_finished(item))
            .max_by_key(|item| {
                (
                    library
                        .listened
                        .get(item.asin.as_str())
                        .copied()
                        .unwrap_or(0),
                    item.release_date.as_deref().unwrap_or(""),
                    item.asin.as_str(),
                )
            });
        let first = || {
            let mut listed = page.episodes.iter().filter_map(|asin| library.find(asin));
            listed.find(|item| !book_finished(item))
        };
        let (verb, item) = match started {
            Some(item) => ("Continue", item),
            None => ("Play", first()?),
        };
        let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
        // A long title would push the button past the window.
        let mut shown: String = title.chars().take(48).collect();
        if shown.len() < title.len() {
            shown.push('…');
        }
        let (key, asin) = (library.account_key.clone(), item.asin.clone());
        Some(
            button
                .label(format!("{verb}: {shown}"))
                .aria_label(format!("{verb}: {title}"))
                .icon(Icon::Play)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.start_player(key.clone(), asin.clone(), title.clone(), cx)
                })),
        )
    }

    fn episodes_view(
        &self,
        library: &backend::Library,
        page: &podcasts::PodcastPage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let muted = cx.theme().colors.ink_secondary;
        let query = self.episode_search.read(cx).value().trim().to_lowercase();
        let shown: std::rc::Rc<[audible::Asin]> = page
            .episodes
            .iter()
            .filter(|asin| {
                query.is_empty()
                    || library
                        .find(asin)
                        .and_then(|item| item.title.as_ref())
                        .is_some_and(|title| title.to_lowercase().contains(&query))
            })
            .cloned()
            .collect();
        let oldest_first = page.oldest_first;
        let handles = nav_handles("episodes-nav", shown.len(), window, cx);
        let rows = super::long_list::Rows {
            count: shown.len(),
            height: px(ROW_HEIGHT),
            gap: px(0.),
        };
        let note = |text: String| {
            div()
                .type_style(ui::text::BODY)
                .text_color(muted)
                .child(text)
        };
        let list = (!shown.is_empty()).then(|| {
            let (shown, handles_for_rows) = (shown.clone(), handles.clone());
            self.long_list(
                "episodes",
                rows,
                1,
                handles,
                cx,
                move |shell, library, row, cx| match library.find(&shown[row]) {
                    Some(item) => shell.episode_row(library, item, row, &handles_for_rows, cx),
                    None => div().into_any_element(),
                },
            )
        });
        let searching = !query.is_empty() && page.has_more();
        let below = if let Some(error) = &page.error {
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(note(format!("Could not load the episodes: {error}")))
                    .child(
                        Button::new("episodes-retry")
                            .label("Try again")
                            .on_click(cx.listener(|this, _, _, cx| this.retry_episodes(cx))),
                    )
                    .into_any_element(),
            )
        } else if page.loading || searching {
            let text = if searching {
                format!(
                    "Looking through {} of {}…",
                    page.episodes.len(),
                    model::format::plural(page.total.unwrap_or(0) as u64, "episode")
                )
            } else {
                "Loading episodes…".into()
            };
            Some(
                note(String::new())
                    .child(ShimmerText::new(text))
                    .into_any_element(),
            )
        } else if shown.is_empty() {
            Some(
                note(if query.is_empty() {
                    "No episodes yet.".into()
                } else {
                    "No episodes match.".into()
                })
                .into_any_element(),
            )
        } else {
            None
        };
        // Drawn below the last row: coming into view asks for more.
        let shell = cx.weak_entity();
        let more = (page.has_more() && page.error.is_none()).then(|| {
            gpui_kit::canvas(
                move |bounds, window, cx| {
                    let view = window.content_mask().bounds;
                    if bounds.top() < view.bottom() + view.size.height {
                        let _ = shell.update(cx, |shell, cx| shell.load_more_episodes(cx));
                    }
                },
                |_, _, _, _| {},
            )
            .w_full()
            .h(px(1.))
        });

        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .mt(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(SectionHeader::new("episodes-heading", "Episodes")),
                    )
                    .child(
                        div().w(px(200.)).child(
                            TextField::new(&self.episode_search).aria_label("Search episodes"),
                        ),
                    )
                    .child(
                        Button::new("episodes-order")
                            .label(if oldest_first {
                                "Oldest first"
                            } else {
                                "Newest first"
                            })
                            .icon(Icon::Sort)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_oldest_first(!oldest_first, cx)
                            })),
                    ),
            )
            .children(list)
            .children(more)
            .children(below)
            .into_any_element()
    }

    /// An episode: play or pause, its title over when it came out and how
    /// much is left, then its download.
    fn episode_row(
        &self,
        library: &backend::Library,
        item: &audible::models::LibraryItem,
        index: usize,
        handles: &std::rc::Rc<[gpui_kit::FocusHandle]>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.colors.ink_secondary;
        let row_hover = theme.colors.fill.opacity(0.6);
        let ring = window_focus_ring(cx);
        let asin = item.asin.clone();
        let key = library.account_key.clone();
        let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
        let finished = book_finished(item);
        let percent = book_progress(item).unwrap_or(0.);
        let started = percent > 0. && !finished;
        let loaded = self.player.as_ref().filter(|p| p.asin == asin);
        let playing = loaded.is_some_and(|p| p.player.is_playing());
        let status = if finished {
            Some("Finished".to_string())
        } else {
            let left = item
                .listening_status
                .as_ref()
                .and_then(|status| status.time_remaining_seconds)
                .filter(|_| started)
                .map(|seconds| model::format::time_left(self.listening_left(seconds)));
            left.or_else(|| item.runtime_length_min.map(super::length_label))
        };
        let about = item
            .release_date
            .as_deref()
            .map(released)
            .into_iter()
            .chain(status)
            .collect::<Vec<_>>()
            .join(" · ");
        let action = if playing { "Pause" } else { "Play" };
        let downloaded = backend::downloaded_path(&key, &asin).is_some();
        let group: gpui_kit::SharedString = format!("episode-row-{asin}").into();
        let finish_label = if finished {
            "Mark as unfinished"
        } else {
            "Mark as finished"
        };
        let play = {
            let (key, asin, title) = (key.clone(), asin.clone(), title.clone());
            move |this: &mut Shell, cx: &mut Context<Shell>| {
                if this.player.as_ref().is_some_and(|p| p.asin == asin) {
                    this.toggle_playback(cx);
                } else {
                    this.start_player(key.clone(), asin.clone(), title.clone(), cx);
                }
            }
        };
        let finish_asin = asin.clone();
        div()
            .flex()
            .items_center()
            .group(group.clone())
            .relative()
            .gap(px(12.))
            .mx(px(-10.))
            .px(px(10.))
            .h(px(ROW_HEIGHT))
            .rounded(px(10.))
            .hover(move |style| style.bg(row_hover))
            .child(
                div()
                    .absolute()
                    .left(px(62.))
                    .right(px(10.))
                    .bottom_0()
                    .h(px(1.))
                    .bg(theme.colors.hairline),
            )
            .child(
                super::book_menu::on_right_click(
                    div()
                        .id(format!("episode-{asin}"))
                        .rounded(px(8.))
                        .accessible_control(
                            Role::Button,
                            format!("{action} {title}, {about}"),
                            ring,
                            None,
                            handles.get(index),
                        )
                        .arrow_nav(handles.clone(), index, NavDirection::Vertical, false),
                    asin.clone(),
                    cx,
                )
                .cursor_pointer()
                .active(|style| style.opacity(0.8))
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(14.))
                .on_click(cx.listener(move |this, _, _, cx| play(this, cx)))
                .child(
                    div()
                        .flex_none()
                        .size(px(38.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(if loaded.is_some() {
                            theme.accent.fill
                        } else {
                            theme.colors.fill
                        })
                        .child(
                            ui::icon(if playing { Icon::Pause } else { Icon::Play })
                                .size(px(15.))
                                .text_color(if loaded.is_some() {
                                    theme.colors.window
                                } else {
                                    theme.colors.ink
                                }),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                // Room for descenders, which the cut-off clips.
                                .pb(px(2.))
                                .truncate()
                                .type_style(ui::text::BOOK_SMALL)
                                .when(finished, |el| el.text_color(muted))
                                .child(title.clone()),
                        )
                        .child(
                            div()
                                .type_style(ui::text::CAPTION.tabular())
                                .text_color(muted)
                                .truncate()
                                .child(about),
                        )
                        .when(started, |el| {
                            el.child(
                                div()
                                    .mt(px(5.))
                                    .w(px(220.))
                                    .h(px(3.))
                                    .rounded_full()
                                    .bg(theme.colors.hairline)
                                    .child(
                                        div()
                                            .h_full()
                                            .w(gpui_kit::relative((percent / 100.) as f32))
                                            .rounded_full()
                                            .bg(theme.accent.fill),
                                    ),
                            )
                        }),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .min_w(px(62.))
                    .gap(px(2.))
                    .child(
                        IconButton::new(format!("finished-{asin}"), Icon::CheckmarkCircle, 16.)
                            .hit_area(30.)
                            .shown_in(group)
                            .color(if finished { theme.accent.text } else { muted })
                            .hover_fill(theme.colors.fill)
                            .tooltip(finish_label)
                            .aria_label(format!("{finish_label}, {title}"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_finished(finish_asin.clone(), !finished, cx)
                            })),
                    )
                    .child(if downloaded {
                        div()
                            .id(format!("downloaded-{asin}"))
                            .role(Role::Image)
                            .aria_label("Downloaded")
                            .size(px(30.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                ui::icon(Icon::Tick)
                                    .size(px(16.))
                                    .text_color(theme.accent.text),
                            )
                            .into_any_element()
                    } else {
                        self.download_icon_in(
                            &format!("episode-{asin}"),
                            &key,
                            &asin,
                            &title,
                            (muted, muted, theme.colors.fill),
                            cx,
                        )
                        .unwrap_or_else(|| div().into_any_element())
                    }),
            )
            .into_any_element()
    }
}

/// "2024-03-05" as "5 Mar 2024".
fn released(date: &str) -> String {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map(|day| day.format("%-d %b %Y").to_string())
        .unwrap_or_else(|_| date.to_owned())
}
