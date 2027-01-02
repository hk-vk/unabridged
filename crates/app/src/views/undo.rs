//! The message after a book is taken off a list, with Undo.
use super::menus::Pick;
use crate::*;
use gpui_kit::Role;
use std::rc::Rc;

/// Long enough to read it and get to Undo.
const SHOWN: std::time::Duration = std::time::Duration::from_secs(10);

pub(crate) struct Undo {
    message: String,
    undo: Pick,
}

impl Shell {
    /// Says what was just done, in place of any message before it.
    pub(crate) fn offer_undo(
        &mut self,
        message: String,
        cx: &mut Context<Self>,
        undo: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let undo: Pick = Rc::new(undo);
        let shown = Rc::downgrade(&undo);
        self.undo = Some(Undo { message, undo });
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOWN).await;
            let _ = this.update(cx, |this, cx| {
                // Another message may have taken its place.
                if shown.upgrade().is_some() {
                    this.undo = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn undo_message(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let message = self.undo.as_ref()?.message.clone();
        let colors = cx.theme().colors;
        Some(
            div()
                .id("undo-message")
                .role(Role::Status)
                .aria_label(message.clone())
                .absolute()
                .right(px(24.))
                // Clear of the player, and of what's offered for the selected books.
                .bottom(px(if self.player.is_some() { 96. } else { 24. }
                    + if self.selecting() { 60. } else { 0. }))
                .max_w(px(420.))
                .pl(px(16.))
                .pr(px(10.))
                .py(px(10.))
                .flex()
                .items_center()
                .gap(px(12.))
                .rounded(px(12.))
                .bg(colors.surface_raised)
                .border_1()
                .border_color(colors.border)
                .shadow_lg()
                .occlude()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .type_style(ui::text::BODY)
                        .text_color(colors.ink)
                        .line_clamp(2)
                        .child(message),
                )
                .child(
                    Button::new("undo")
                        .label("Undo")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(last) = this.undo.take() {
                                (last.undo)(this, cx);
                                cx.notify();
                            }
                        })),
                )
                .child(
                    IconButton::new("dismiss-undo", Icon::Cancel, 12.)
                        .hit_area(24.)
                        .hover_fill(colors.fill)
                        .tooltip("Dismiss")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.undo = None;
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }
}
