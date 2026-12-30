//! What's new: the changes since the version run before, in a sheet over the
//! window. The sidebar offers it on the first launch after an update; Settings
//! opens it any time.
use crate::whats_new::{Mark, RELEASES, Text};
use crate::*;
use gpui_kit::{Role, base::FocusTrapElement as _};
use ui::components::{AccessibleControlExt as _, window_focus_ring};

/// The changelog on the web, for everything in one place.
const CHANGELOG_URL: &str = "https://unabridged.cc/changelog";
const TITLE: &str = concat!("What’s new in ", env!("CARGO_PKG_VERSION"));

impl Shell {
    /// The first launch after an update offers What's new in the sidebar,
    /// for that launch only. A new install has nothing to compare with.
    pub(crate) fn offer_whats_new(&mut self, cx: &mut Context<Self>) {
        let version = env!("CARGO_PKG_VERSION");
        if self.prefs.whats_new_seen.as_deref() == Some(version) {
            return;
        }
        self.whats_new_row = self.prefs.whats_new_seen.is_some() || backend::returning_user();
        self.whats_new_since = self.prefs.whats_new_seen.replace(version.into());
        self.save_prefs(cx);
    }

    pub(crate) fn open_whats_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.whats_new_return_focus = window.focused(cx);
        self.whats_new_open = true;
        self.whats_new_needs_focus = true;
        self.whats_new_row = false;
        cx.notify();
    }

    pub(crate) fn close_whats_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.whats_new_open = false;
        self.whats_new_needs_focus = false;
        if let Some(previous) = self.whats_new_return_focus.take() {
            previous.focus(window, cx);
        }
        cx.notify();
    }

    /// The sidebar row: "What's new", the version and a dot.
    pub(crate) fn whats_new_row(&self, cx: &mut Context<Self>) -> Option<SidebarItem> {
        if !self.whats_new_row {
            return None;
        }
        let theme = cx.theme().clone();
        Some(
            SidebarItem::new("whats-new", Icon::Sparkles, "What’s new")
                .aria_label(format!("What’s new in {}", env!("CARGO_PKG_VERSION")))
                .trailing(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .type_style(ui::text::FOOTNOTE)
                        .text_color(theme.colors.ink_secondary)
                        .child(env!("CARGO_PKG_VERSION"))
                        .child(div().size(px(6.)).rounded_full().bg(theme.accent.text)),
                )
                .on_click(cx.listener(|this, _, window, cx| this.open_whats_new(window, cx))),
        )
    }

    /// The sheet, when open.
    pub(crate) fn whats_new_sheet(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if !self.whats_new_open {
            return None;
        }
        let theme = cx.theme().clone();
        let colors = theme.colors;
        let ring = window_focus_ring(cx);
        let sheet_focus = window
            .use_keyed_state("whats-new-focus", cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        if self.whats_new_needs_focus {
            self.whats_new_needs_focus = false;
            sheet_focus.focus(window, cx);
        }
        let mut body = div()
            .id("whats-new-body")
            .flex_shrink(1.)
            .min_h_0()
            .overflow_y_scroll()
            .px(px(24.))
            .pb(px(16.));
        // Every release since the last one run; older ones are on the website.
        let releases = crate::whats_new::since(&RELEASES, self.whats_new_since.as_deref());
        for (index, release) in releases.iter().enumerate() {
            // One release needs no heading; the sheet's title names it.
            if releases.len() > 1 {
                body = body.child(
                    div()
                        .when(index > 0, |label| {
                            label
                                .mt(px(10.))
                                .pt(px(18.))
                                .border_t_1()
                                .border_color(colors.hairline)
                        })
                        .pb(px(6.))
                        .type_style(ui::text::FOOTNOTE_STRONG)
                        .text_color(colors.ink_secondary)
                        .child(match release.version.as_str() {
                            "Unreleased" => "This build".to_string(),
                            version => version.to_string(),
                        }),
                );
            }
            if let Some(intro) = &release.intro {
                body = body.child(
                    div()
                        .py(px(8.))
                        .type_style(ui::text::BODY)
                        .text_color(colors.ink_secondary)
                        .child(styled(intro, &theme)),
                );
            }
            for change in &release.changes {
                body = body.child(
                    div()
                        .py(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .children(change.title.as_ref().map(|title| {
                            div()
                                .type_style(ui::text::CALLOUT.semibold())
                                .child(title.clone())
                        }))
                        .child(
                            div()
                                .type_style(ui::text::BODY)
                                .line_height(gpui_kit::relative(1.5))
                                .text_color(colors.ink_secondary)
                                .child(styled(&change.body, &theme)),
                        ),
                );
            }
        }
        body = body.child(
            div().flex().pt(px(10.)).child(
                div()
                    .id("whats-new-web")
                    .rounded(px(ui::metrics::radius::POPUP))
                    .accessible_control(
                        Role::Link,
                        "Full changelog on the website",
                        ring,
                        None,
                        None,
                    )
                    .cursor_pointer()
                    .type_style(ui::text::CAPTION)
                    .text_color(colors.ink_secondary)
                    .hover(|style| style.text_color(colors.ink))
                    .child("Full changelog ↗")
                    .on_click(|_, _, cx| cx.open_url(CHANGELOG_URL)),
            ),
        );
        let height = (window.viewport_size().height - px(80.)).min(px(600.));
        let sheet = div()
            .id("whats-new")
            .role(Role::Dialog)
            .aria_label(format!(
                "What’s new in Unabridged {}",
                env!("CARGO_PKG_VERSION")
            ))
            .key_context("ModalSheet")
            .track_focus(&sheet_focus)
            .focus_trap("whats-new-trap", &sheet_focus)
            .occlude()
            .w(px(580.))
            .max_h(height)
            .flex()
            .flex_col()
            .rounded(px(14.))
            .bg(colors.surface_raised)
            .border_1()
            .border_color(colors.border)
            .shadow_lg()
            .overflow_hidden()
            .on_key_down(
                cx.listener(|this, event: &gpui_kit::KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape"
                        && event.keystroke.modifiers.number_of_modifiers() == 0
                    {
                        cx.stop_propagation();
                        this.close_whats_new(window, cx);
                    }
                }),
            )
            // Clicks inside stay inside; the backdrop closes the sheet.
            .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                cx.stop_propagation()
            })
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(12.))
                    .px(px(24.))
                    .pt(px(22.))
                    .pb(px(14.))
                    .child(
                        div()
                            .id("whats-new-title")
                            .role(Role::Heading)
                            .aria_level(1)
                            .aria_label(TITLE)
                            .flex_1()
                            .type_style(ui::text::SECTION_TITLE)
                            .child(TITLE),
                    )
                    .child(
                        IconButton::new("whats-new-close", Icon::Cancel, 12.)
                            .hit_area(24.)
                            .color(colors.ink_secondary)
                            .hover_fill(colors.fill)
                            .tooltip("Close")
                            .on_click(cx.listener(close_sheet)),
                    ),
            )
            .child(body)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(16.))
                    .pl(px(24.))
                    .py(px(12.))
                    .border_t_1()
                    .border_color(colors.hairline)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_x(px(4.))
                            .type_style(ui::text::BODY)
                            .text_color(colors.ink_secondary)
                            .child("Enjoying Unabridged?")
                            .child(
                                div()
                                    .id("whats-new-coffee")
                                    .rounded(px(ui::metrics::radius::POPUP))
                                    .accessible_control(
                                        Role::Link,
                                        "Buy me a coffee",
                                        ring,
                                        None,
                                        None,
                                    )
                                    .cursor_pointer()
                                    .type_style(ui::text::BODY_MEDIUM)
                                    .text_color(theme.accent.text)
                                    .hover(|style| style.text_color(colors.ink))
                                    .child("Buy me a coffee")
                                    .on_click(|_, _, cx| cx.open_url(crate::COFFEE_URL)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                Button::new("whats-new-feedback")
                                    .label("Send Feedback…")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let return_focus = this.whats_new_return_focus.take();
                                        this.whats_new_open = false;
                                        this.whats_new_needs_focus = false;
                                        this.open_feedback(window, cx);
                                        if return_focus.is_some() {
                                            this.feedback_return_focus = return_focus;
                                        }
                                    })),
                            )
                            .child(
                                Button::new("whats-new-done")
                                    .label("Done")
                                    .variant(ButtonVariant::Primary)
                                    .on_click(cx.listener(close_sheet)),
                            ),
                    ),
            );
        Some(
            gpui_kit::deferred(
                div()
                    .id("whats-new-backdrop")
                    .occlude()
                    .on_mouse_down(
                        gpui_kit::MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.close_whats_new(window, cx);
                        }),
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(colors.shadow.opacity(
                        if cx.theme().appearance == ui::theme::Appearance::Dark {
                            0.58
                        } else {
                            0.22
                        },
                    ))
                    .child(sheet),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

fn close_sheet(
    this: &mut Shell,
    _: &gpui_kit::ClickEvent,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    this.close_whats_new(window, cx);
}

/// `text` with its bold words in ink and its code on a soft fill.
fn styled(text: &Text, theme: &ui::Theme) -> gpui_kit::StyledText {
    let highlights = text.marks.iter().map(|(range, mark)| {
        let style = match mark {
            Mark::Strong => gpui_kit::HighlightStyle {
                color: Some(theme.colors.ink),
                font_weight: Some(gpui_kit::FontWeight::MEDIUM),
                ..Default::default()
            },
            Mark::Code => gpui_kit::HighlightStyle {
                background_color: Some(theme.colors.fill),
                ..Default::default()
            },
        };
        (range.clone(), style)
    });
    gpui_kit::StyledText::new(text.plain.clone()).with_highlights(highlights)
}
