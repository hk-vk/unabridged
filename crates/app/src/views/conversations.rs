//! Your feedback: what was sent from this computer, where each message stands
//! and the developer's answers, with a way to write back. Opened from Settings
//! (see `crate::conversations`).
use crate::conversations::{CHECK_EVERY, Conversation};
use crate::*;
use gpui_kit::{
    Focusable as _, Role,
    base::FocusTrapElement as _,
    component::input::{Textarea, TextareaState},
};
use ui::components::{AccessibleControlExt as _, focus_ring_shadows, window_focus_ring};

/// Opening the sheet looks again sooner than coming back to the app does.
const CHECK_WHEN_OPENED: std::time::Duration = std::time::Duration::from_secs(30);

/// The open sheet: the list, or one conversation.
pub(crate) struct ConversationsSheet {
    /// The code of the conversation being read.
    open: Option<String>,
    writing: Option<Writing>,
    needs_focus: bool,
}

/// What the listener is writing back.
struct Writing {
    text: Entity<TextareaState>,
    sending: bool,
    /// Why it wasn't sent, in a sentence.
    problem: Option<String>,
}

impl Shell {
    /// Looks for answers, unless that was done less than `every` ago. Without
    /// a connection it says nothing: what is known stays.
    pub(crate) fn check_feedback(&mut self, every: std::time::Duration, cx: &mut Context<Self>) {
        let Some((codes, began)) = self.conversations.begin_check(every) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async move { feedback::check(&codes) })
                .await;
            let _ = this.update(cx, |this, cx| match found {
                Ok(found) => {
                    if this.conversations.apply(found, began) {
                        // One that is being read is seen as it arrives.
                        if let Some(code) = this.open_conversation() {
                            this.conversations.mark_seen(&code);
                        }
                        this.save_conversations();
                        cx.notify();
                    }
                }
                Err(_) => this.conversations.check_failed(began),
            });
        })
        .detach();
    }

    pub(crate) fn check_feedback_on_return(&mut self, cx: &mut Context<Self>) {
        self.check_feedback(CHECK_EVERY, cx);
    }

    pub(crate) fn save_conversations(&mut self) {
        if let Err(error) = self.conversations.save() {
            self.download_notice = Some(format!("Could not save your feedback: {error}"));
        }
    }

    pub(crate) fn open_conversation(&self) -> Option<String> {
        self.conversations_sheet.as_ref()?.open.clone()
    }

    pub(crate) fn open_conversations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.conversations_return_focus = window.focused(cx);
        self.conversations_sheet = Some(ConversationsSheet {
            open: None,
            writing: None,
            needs_focus: true,
        });
        self.check_feedback(CHECK_WHEN_OPENED, cx);
        cx.notify();
    }

    fn close_conversations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.conversations_sheet = None;
        if let Some(previous) = self.conversations_return_focus.take() {
            previous.focus(window, cx);
        }
        cx.notify();
    }

    /// Shows one conversation, or the list.
    pub(crate) fn show_conversation(&mut self, code: Option<String>, cx: &mut Context<Self>) {
        if let Some(code) = &code
            && self
                .conversations
                .find(code)
                .is_some_and(Conversation::unread)
        {
            self.conversations.mark_seen(code);
            self.save_conversations();
        }
        self.conversations_sheet = Some(ConversationsSheet {
            open: code,
            writing: None,
            needs_focus: true,
        });
        cx.notify();
    }

    fn start_writing_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Write your reply")
                .auto_grow(3, 8)
        });
        text.update(cx, |text, cx| text.focus(window, cx));
        if let Some(sheet) = &mut self.conversations_sheet {
            sheet.writing = Some(Writing {
                text,
                sending: false,
                problem: None,
            });
        }
        cx.notify();
    }

    fn send_reply(&mut self, cx: &mut Context<Self>) {
        let Some(sheet) = &mut self.conversations_sheet else {
            return;
        };
        let (Some(code), Some(writing)) = (sheet.open.clone(), &mut sheet.writing) else {
            return;
        };
        if writing.sending {
            return;
        }
        let message = writing.text.read(cx).value().to_string();
        writing.problem = feedback::problem(&message, "").map(Into::into);
        cx.notify();
        if writing.problem.is_some() {
            return;
        }
        writing.sending = true;
        let field = writing.text.entity_id();
        cx.spawn(async move |this, cx| {
            let sent = cx
                .background_spawn({
                    let (code, message) = (code.clone(), message.clone());
                    async move { feedback::write_back(&code, &message) }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(at) = sent {
                    this.conversations.wrote_back(&code, &message, at);
                    this.save_conversations();
                }
                // The sheet may have closed, or moved on to another one.
                if let Some(sheet) = &mut this.conversations_sheet
                    && let Some(writing) = &mut sheet.writing
                    && writing.text.entity_id() == field
                {
                    match sent {
                        Ok(_) => {
                            sheet.writing = None;
                            sheet.needs_focus = true;
                        }
                        Err(error) => {
                            writing.sending = false;
                            writing.problem = Some(error.to_string());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Whether closing the sheet now would lose what is being written.
    fn has_unsent_reply(&self, cx: &Context<Self>) -> bool {
        self.conversations_sheet
            .as_ref()
            .and_then(|sheet| sheet.writing.as_ref())
            .is_some_and(|writing| !writing.text.read(cx).value().trim().is_empty())
    }

    /// The sheet, when open.
    pub(crate) fn conversations_sheet(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let sheet_focus = window
            .use_keyed_state("conversations-focus", cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        if std::mem::take(&mut self.conversations_sheet.as_mut()?.needs_focus) {
            sheet_focus.focus(window, cx);
        }
        let sheet = self.conversations_sheet.as_ref()?;
        let theme = cx.theme().clone();
        let colors = theme.colors;
        let open = sheet
            .open
            .as_deref()
            .and_then(|code| self.conversations.find(code));

        let subtitle = match open {
            None => device_copy("What you’ve sent from this Mac. It’s kept on this Mac only."),
            Some(one) if one.gone => "This conversation is no longer available.".into(),
            Some(one) => match one.status() {
                "Sent" => "Sent. No reply yet.".into(),
                status => status.into(),
            },
        };
        let body = match open {
            None => self.conversation_list(window, cx),
            Some(one) => conversation(one, &theme),
        };
        let writing = sheet
            .writing
            .as_ref()
            .map(|writing| writing_field(writing, &theme, window, cx));

        let buttons = div().flex().items_center().gap(px(10.));
        let buttons = match (&sheet.writing, open) {
            (Some(writing), _) => buttons
                .child(
                    Button::new("reply-cancel")
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(sheet) = &mut this.conversations_sheet {
                                sheet.writing = None;
                                sheet.needs_focus = true;
                            }
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("reply-send")
                        .label(if writing.sending {
                            "Sending…"
                        } else {
                            "Send"
                        })
                        .variant(ButtonVariant::Primary)
                        .on_click(cx.listener(|this, _, _, cx| this.send_reply(cx))),
                ),
            (None, open) => buttons
                .when(open.is_some_and(|one| !one.gone), |buttons| {
                    buttons.child(Button::new("reply").label("Reply").on_click(
                        cx.listener(|this, _, window, cx| this.start_writing_back(window, cx)),
                    ))
                })
                .child(
                    Button::new("conversations-done")
                        .label("Done")
                        .variant(ButtonVariant::Primary)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.close_conversations(window, cx)),
                        ),
                ),
        };

        let height = (window.viewport_size().height - px(80.)).min(px(600.));
        let sheet = div()
            .id("conversations")
            .role(Role::Dialog)
            .aria_label("Your feedback")
            .key_context("ModalSheet")
            .track_focus(&sheet_focus)
            .focus_trap("conversations-trap", &sheet_focus)
            .occlude()
            .w(px(520.))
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
                        if !this.has_unsent_reply(cx) {
                            this.close_conversations(window, cx);
                        }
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
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(px(4.))
                            .when(open.is_some(), |el| {
                                el.child(
                                    BackLink::new("conversations-back", "All feedback").on_click(
                                        cx.listener(|this, _, _, cx| {
                                            if !this.has_unsent_reply(cx) {
                                                this.show_conversation(None, cx);
                                            }
                                        }),
                                    ),
                                )
                            })
                            .child(
                                div()
                                    .id("conversations-title")
                                    .role(Role::Heading)
                                    .aria_level(1)
                                    .aria_label("Your feedback")
                                    .type_style(ui::text::SECTION_TITLE)
                                    .child("Your feedback"),
                            )
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(colors.ink_secondary)
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        IconButton::new("conversations-close", Icon::Cancel, 12.)
                            .hit_area(24.)
                            .color(colors.ink_secondary)
                            .hover_fill(colors.fill)
                            .tooltip("Close")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_conversations(window, cx)
                            })),
                    ),
            )
            .child(
                div()
                    .id("conversations-body")
                    .flex_shrink(1.)
                    .min_h_0()
                    .overflow_y_scroll()
                    .pb(px(16.))
                    .child(body),
            )
            .children(writing)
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
                    .id("conversations-backdrop")
                    .occlude()
                    .on_mouse_down(
                        gpui_kit::MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            // A reply being typed isn't thrown away by a stray click.
                            if !this.has_unsent_reply(cx) {
                                this.close_conversations(window, cx);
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
                    .bg(colors
                        .shadow
                        .opacity(if theme.appearance == ui::theme::Appearance::Dark {
                            0.58
                        } else {
                            0.22
                        }))
                    .child(sheet),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    fn conversation_list(&self, _: &Window, cx: &Context<Self>) -> gpui_kit::Div {
        let theme = cx.theme().clone();
        let colors = theme.colors;
        let ring = window_focus_ring(cx);
        let rows = self
            .conversations
            .all
            .iter()
            .enumerate()
            .map(|(index, one)| {
                let lines = one.lines();
                let first = lines.first().map_or("", |line| line.text);
                let title = first.lines().next().unwrap_or_default().to_string();
                let last = lines.last().map_or(0, |line| line.at);
                let state = format!("{}, {}", one.status(), day(last));
                let unread = one.unread();
                let label = format!(
                    "{title}. {state}{}",
                    if unread { ". New reply" } else { "" }
                );
                let code = one.code.clone();
                div()
                    .id(("conversation", index))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(ui::metrics::radius::FIELD))
                    .accessible_control(Role::Button, label, ring, None, None)
                    .cursor_pointer()
                    .hover(|style| style.bg(colors.fill))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(div().truncate().type_style(ui::text::CALLOUT).child(title))
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(colors.ink_secondary)
                                    .child(state),
                            ),
                    )
                    .when(unread, |row| {
                        row.child(
                            div()
                                .flex_none()
                                .size(px(8.))
                                .rounded_full()
                                .bg(theme.accent.text),
                        )
                    })
                    .child(
                        ui::icon(Icon::ChevronRight)
                            .flex_none()
                            .size(px(14.))
                            .text_color(colors.ink_secondary),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.show_conversation(Some(code.clone()), cx)
                    }))
            });
        div().flex().flex_col().px(px(12.)).children(rows)
    }
}

/// Every message of one conversation. The developer's sit on a soft ground.
fn conversation(one: &Conversation, theme: &ui::Theme) -> gpui_kit::Div {
    let colors = theme.colors;
    let messages = one.lines().into_iter().map(|line| {
        let who = if line.from_developer {
            "Developer"
        } else {
            "You"
        };
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(12.))
            .py(px(10.))
            .when(line.from_developer, |el| {
                el.rounded(px(ui::metrics::radius::FIELD)).bg(colors.fill)
            })
            .child(
                div()
                    .type_style(ui::text::CAPTION)
                    .text_color(colors.ink_secondary)
                    .child(format!("{who}, {}", day(line.at))),
            )
            .child(
                div()
                    .type_style(ui::text::BODY)
                    .line_height(relative(1.5))
                    .child(line.text.to_string()),
            )
    });
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .px(px(12.))
        .children(messages)
}

fn writing_field(
    writing: &Writing,
    theme: &ui::Theme,
    window: &Window,
    cx: &gpui_kit::App,
) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .px(px(24.))
        .pb(px(16.))
        .child(
            div()
                .w_full()
                .px(px(11.))
                .py(px(8.))
                .rounded(px(ui::metrics::radius::FIELD))
                .elevation(Elevation::Field, theme, window)
                .when(writing.text.focus_handle(cx).is_focused(window), |el| {
                    el.shadow(focus_ring_shadows(window_focus_ring(cx), None))
                })
                .child(
                    Textarea::new(&writing.text)
                        .appearance(false)
                        .aria_label("Your reply")
                        .text_color(theme.colors.ink)
                        .type_style(ui::text::BODY),
                ),
        )
        .children(writing.problem.clone().map(|problem| {
            div()
                .type_style(ui::text::CAPTION)
                .text_color(theme.accent.text)
                .child(problem)
        }))
}

/// "31 Dec", with the year when it isn't this one.
fn day(at: i64) -> String {
    use chrono::Datelike as _;
    let Some(at) = chrono::DateTime::from_timestamp_millis(at) else {
        return String::new();
    };
    let at = at.with_timezone(&chrono::Local);
    let this_year = at.year() == chrono::Local::now().year();
    at.format(if this_year { "%-d %b" } else { "%-d %b %Y" })
        .to_string()
}
