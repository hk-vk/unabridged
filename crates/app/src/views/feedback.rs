//! The feedback sheet, opened from Settings or What's new: a message, an optional email
//! for a reply, and the app details, sent privately (see `crate::feedback`).
use crate::*;
use gpui_kit::{
    Focusable as _, Role,
    base::FocusTrapElement as _,
    component::input::{Textarea, TextareaState},
};
use ui::components::{Switch, focus_ring_shadows, window_focus_ring};

/// The open feedback form.
pub(crate) struct FeedbackForm {
    message: Entity<TextareaState>,
    email: Entity<InputState>,
    include_details: bool,
    status: Status,
    /// Whether an answer can reach this app, once sent.
    answerable: bool,
    /// Focuses the Done button once after transitioning to `Status::Sent`.
    sent_needs_focus: bool,
    /// Which opening of the form a send belongs to, so a reply that comes
    /// back after it closed and opened again is dropped.
    generation: u64,
}

#[derive(Clone, PartialEq)]
enum Status {
    Editing,
    Sending,
    Sent,
    /// Why it wasn't sent, in a sentence for the form.
    Failed(String),
}

impl Shell {
    pub(crate) fn open_feedback(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.feedback.is_some() {
            return;
        }
        let message = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("What’s working, what isn’t, or what you’d like to see")
                .auto_grow(5, 10)
        });
        let email = cx.new(|cx| InputState::new(window, cx).placeholder("you@example.com"));
        // The email sent last time since the app opened (it's never saved),
        // never the Audible sign-in's.
        if !self.feedback_email.is_empty() {
            let saved = self.feedback_email.clone();
            email.update(cx, |email, cx| email.set_value(saved, window, cx));
        }
        self.feedback_return_focus = window.focused(cx);
        message.update(cx, |message, cx| message.focus(window, cx));
        self.feedback_generation += 1;
        self.feedback = Some(FeedbackForm {
            message,
            email,
            include_details: true,
            status: Status::Editing,
            answerable: false,
            sent_needs_focus: false,
            generation: self.feedback_generation,
        });
        cx.notify();
    }

    fn close_feedback(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.feedback = None;
        if let Some(previous) = self.feedback_return_focus.take() {
            previous.focus(window, cx);
        }
        cx.notify();
    }

    /// The details offered with feedback, from what is loaded now.
    fn feedback_details(&self) -> Vec<(&'static str, String)> {
        let speed = self
            .player
            .as_ref()
            .map(|active| active.player.rate())
            .or(self.prefs.speed)
            .unwrap_or(1.);
        let source = self.player.as_ref().map(|active| {
            if active.is_streaming() {
                "streaming"
            } else {
                "downloaded"
            }
        });
        feedback::details(speed, source)
    }

    fn send_feedback(&mut self, cx: &mut Context<Self>) {
        let details = self.feedback_details();
        let Some(form) = &mut self.feedback else {
            return;
        };
        if matches!(form.status, Status::Sending | Status::Sent) {
            return;
        }
        let message = form.message.read(cx).value().to_string();
        let email = form.email.read(cx).value().trim().to_string();
        if let Some(problem) = feedback::problem(&message, &email) {
            form.status = Status::Failed(problem.into());
            cx.notify();
            return;
        }
        let details = if form.include_details {
            details
        } else {
            Vec::new()
        };
        form.status = Status::Sending;
        let generation = form.generation;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let sent = cx
                .background_spawn({
                    let (message, email) = (message.clone(), email.clone());
                    async move { feedback::send(&message, &email, &details) }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let answerable = matches!(sent, Ok(Some(_)));
                let sent = sent.map(|code| {
                    this.feedback_email = email;
                    if let Some(code) = code {
                        let now = chrono::Utc::now().timestamp_millis();
                        this.conversations.started(code, &message, now);
                        this.save_conversations();
                    }
                });
                if let Some(form) = &mut this.feedback
                    && form.generation == generation
                {
                    form.status = match sent {
                        Ok(()) => {
                            form.sent_needs_focus = true;
                            form.answerable = answerable;
                            Status::Sent
                        }
                        Err(error) => Status::Failed(error.to_string()),
                    };
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The sheet, when open.
    pub(crate) fn feedback_sheet(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let sheet_focus = window
            .use_keyed_state("feedback-focus", cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let done_focus = window
            .use_keyed_state("feedback-done-focus", cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        if let Some(form) = &mut self.feedback
            && form.sent_needs_focus
        {
            form.sent_needs_focus = false;
            done_focus.focus(window, cx);
        }
        let form = self.feedback.as_ref()?;
        let theme = cx.theme().clone();
        let colors = theme.colors;
        let ring = window_focus_ring(cx);
        let sending = form.status == Status::Sending;
        let label = |text: &'static str| {
            div()
                .type_style(ui::text::FOOTNOTE_STRONG)
                .text_color(colors.ink_secondary)
                .child(text)
        };
        let caption = |text: String| {
            div()
                .type_style(ui::text::CAPTION)
                .text_color(colors.ink_secondary)
                .child(text)
        };

        let body = if form.status == Status::Sent {
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .px(px(24.))
                .pb(px(20.))
                .child(div().type_style(ui::text::CALLOUT.semibold()).child("Thank you!"))
                .child(caption(
                    if form.answerable {
                        "Your feedback was sent. It’s read by the developer, and any reply shows up in Settings, under Your feedback. It’s never made public."
                    } else if form.email.read(cx).value().trim().is_empty() {
                        "Your feedback was sent. It’s read by the developer, and it’s never made public."
                    } else {
                        "Your feedback was sent. It’s read by the developer, who may reply by email. It’s never made public."
                    }
                    .into(),
                ))
        } else {
            let weak = cx.entity().downgrade();
            let details_toggle = Switch::new("feedback-details", form.include_details)
                .aria_label("Include app details")
                .on_toggle(move |on, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        if let Some(form) = &mut this.feedback {
                            form.include_details = on;
                        }
                        cx.notify();
                    });
                });
            let details = self
                .feedback_details()
                .into_iter()
                .map(|(_, value)| value)
                .collect::<Vec<_>>()
                .join(" · ");
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .px(px(24.))
                .pb(px(18.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(label("Message"))
                        .child(
                            div()
                                .w_full()
                                .px(px(11.))
                                .py(px(8.))
                                .rounded(px(ui::metrics::radius::FIELD))
                                .elevation(Elevation::Field, &theme, window)
                                .when(form.message.focus_handle(cx).is_focused(window), |el| {
                                    el.shadow(focus_ring_shadows(ring, None))
                                })
                                .child(
                                    Textarea::new(&form.message)
                                        .appearance(false)
                                        .aria_label("Feedback message")
                                        .text_color(colors.ink)
                                        .type_style(ui::text::BODY),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(label("Email (optional)"))
                        .child(TextField::new(&form.email).aria_label("Email address (optional)"))
                        .child(caption(
                            "Only if you’d like a reply by email too. It’s never made public or saved on this computer.".into(),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(3.))
                                .child(
                                    div()
                                        .type_style(ui::text::CALLOUT)
                                        .child("Include app details"),
                                )
                                .child(caption(details)),
                        )
                        .child(details_toggle),
                )
                .children(match &form.status {
                    Status::Failed(problem) => Some(
                        div()
                            .type_style(ui::text::CAPTION)
                            .text_color(theme.accent.text)
                            .child(problem.clone()),
                    ),
                    _ => None,
                })
        };

        let buttons = if form.status == Status::Sent {
            div().child(
                Button::new("feedback-done")
                    .label("Done")
                    .track_focus(&done_focus)
                    .variant(ButtonVariant::Primary)
                    .on_click(cx.listener(|this, _, window, cx| this.close_feedback(window, cx))),
            )
        } else {
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    Button::new("feedback-cancel").label("Cancel").on_click(
                        cx.listener(|this, _, window, cx| this.close_feedback(window, cx)),
                    ),
                )
                .child(
                    Button::new("feedback-send")
                        .label(if sending { "Sending…" } else { "Send" })
                        .variant(ButtonVariant::Primary)
                        .on_click(cx.listener(|this, _, _, cx| this.send_feedback(cx))),
                )
        };

        let sheet = div()
            .id("feedback")
            .role(Role::Dialog)
            .aria_label("Send feedback")
            .key_context("ModalSheet")
            .track_focus(&sheet_focus)
            .focus_trap("feedback-trap", &sheet_focus)
            .occlude()
            .w(px(520.))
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
                        this.close_feedback(window, cx);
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
                    .pb(px(16.))
                    .child(
                        div()
                            .flex_1()
                            // Wraps the caption instead of pushing the close button out.
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .id("feedback-title")
                                    .role(Role::Heading)
                                    .aria_level(1)
                                    .aria_label("Send feedback")
                                    .type_style(ui::text::SECTION_TITLE)
                                    .child("Send feedback"),
                            )
                            .child(caption(
                                "Goes straight to the developer. No account needed.".into(),
                            )),
                    )
                    .child(
                        IconButton::new("feedback-close", Icon::Cancel, 12.)
                            .hit_area(24.)
                            .color(colors.ink_secondary)
                            .hover_fill(colors.fill)
                            .tooltip("Close")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_feedback(window, cx)),
                            ),
                    ),
            )
            .child(body)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .px(px(16.))
                    .py(px(12.))
                    .border_t_1()
                    .border_color(colors.hairline)
                    .child(buttons),
            );
        Some(
            gpui_kit::deferred(
                div()
                    .id("feedback-backdrop")
                    .occlude()
                    .on_mouse_down(
                        gpui_kit::MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            // A message being typed isn't thrown away by a stray click.
                            let typed = this.feedback.as_ref().is_some_and(|form| {
                                form.status != Status::Sent
                                    && !form.message.read(cx).value().trim().is_empty()
                            });
                            if !typed {
                                this.close_feedback(window, cx);
                            }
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
