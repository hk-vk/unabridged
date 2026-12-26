//! Discord Rich Presence UI: a compact row in Settings (with 1-click PKCE
//! "Connect Discord" and automatic Local IPC fallback) and a focused, zero-scroll
//! Customize modal sheet with a live 3-line Discord preview.

use crate::discord::{BadgeStyle, ButtonStyle, ConnectionState, ProgressMode, Snapshot, ThirdLine};
use crate::*;
use gpui_kit::{Role, base::FocusTrapElement as _, rgb};
use ui::components::Switch;

static ICON_DARK: std::sync::LazyLock<std::sync::Arc<gpui_kit::Image>> =
    std::sync::LazyLock::new(|| {
        std::sync::Arc::new(gpui_kit::Image::from_bytes(
            gpui_kit::ImageFormat::Png,
            include_bytes!("../../../../assets/discord/unabridged_icon_dark.png").to_vec(),
        ))
    });

static ICON_LIGHT: std::sync::LazyLock<std::sync::Arc<gpui_kit::Image>> =
    std::sync::LazyLock::new(|| {
        std::sync::Arc::new(gpui_kit::Image::from_bytes(
            gpui_kit::ImageFormat::Png,
            include_bytes!("../../../../assets/discord/unabridged_icon_light.png").to_vec(),
        ))
    });

/// Sample book shown inside the live preview when nothing is currently loaded.
fn preview_sample() -> Snapshot {
    Snapshot {
        id: "B0PREVIEW".into(),
        title: "Long Winter Light".into(),
        author: "Mara Ellison".into(),
        chapter: Some("Ch. 8: Snowline".into()),
        cover_url: None,
        audible_url: Some("https://www.audible.com/pd/B0PREVIEW".into()),
        chapter_elapsed: 862.0,
        chapter_duration: 1865.0,
        book_elapsed: 35640.0,
        book_duration: 57780.0,
        playing: true,
        rate: 1.2,
    }
}

fn status_dot_color(state: ConnectionState, hidden_book: bool) -> gpui_kit::Hsla {
    if hidden_book {
        return rgb(0xF0A216).into();
    }
    match state {
        ConnectionState::ConnectedOAuth | ConnectionState::ConnectedIpc => rgb(0x23A55A).into(),
        ConnectionState::SigningIn | ConnectionState::MissingAppId | ConnectionState::AuthError => {
            rgb(0xF0A216).into()
        }
        ConnectionState::WaitingForDiscord | ConnectionState::Off => rgb(0x8E8799).into(),
    }
}

fn status_summary(
    enabled: bool,
    conn: ConnectionState,
    username: Option<&str>,
    book_hidden: bool,
) -> String {
    if conn == ConnectionState::SigningIn {
        return "Finish signing in in your browser…".to_owned();
    }
    if !enabled {
        return match username {
            Some(user) => format!("Off · Signed in as {user}"),
            None => "Off".to_owned(),
        };
    }
    if book_hidden {
        return "Hidden for this book".to_owned();
    }
    match (conn, username) {
        (ConnectionState::ConnectedOAuth, Some(user)) => format!("Connected as {user}"),
        (ConnectionState::AuthError, _) => "Sign in again to reconnect".to_owned(),
        _ => conn.label().to_owned(),
    }
}

impl Shell {
    pub(crate) fn open_discord_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.discord_sheet_open {
            return;
        }
        self.discord_return_focus = window.focused(cx);
        self.discord_sheet_open = true;
        self.discord_sheet_needs_focus = true;
        cx.notify();
    }

    pub(crate) fn close_discord_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.discord_sheet_open = false;
        self.discord_sheet_needs_focus = false;
        if let Some(previous) = self.discord_return_focus.take() {
            previous.focus(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn update_discord_prefs(
        &mut self,
        mutate: impl FnOnce(&mut crate::discord::Prefs),
        cx: &mut Context<Self>,
    ) {
        mutate(&mut self.prefs.discord);
        self.save_prefs(cx);
        self.sync_discord();
        cx.notify();
    }

    /// Clean, single-card Discord section for Settings.
    pub(crate) fn discord_settings(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        let colors = theme.colors;
        let prefs = &self.prefs.discord;
        let conn = crate::discord::connection_state();
        let username = crate::discord::connected_username();
        let last_err = crate::discord::last_error();
        let active_snapshot = self.discord_snapshot();
        let active_cover = self
            .player
            .as_ref()
            .and_then(|active| self.covers.get(&active.asin).cloned());
        let book_hidden = active_snapshot
            .as_ref()
            .is_some_and(|snap| prefs.is_book_hidden(&snap.id));

        let weak = cx.entity().downgrade();
        let master_switch = Switch::new("discord-enabled", prefs.enabled)
            .aria_label("Share listening activity on Discord")
            .aria_description("Shows your current book and live progress on Discord.")
            .on_toggle(move |on, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.update_discord_prefs(|d| d.enabled = on, cx);
                });
            });

        let status_text = status_summary(prefs.enabled, conn, username.as_deref(), book_hidden);
        let dot_color = status_dot_color(
            if prefs.enabled || conn == ConnectionState::SigningIn {
                conn
            } else {
                ConnectionState::Off
            },
            prefs.enabled && book_hidden,
        );

        let (strip_title, strip_sub, progress_frac) = match (&active_snapshot, prefs.enabled) {
            (Some(snap), true) if !book_hidden && conn.is_connected() => {
                let line3 = snap.line3(prefs);
                let (sub, frac) = match snap.progress_times(prefs.progress) {
                    Some((elapsed, total)) if total > 0.0 => (
                        format!(
                            "{status_text} · {line3} · {} / {}",
                            crate::discord::format_clock(elapsed),
                            crate::discord::format_clock(total)
                        ),
                        Some((elapsed / total).clamp(0.0, 1.0) as f32),
                    ),
                    _ => (format!("{status_text} · {line3}"), None),
                };
                (snap.title.clone(), sub, frac)
            }
            _ => (
                status_text,
                if username.is_some() {
                    "Shows on Discord Web, Mobile, and Desktop while you listen.".to_owned()
                } else {
                    "Connect Discord for Web & Mobile, or keep Discord Desktop open locally."
                        .to_owned()
                },
                None,
            ),
        };

        let thumb = div()
            .relative()
            .size(px(38.))
            .flex_none()
            .child(if let Some(path) = active_cover {
                Cover::new(path, CoverSize::Square(38.), 7.).into_any_element()
            } else {
                div()
                    .size(px(38.))
                    .rounded(px(7.))
                    .bg(colors.fill)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        ui::icon(Icon::Discord)
                            .size(px(18.))
                            .text_color(colors.ink_secondary),
                    )
                    .into_any_element()
            })
            .child(
                div()
                    .absolute()
                    .right(px(-2.))
                    .bottom(px(-2.))
                    .size(px(11.))
                    .rounded_full()
                    .bg(dot_color)
                    .border_2()
                    .border_color(colors.window),
            );

        let show_connect = username.is_none() || conn == ConnectionState::AuthError;
        let signing_in = conn == ConnectionState::SigningIn;

        let strip_actions = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .when(show_connect, |row| {
                row.child(
                    Button::new("discord-connect")
                        .label(if signing_in {
                            "Signing in…"
                        } else {
                            "Connect Discord"
                        })
                        .variant(if prefs.enabled && !conn.is_connected() {
                            ButtonVariant::Primary
                        } else {
                            ButtonVariant::Secondary
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.begin_discord_sign_in(cx);
                        })),
                )
            })
            .child(
                Button::new("discord-customize")
                    .label("Customize…")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_discord_sheet(window, cx);
                    })),
            );

        let mini_strip = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(10.))
            .bg(colors.surface_raised)
            .border_1()
            .border_color(colors.border)
            .child(thumb)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .truncate()
                            .type_style(ui::text::CAPTION_MEDIUM)
                            .text_color(colors.ink)
                            .child(strip_title),
                    )
                    .child(
                        div()
                            .truncate()
                            .type_style(ui::text::CAPTION)
                            .text_color(colors.ink_secondary)
                            .child(strip_sub),
                    )
                    .children(progress_frac.map(|frac| {
                        div()
                            .mt(px(4.))
                            .h(px(3.))
                            .max_w(px(160.))
                            .rounded_full()
                            .bg(colors.fill)
                            .overflow_hidden()
                            .child(div().h_full().w(relative(frac)).bg(theme.accent.fill))
                    })),
            )
            .child(strip_actions);

        let content = div()
            .flex()
            .flex_col()
            .gap(px(14.))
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
                                    .child("Share listening activity"),
                            )
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(colors.ink_secondary)
                                    .child(
                                        "Shows your current book and live progress on Discord Web, Mobile, and Desktop. Books without a cover online are looked up by title and author with Apple and Open Library.",
                                    ),
                            ),
                    )
                    .child(master_switch),
            )
            .child(mini_strip)
            .children(last_err.map(|msg| {
                div()
                    .type_style(ui::text::CAPTION)
                    .text_color(theme.accent.text)
                    .child(msg)
            }));

        super::settings::settings_section(Icon::Discord, "Discord", content, cx)
    }

    /// Zero-scroll Discord Rich Presence Customize modal sheet.
    pub(crate) fn discord_sheet(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let sheet_focus = window
            .use_keyed_state("discord-sheet-focus", cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        if !self.discord_sheet_open {
            return None;
        }
        if self.discord_sheet_needs_focus {
            self.discord_sheet_needs_focus = false;
            sheet_focus.focus(window, cx);
        }

        let theme = cx.theme().clone();
        let colors = theme.colors;
        let prefs = self.prefs.discord.clone();
        let conn = crate::discord::connection_state();
        let username = crate::discord::connected_username();
        let active_cover = self
            .player
            .as_ref()
            .and_then(|active| self.covers.get(&active.asin).cloned());
        let snapshot = self.discord_snapshot().unwrap_or_else(preview_sample);
        let is_live = self.player.is_some();

        let dc_surface: gpui_kit::Hsla = rgb(0x111214).into();
        let dc_card: gpui_kit::Hsla = rgb(0x232428).into();
        let dc_btn: gpui_kit::Hsla = rgb(0x383A40).into();
        let dc_text: gpui_kit::Hsla = rgb(0xF2F3F5).into();
        let dc_sec: gpui_kit::Hsla = rgb(0xB5BAC1).into();
        let dc_muted: gpui_kit::Hsla = rgb(0x949BA4).into();

        let badge_el = match (snapshot.playing, prefs.badge) {
            (false, _) => Some(
                div()
                    .absolute()
                    .right(px(-4.))
                    .bottom(px(-4.))
                    .size(px(22.))
                    .rounded_full()
                    .bg(rgb(0x2B2438))
                    .border_2()
                    .border_color(dc_card)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ui::icon(Icon::Pause).size(px(10.)).text_color(dc_text)),
            ),
            (true, BadgeStyle::Dark) => Some(
                div()
                    .absolute()
                    .right(px(-4.))
                    .bottom(px(-4.))
                    .size(px(22.))
                    .rounded_full()
                    .bg(rgb(0x17141B))
                    .border_2()
                    .border_color(dc_card)
                    .overflow_hidden()
                    .child(gpui_kit::img(ICON_DARK.clone()).size_full()),
            ),
            (true, BadgeStyle::Light) => Some(
                div()
                    .absolute()
                    .right(px(-4.))
                    .bottom(px(-4.))
                    .size(px(22.))
                    .rounded_full()
                    .bg(rgb(0xFFFFFF))
                    .border_2()
                    .border_color(dc_card)
                    .overflow_hidden()
                    .child(gpui_kit::img(ICON_LIGHT.clone()).size_full()),
            ),
            (true, BadgeStyle::Book) => Some(
                div()
                    .absolute()
                    .right(px(-4.))
                    .bottom(px(-4.))
                    .size(px(22.))
                    .rounded_full()
                    .bg(rgb(0xD63F25))
                    .border_2()
                    .border_color(dc_card)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ui::icon(Icon::Library).size(px(11.)).text_color(dc_text)),
            ),
            (true, BadgeStyle::None) => None,
        };

        let preview_cover = div()
            .relative()
            .size(px(64.))
            .flex_none()
            .child(if let Some(path) = active_cover {
                Cover::new(path, CoverSize::Square(64.), 8.).into_any_element()
            } else {
                div()
                    .size(px(64.))
                    .rounded(px(8.))
                    .bg(rgb(0x262033))
                    .border_1()
                    .border_color(rgb(0x3B324C))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        ui::icon(Icon::Library)
                            .size(px(24.))
                            .text_color(rgb(0xFF8A6B)),
                    )
                    .into_any_element()
            })
            .children(badge_el);

        let progress_row = snapshot
            .playing
            .then(|| snapshot.progress_times(prefs.progress))
            .flatten()
            .map(|(elapsed, total)| {
                let frac = (elapsed / total).clamp(0.02, 1.0) as f32;
                div()
                    .mt(px(5.))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .child(
                        div()
                            .type_style(ui::text::FOOTNOTE.tabular())
                            .text_color(dc_sec)
                            .child(crate::discord::format_clock(elapsed)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h(px(3.5))
                            .rounded_full()
                            .bg(dc_text.opacity(0.2))
                            .overflow_hidden()
                            .child(div().h_full().w(relative(frac)).bg(dc_text)),
                    )
                    .child(
                        div()
                            .type_style(ui::text::FOOTNOTE.tabular())
                            .text_color(dc_sec)
                            .child(crate::discord::format_clock(total)),
                    )
            });

        let mut preview_buttons: Vec<&'static str> = Vec::new();
        match prefs.buttons {
            ButtonStyle::AppOnly => preview_buttons.push("Get Unabridged"),
            ButtonStyle::Both => {
                if snapshot.audible_url.is_some() {
                    preview_buttons.push("View on Audible");
                }
                preview_buttons.push("Get Unabridged");
            }
            ButtonStyle::None => {}
        }

        let preview_card = div().p(px(12.)).rounded(px(12.)).bg(dc_surface).child(
            div()
                .p(px(11.))
                .rounded(px(9.))
                .bg(dc_card)
                .flex()
                .flex_col()
                .gap(px(9.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .type_style(ui::text::FOOTNOTE_STRONG)
                                .text_color(dc_sec)
                                .child("Listening to Unabridged"),
                        )
                        .child(
                            div()
                                .type_style(ui::text::FOOTNOTE)
                                .text_color(dc_muted)
                                .child(if is_live { "Live" } else { "Sample" }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(12.))
                        .child(preview_cover)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(1.))
                                .child(
                                    div()
                                        .truncate()
                                        .type_style(ui::text::BODY_MEDIUM)
                                        .text_color(dc_text)
                                        .child(snapshot.title.clone()),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .type_style(ui::text::CAPTION)
                                        .text_color(dc_sec)
                                        .child(snapshot.line2()),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .type_style(ui::text::FOOTNOTE)
                                        .text_color(dc_muted)
                                        .child(snapshot.line3(&prefs)),
                                )
                                .children(progress_row),
                        ),
                )
                .when(!preview_buttons.is_empty(), |card| {
                    card.child(div().flex().flex_col().gap(px(5.)).children(
                        preview_buttons.into_iter().map(|label| {
                            div()
                                .w_full()
                                .py(px(6.))
                                .rounded(px(6.))
                                .bg(dc_btn)
                                .flex()
                                .items_center()
                                .justify_center()
                                .type_style(ui::text::CAPTION_MEDIUM)
                                .text_color(dc_text)
                                .child(label)
                        }),
                    ))
                }),
        );

        let badge_buttons = BadgeStyle::ALL.into_iter().map(|style| {
            let selected = prefs.badge == style;
            Button::new(format!("discord-badge-{}", style.label()))
                .label(style.label())
                .toggled(selected)
                .variant(if selected {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.update_discord_prefs(|d| d.badge = style, cx);
                }))
        });

        let progress_buttons = ProgressMode::ALL.into_iter().map(|mode| {
            let selected = prefs.progress == mode;
            Button::new(format!("discord-progress-{}", mode.label()))
                .label(mode.label())
                .toggled(selected)
                .variant(if selected {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.update_discord_prefs(|d| d.progress = mode, cx);
                }))
        });

        let line3_buttons = ThirdLine::ALL.into_iter().map(|line| {
            let selected = prefs.third_line == line;
            Button::new(format!("discord-line3-{}", line.label()))
                .label(line.label())
                .toggled(selected)
                .variant(if selected {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.update_discord_prefs(|d| d.third_line = line, cx);
                }))
        });

        let link_buttons = ButtonStyle::ALL.into_iter().map(|style| {
            let selected = prefs.buttons == style;
            Button::new(format!("discord-buttons-{}", style.label()))
                .label(style.label())
                .toggled(selected)
                .variant(if selected {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.update_discord_prefs(|d| d.buttons = style, cx);
                }))
        });

        let weak = cx.entity().downgrade();
        let pause_switch = Switch::new("discord-hide-paused", prefs.hide_when_paused)
            .aria_label("Hide when paused")
            .on_toggle(move |on, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.update_discord_prefs(|d| d.hide_when_paused = on, cx);
                });
            });

        let option_row = |title: &'static str, controls: gpui_kit::Div| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(div().type_style(ui::text::CALLOUT).child(title))
                .child(controls)
        };

        let body = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .px(px(22.))
            .pb(px(18.))
            .child(preview_card)
            .child(option_row(
                "Corner badge",
                div().flex().gap(px(6.)).children(badge_buttons),
            ))
            .child(option_row(
                "Live progress",
                div().flex().gap(px(6.)).children(progress_buttons),
            ))
            .child(option_row(
                "Third line",
                div().flex().gap(px(6.)).children(line3_buttons),
            ))
            .child(option_row(
                "Profile buttons",
                div().flex().gap(px(6.)).children(link_buttons),
            ))
            .child(div().h(px(1.)).bg(colors.hairline))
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
                            .gap(px(2.))
                            .child(div().type_style(ui::text::CALLOUT).child("Hide when paused"))
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(colors.ink_secondary)
                                    .child(
                                        "Clears your status right after pausing. Hide single books from their right-click menu.",
                                    ),
                            ),
                    )
                    .child(pause_switch),
            );

        let footer_status = status_summary(prefs.enabled, conn, username.as_deref(), false);
        let footer_dot = status_dot_color(
            if prefs.enabled || conn == ConnectionState::SigningIn {
                conn
            } else {
                ConnectionState::Off
            },
            false,
        );

        let footer_left = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().size(px(8.)).rounded_full().bg(footer_dot))
            .child(
                div()
                    .type_style(ui::text::CAPTION)
                    .text_color(colors.ink_secondary)
                    .child(footer_status),
            )
            .when(username.is_some(), |row| {
                row.child(
                    Button::new("discord-sheet-disconnect")
                        .label("Disconnect")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.disconnect_discord_account(cx);
                        })),
                )
            })
            .when(username.is_none(), |row| {
                row.child(
                    Button::new("discord-sheet-connect")
                        .label(if conn == ConnectionState::SigningIn {
                            "Signing in…"
                        } else {
                            "Connect Discord"
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.begin_discord_sign_in(cx);
                        })),
                )
            });

        let sheet = div()
            .id("discord-sheet")
            .role(Role::Dialog)
            .aria_label("Discord Rich Presence")
            .key_context("ModalSheet")
            .track_focus(&sheet_focus)
            .focus_trap("discord-sheet-trap", &sheet_focus)
            .occlude()
            .w(px(510.))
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
                        this.close_discord_sheet(window, cx);
                    }
                }),
            )
            .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                cx.stop_propagation()
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .px(px(22.))
                    .pt(px(18.))
                    .pb(px(14.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(9.))
                            .child(
                                ui::icon(Icon::Discord)
                                    .size(px(18.))
                                    .text_color(theme.accent.text),
                            )
                            .child(
                                div()
                                    .id("discord-sheet-title")
                                    .role(Role::Heading)
                                    .aria_level(1)
                                    .aria_label("Discord Rich Presence")
                                    .type_style(ui::text::SECTION_TITLE)
                                    .child("Discord Rich Presence"),
                            ),
                    )
                    .child(
                        IconButton::new("discord-sheet-close", Icon::Cancel, 12.)
                            .hit_area(24.)
                            .color(colors.ink_secondary)
                            .hover_fill(colors.fill)
                            .tooltip("Close")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_discord_sheet(window, cx);
                            })),
                    ),
            )
            .child(body)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(18.))
                    .py(px(12.))
                    .border_t_1()
                    .border_color(colors.hairline)
                    .child(footer_left)
                    .child(
                        Button::new("discord-sheet-done")
                            .label("Done")
                            .variant(ButtonVariant::Primary)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_discord_sheet(window, cx);
                            })),
                    ),
            );

        Some(
            gpui_kit::deferred(
                div()
                    .id("discord-backdrop")
                    .occlude()
                    .on_mouse_down(
                        gpui_kit::MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.close_discord_sheet(window, cx);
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
}
