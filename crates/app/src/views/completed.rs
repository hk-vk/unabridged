//! The book-complete screen: what Now Playing turns into when the last
//! chapter ends, with books to listen to next. Away from Now Playing, a
//! popup leads to it.
use crate::*;
use gpui_kit::{AnimationExt, Role};
use ui::components::{AccessibleControlExt as _, NavDirection, field_focus_ring, nav_handles};

/// Fades and lifts `element` into place after `delay` ms, over `length` ms.
/// Reduced motion shows it at once (the animation's end state).
fn rise<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<gpui_kit::ElementId>,
    delay: u64,
    length: u64,
    lift: f32,
) -> gpui_kit::AnimationElement<E> {
    let total = (delay + length) as f32;
    let start = delay as f32 / total;
    let animation = gpui_kit::Animation::new(std::time::Duration::from_millis(delay + length))
        .with_easing(move |t| {
            let local = ((t - start) / (1. - start)).clamp(0., 1.);
            1. - (1. - local).powi(3)
        });
    element.with_animation(id, animation, move |element, delta| {
        element.top(px(lift * (1. - delta))).opacity(delta)
    })
}

/// "6 hr 12 min" from minutes.
fn runtime(minutes: u32) -> String {
    model::format::hours_minutes(std::time::Duration::from_secs(u64::from(minutes) * 60))
}

impl Shell {
    /// Books to go on to: ones in progress (most recent first), then ones not
    /// started, never the one just finished.
    fn up_next<'a>(
        &'a self,
        library: &'a backend::Library,
        done: &audible::Asin,
    ) -> Vec<&'a audible::models::LibraryItem> {
        let mut books: Vec<_> = self
            .prefs
            .set_aside
            .listening(library)
            .into_iter()
            .filter(|item| &item.asin != done)
            .collect();
        books.extend(self.prefs.set_aside.shown(library).filter(|item| {
            &item.asin != done
                && !podcasts::has_episodes(item)
                && book_progress(item).unwrap_or(0.) == 0.
                && !book_finished(item)
        }));
        books.truncate(4);
        books
    }

    pub(crate) fn completed_view(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let done = self.completed.as_ref()?;
        let Account::Ready(library) = &self.account else {
            return None;
        };
        let item = library.find(&done.asin)?;
        let key = library.account_key.clone();
        let palette = cx
            .theme()
            .book_palette(self.palettes.get(&done.asin).copied());
        let compact = ui::scale::design(window.viewport_size().width) < 1000.;
        let generation = done.generation;
        let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
        let image = self.covers.get(&done.asin).cloned();
        let cover_side = if compact { 160. } else { 200. };
        let server_name = if crate::abs::is_abs(&done.asin) {
            "Audiobookshelf"
        } else {
            "Audible"
        };
        let note = match done.synced {
            _ if !crate::sync::Connection::of(&done.asin).is_some_and(crate::sync::is_on) => {
                "Marked as finished".to_string()
            }
            None => format!("Marking it finished on {server_name}…"),
            Some(true) => format!("Marked as finished on {server_name}"),
            Some(false) => {
                format!("It will be marked finished on {server_name} when you're back online")
            }
        };
        let ring = field_focus_ring(&palette);
        let button = |id: &'static str, label: &'static str, primary: bool| {
            div()
                .id(id)
                .px(px(18.))
                .py(px(10.))
                .rounded(px(9.))
                .accessible_control(
                    Role::Button,
                    label,
                    ring,
                    primary.then_some(palette.field_deep),
                    None,
                )
                .cursor_pointer()
                .type_style(ui::text::BODY_STRONG)
                .when(primary, |b| {
                    b.bg(palette.on_field).text_color(palette.field_deep)
                })
                .when(!primary, |b| {
                    b.bg(palette.on_field_track).text_color(palette.on_field)
                })
                .hover(|style| style.opacity(0.88))
                .active(|style| style.opacity(0.76))
                .child(label)
        };
        let listen_again = {
            let (key, asin, title) = (key.clone(), done.asin.clone(), title.clone());
            button("complete-again", "Listen again", false).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.completed = None;
                    this.start_player_at(key.clone(), asin.clone(), title.clone(), Some(0), cx);
                },
            ))
        };
        let back = button("complete-library", "Back to library", true).on_click(cx.listener(
            |this, _, _, cx| {
                this.completed = None;
                this.page = Page::Library;
                this.previous_page = Page::Library;
                this.navigation_generation += 1;
                cx.notify();
            },
        ));

        let hero = div()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .child(rise(
                div().relative().child(
                    Cover::new(
                        image
                            .map(gpui_kit::ImageSource::from)
                            .unwrap_or_else(|| gpui_kit::ImageSource::from("")),
                        CoverSize::Square(cover_side),
                        ui::metrics::radius::COVER_LARGE,
                    )
                    .alt("completed-cover", format!("Cover of {title}"))
                    .elevation(Elevation::CoverStage),
                ),
                ("complete-cover", generation as usize),
                0,
                600,
                18.,
            ))
            .child(rise(
                div()
                    .relative()
                    .mt(px(28.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(12.))
                    .py(px(5.))
                    .rounded_full()
                    .border_1()
                    .border_color(palette.on_field_track)
                    .type_style(ui::text::BODY_STRONG)
                    .child(
                        ui::icon(Icon::CheckmarkCircle)
                            .size(px(14.))
                            .text_color(palette.on_field),
                    )
                    .child("Finished"),
                ("complete-pill", generation as usize),
                380,
                360,
                8.,
            ))
            .child(rise(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .id("completed-title")
                            .role(Role::Heading)
                            .aria_level(1)
                            .aria_label(title.clone())
                            .mt(px(14.))
                            .max_w(px(760.))
                            .type_style(if compact {
                                ui::text::BOOK_TITLE
                            } else {
                                ui::text::BOOK_BANNER
                            })
                            .child(title.clone()),
                    )
                    .child(
                        div()
                            .mt(px(8.))
                            .type_style(ui::text::CALLOUT)
                            .text_color(palette.on_field_muted)
                            .child(item.author_names()),
                    ),
                ("complete-title", generation as usize),
                220,
                420,
                10.,
            ))
            .child(rise(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .mt(px(28.))
                            .flex()
                            .gap(px(10.))
                            .child(back)
                            .child(listen_again),
                    )
                    .child(
                        div()
                            .mt(px(18.))
                            .type_style(ui::text::CAPTION)
                            .text_color(palette.on_field_muted)
                            .child(note),
                    ),
                ("complete-actions", generation as usize),
                500,
                420,
                10.,
            ));

        let next = self.up_next(library, &done.asin);
        let next_handles = nav_handles("completed-next-nav", next.len(), window, cx);
        let row = (!next.is_empty()).then(|| {
            let cards = next.into_iter().enumerate().map(|(index, book)| {
                let percent = book_progress(book).unwrap_or(0.);
                let detail = match book
                    .listening_status
                    .as_ref()
                    .and_then(|status| status.time_remaining_seconds)
                    .filter(|_| percent > 0.)
                {
                    Some(seconds) => format!(
                        "{percent:.0}% · {}",
                        model::format::time_left(self.listening_left(seconds))
                    ),
                    None => match book.product.runtime_length_min {
                        Some(minutes) => format!("Not started · {}", runtime(minutes)),
                        None => "Not started".into(),
                    },
                };
                let name = book.title.clone().unwrap_or_else(|| "Untitled".into());
                let (key, asin, play_title) = (key.clone(), book.asin.clone(), name.clone());
                let card_label = format!("Play {name}, {detail}");
                let card = div()
                    .id(("complete-next", index))
                    .relative()
                    .w(px(if compact { 180. } else { 220. }))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .p(px(8.))
                    .ml(px(-8.))
                    .rounded(px(10.))
                    .accessible_control(
                        Role::Button,
                        card_label,
                        ring,
                        None,
                        next_handles.get(index),
                    )
                    .arrow_nav(next_handles.clone(), index, NavDirection::Horizontal, false)
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.on_field_track))
                    .active(|style| style.opacity(0.8))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.completed = None;
                        this.start_player(key.clone(), asin.clone(), play_title.clone(), cx);
                    }))
                    .child(self.listing_cover(
                        &book.asin,
                        60.,
                        ui::metrics::radius::COVER,
                        Elevation::CoverThumb,
                        cx,
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .type_style(ui::text::BODY_MEDIUM)
                                    .text_color(palette.on_field)
                                    .line_clamp(2)
                                    .child(name),
                            )
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(palette.on_field_muted)
                                    .truncate()
                                    .child(detail),
                            ),
                    );
                rise(
                    card,
                    ("complete-next-in", generation as usize * 8 + index),
                    820 + index as u64 * 80,
                    420,
                    14.,
                )
            });
            rise(
                div()
                    .relative()
                    .w_full()
                    .px(px(if compact { 24. } else { 56. }))
                    .pt(px(20.))
                    .pb(px(28.))
                    .bg(gpui_kit::black().opacity(0.14))
                    .child(
                        div()
                            .id("completed-up-next-heading")
                            .role(Role::Heading)
                            .aria_level(2)
                            .aria_label("Up next from your library")
                            .mb(px(12.))
                            .type_style(ui::text::BODY_STRONG)
                            .text_color(palette.on_field_muted)
                            .child("Up next from your library"),
                    )
                    .child(div().flex().gap(px(22.)).children(cards)),
                ("complete-next", generation as usize),
                700,
                500,
                40.,
            )
        });

        let radii = gpui_kit::component::window_corner_radii(window, cx);
        Some(
            div()
                .size_full()
                .rounded_tl(radii.top_left)
                .rounded_tr(radii.top_right)
                .rounded_bl(radii.bottom_left)
                .rounded_br(radii.bottom_right)
                .overflow_hidden()
                .flex()
                .flex_col()
                .font_family(ui::typography::family::UI)
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(palette.field, 0.),
                    linear_color_stop(palette.field_deep, 1.),
                ))
                .text_color(palette.on_field)
                .child(div().h(px(52.)).flex_none())
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .px(px(24.))
                        .child(hero),
                )
                .children(row)
                .into_any_element(),
        )
    }

    /// The corner popup for a book that finished while another page showed.
    pub(crate) fn completed_popup(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        if self.page == Page::NowPlaying {
            return None;
        }
        let done = self.completed.as_ref()?;
        let Account::Ready(library) = &self.account else {
            return None;
        };
        let item = library.find(&done.asin)?;
        let palette = cx
            .theme()
            .book_palette(self.palettes.get(&done.asin).copied());
        let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
        let popup_label = format!("You finished {title}. See what's next");
        let ring = field_focus_ring(&palette);
        let popup = div()
            .id("complete-popup")
            .role(Role::Region)
            .aria_label(format!("Finished {title}"))
            .relative()
            .w(px(340.))
            .flex()
            .items_center()
            .gap(px(12.))
            .p(px(12.))
            .rounded(px(14.))
            .bg(palette.field_deep)
            .text_color(palette.on_field)
            .shadow_lg()
            .occlude()
            .child(
                div()
                    .id("complete-popup-open")
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .rounded(px(8.))
                    .accessible_control(Role::Button, popup_label, ring, None, None)
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.open_player(cx)))
                    .child(Cover::new(
                        self.covers
                            .get(&done.asin)
                            .cloned()
                            .map(gpui_kit::ImageSource::from)
                            .unwrap_or_else(|| gpui_kit::ImageSource::from("")),
                        CoverSize::Square(48.),
                        ui::metrics::radius::COVER,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .type_style(ui::text::BODY_STRONG)
                                    .line_clamp(2)
                                    .child(format!("You finished {title}")),
                            )
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(palette.on_field_muted)
                                    .child("See what's next"),
                            ),
                    ),
            )
            .child(
                IconButton::new("complete-popup-close", Icon::Cancel, 12.)
                    .hit_area(24.)
                    .color(palette.on_field_muted)
                    .focus_ring_color(ring)
                    .hover_fill(palette.on_field_track)
                    .tooltip("Dismiss")
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.completed = None;
                        cx.notify();
                    })),
            );
        Some(
            div()
                .absolute()
                .right(px(24.))
                .bottom(px(96.))
                .child(rise(
                    popup,
                    ("complete-popup-in", done.generation as usize),
                    0,
                    320,
                    16.,
                ))
                .into_any_element(),
        )
    }
}
