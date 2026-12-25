//! Settings: appearance, account and storage.
use super::*;
use gpui_kit::{Role, Toggled};
use ui::components::{AccessibleControlExt as _, Switch, window_focus_ring};

impl Shell {
    pub(crate) fn apply_appearance(&mut self, settings: ui::ThemeSettings, cx: &mut Context<Self>) {
        ui::Theme::apply_settings(settings, cx);
        crate::sync_app_icon(cx.window_appearance(), cx);
        let version = backend::register_appearance_write();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { backend::save_appearance(settings, version) })
                .await;
            if let Err(error) = result {
                let _ = this.update(cx, |this, cx| {
                    this.download_notice = Some(format!("Could not save appearance: {error}"));
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn settings_view(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        let settings = theme.settings;
        let modes = ui::theme::Mode::ALL
            .into_iter()
            .map(|mode| {
                let selected = settings.mode == mode;
                Button::new(format!("appearance-mode-{}", mode.label()))
                    .label(mode.label())
                    .aria_label(format!("Mode, {}", mode.label()))
                    .toggled(selected)
                    .variant(if selected {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut settings = cx.theme().settings;
                        settings.mode = mode;
                        this.apply_appearance(settings, cx);
                    }))
            })
            .collect::<Vec<_>>();
        #[cfg(target_os = "macos")]
        let icons = ui::theme::Mode::ALL
            .into_iter()
            .map(|mode| {
                let selected = settings.app_icon == mode;
                Button::new(format!("app-icon-{}", mode.label()))
                    .label(mode.label())
                    .aria_label(format!("App icon, {}", mode.label()))
                    .toggled(selected)
                    .variant(if selected {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut settings = cx.theme().settings;
                        settings.app_icon = mode;
                        this.apply_appearance(settings, cx);
                    }))
            })
            .collect::<Vec<_>>();
        let ring = window_focus_ring(cx);
        let accents = ui::theme::AccentTheme::ALL
            .into_iter()
            .map(|accent| {
                let selected = settings.accent == accent;
                let color =
                    ui::theme::Accent::resolve(accent, theme.appearance, theme.colors.window);
                let accent_label = format!("{}, {}", accent.name(), accent.note());
                div()
                    .id(format!("appearance-accent-{}", accent.name()))
                    .accessible_control(Role::RadioButton, accent_label, ring, None, None)
                    .aria_selected(selected)
                    .aria_toggled(if selected {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .px(px(14.))
                    .py(px(12.))
                    .rounded(px(10.))
                    .bg(if selected {
                        theme.accent.tint
                    } else {
                        theme.colors.fill
                    })
                    .hover(|style| style.opacity(0.85))
                    .active(|style| style.opacity(0.72))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut settings = cx.theme().settings;
                        settings.accent = accent;
                        this.apply_appearance(settings, cx);
                    }))
                    .child(div().size(px(24.)).rounded_full().bg(color.fill))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .type_style(ui::text::CALLOUT)
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .child(accent.name()),
                            )
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(theme.colors.ink_secondary)
                                    .child(accent.note()),
                            ),
                    )
                    .children(selected.then(|| {
                        ui::icon(Icon::Tick)
                            .size(px(16.))
                            .text_color(theme.accent.text)
                    }))
            })
            .collect::<Vec<_>>();
        let weak = cx.entity().downgrade();
        let toggle = Switch::new("cover-tint", settings.tint_with_cover)
            .aria_label("Tint Now Playing with the cover")
            .aria_description("The player takes its colour from the book you are listening to.")
            .on_toggle(move |on, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    let mut settings = cx.theme().settings;
                    settings.tint_with_cover = on;
                    this.apply_appearance(settings, cx);
                });
            });
        let weak = cx.entity().downgrade();
        let word_toggle = Switch::new("read-along-word-by-word", settings.read_along_word_by_word)
            .aria_label("Read along word by word")
            .aria_description("Short lines in larger type, each word lit as it is spoken.")
            .on_toggle(move |on, _, cx| {
                let _ = weak.update(cx, |this, cx| this.set_read_along_word_by_word(on, cx));
            });
        let appearance = div().flex().flex_col().gap(px(20.)).child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(div().type_style(ui::text::BODY_MEDIUM).child("Mode"))
                .child(div().flex().gap(px(10.)).children(modes)),
        );
        #[cfg(target_os = "macos")]
        let appearance = appearance.child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(div().type_style(ui::text::BODY_MEDIUM).child("App icon"))
                .child(div().flex().gap(px(10.)).children(icons)),
        );
        let appearance = appearance
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(div().type_style(ui::text::BODY_MEDIUM).child("Accent theme"))
                    .children(accents),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .type_style(ui::text::CALLOUT)
                                    .child("Tint Now Playing with the cover"),
                            )
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(theme.colors.ink_secondary)
                                    .child(
                                        "The player takes its colour from the book you are listening to.",
                                    ),
                            ),
                    )
                    .child(toggle),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .type_style(ui::text::CALLOUT)
                                    .child("Read along word by word"),
                            )
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(theme.colors.ink_secondary)
                                    .child(
                                        "Short lines in larger type, each word lit as it is spoken.",
                                    ),
                            ),
                    )
                    .child(word_toggle),
            );
        #[cfg(target_os = "macos")]
        let appearance = {
            let weak = cx.entity().downgrade();
            let dock_toggle = Switch::new("dock-cover", self.prefs.dock_cover)
                .aria_label("Show the book in the Dock")
                .aria_description(
                    "While a book is loaded, the Dock icon shows its cover and progress.",
                )
                .on_toggle(move |on, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.prefs.dock_cover = on;
                        this.save_prefs(cx);
                        this.sync_media(cx);
                        cx.notify();
                    });
                });
            appearance.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(div().type_style(ui::text::CALLOUT).child("Show the book in the Dock"))
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(theme.colors.ink_secondary)
                                    .child("While a book is loaded, the Dock icon shows its cover and progress."),
                            ),
                    )
                    .child(dock_toggle),
            )
        };
        div()
            .max_w(px(640.))
            .flex()
            .flex_col()
            .gap(px(32.))
            .child(settings_section(
                Icon::PaintBoard,
                "Appearance",
                appearance,
                cx,
            ))
            .child(self.discord_settings(cx))
            .children(self.account_settings(cx))
            .children(self.storage_settings(cx))
            .children(self.speech_settings(cx))
            .child(self.about_settings(cx))
            .into_any_element()
    }

    /// Switches read along to Whisper with `model`, downloading it first if
    /// it isn't on this Mac.
    fn use_whisper_model(&mut self, model: crate::whisper::Model, cx: &mut Context<Self>) {
        let switched = self.set_read_along_engine(crate::transcript::Preference::Whisper, cx);
        if crate::whisper::selected() != model {
            self.choose_speech_model(model, cx);
        } else if switched {
            self.retry_read_along(cx);
        }
    }

    /// Read along's engine and the downloaded Whisper model. Where this Mac
    /// has Apple's speech recognition, the listener picks Automatic, Apple or
    /// a Whisper model; elsewhere only the downloaded model can be switched
    /// or removed. With no choice to make there is nothing to show here
    /// (first-time download happens in Read along with progress).
    fn speech_settings(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        use crate::transcript::Preference;
        let ready = matches!(crate::whisper::status(), Ok(crate::whisper::Status::Ready));
        let apple = crate::transcript::apple_available();
        if !apple && !ready && !self.speech_model_busy {
            return None;
        }
        let theme = cx.theme().clone();
        let current = crate::whisper::selected();
        let preference = crate::transcript::preference();
        let model_button = |model: crate::whisper::Model, label: String, selected: bool| {
            Button::new(format!("settings-speech-model-{}", model.id()))
                .label(label)
                .toggled(selected)
                .variant(if selected {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
        };
        let mut body = div().flex().flex_col().gap(px(14.));
        if apple {
            // Apple's is offered unless the book playing is in a language it
            // doesn't know (or it's already the choice, so that shows).
            let locale = self.read_along.as_ref().map(|read| read.locale);
            let apple_offered = preference == Preference::Apple
                || locale
                    .filter(|locale| !locale.is_empty())
                    .is_none_or(|locale| crate::transcript::apple_known(locale) != Some(false));
            let engine_button = |preference_choice: Preference, label: &'static str| {
                Button::new(match preference_choice {
                    Preference::Automatic => "settings-engine-automatic",
                    Preference::Apple => "settings-engine-apple",
                    Preference::Whisper => "settings-engine-whisper",
                })
                .label(label)
                .toggled(preference == preference_choice)
                .variant(if preference == preference_choice {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.confirm_speech_model = None;
                    this.switch_read_along_engine(preference_choice, cx);
                    cx.notify();
                }))
            };
            let mut buttons = vec![engine_button(Preference::Automatic, "Automatic")];
            if apple_offered {
                buttons.push(engine_button(Preference::Apple, "Apple"));
            }
            buttons.extend(crate::whisper::Model::choices().into_iter().map(|model| {
                let label = if crate::whisper::installed(model) {
                    format!("Whisper {}", model.label())
                } else {
                    format!("Whisper {} ({} MB)", model.label(), model.megabytes())
                };
                model_button(
                    model,
                    label,
                    preference == Preference::Whisper && current == model,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.speech_model_busy {
                        return;
                    }
                    // A model that isn't on this Mac yet asks before downloading.
                    if !crate::whisper::installed(model) {
                        this.confirm_speech_model = Some(model);
                    } else {
                        this.use_whisper_model(model, cx);
                    }
                    cx.notify();
                }))
            }));
            let caption = match preference {
                Preference::Automatic => {
                    "Uses your Mac’s built-in speech recognition, and Whisper for languages it doesn’t know."
                }
                Preference::Apple => {
                    "Your Mac’s built-in speech recognition. Books in languages it doesn’t know use Whisper."
                }
                Preference::Whisper => {
                    "Whisper, an open speech model, for every book. Fast runs smoothly on most computers; Most accurate is better with accents and names."
                }
            };
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(setting_row(
                        "Speech recognition".into(),
                        caption.into(),
                        div(),
                        &theme,
                    ))
                    .child(div().flex().flex_wrap().gap(px(10.)).children(buttons))
                    .children(self.confirm_speech_model.map(|model| {
                        setting_row(
                            format!("Download Whisper {}?", model.label()),
                            device_copy(&format!(
                                "{} MB, once. Read along then uses it for every book, and it stays on this Mac until you remove it.",
                                model.megabytes()
                            )),
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    Button::new("settings-cancel-speech-download")
                                        .label("Cancel")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.confirm_speech_model = None;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("settings-confirm-speech-download")
                                        .label("Download")
                                        .variant(ButtonVariant::Primary)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.confirm_speech_model = None;
                                            this.use_whisper_model(model, cx);
                                            cx.notify();
                                        })),
                                ),
                            &theme,
                        )
                    })),
            );
        }
        if ready || self.speech_model_busy {
            let caption = if self.speech_model_busy {
                let progress = self.speech_model_progress.as_ref().map_or(0., |p| {
                    f32::from_bits(p.load(std::sync::atomic::Ordering::Relaxed))
                });
                format!("Downloading {}… {:.0}%", current.label(), progress * 100.)
            } else {
                format!("{}, {} MB", current.label(), current.megabytes())
            };
            let action = Button::new("settings-speech-model")
                .label("Remove")
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.speech_model_busy {
                        return;
                    }
                    this.speech_model_busy = true;
                    cx.notify();
                    cx.spawn(async move |this, cx| {
                        let result = cx
                            .background_spawn(async move { crate::whisper::remove() })
                            .await;
                        let _ = this.update(cx, |this, cx| {
                            this.speech_model_busy = false;
                            if let Err(error) = result {
                                this.download_notice = Some(error.to_string());
                            } else {
                                this.retry_read_along(cx);
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                }));
            let mut model_row = div().flex().flex_col().gap(px(14.)).child(setting_row(
                "Whisper speech model".into(),
                caption,
                action,
                &theme,
            ));
            // With Apple's on offer the models are picked in the row above.
            if !apple {
                let model_buttons = crate::whisper::Model::choices()
                    .into_iter()
                    .map(|model| {
                        model_button(model, model.choice_label(), current == model).on_click(
                            cx.listener(move |this, _, _, cx| {
                                if this.speech_model_busy || crate::whisper::selected() == model {
                                    return;
                                }
                                this.choose_speech_model(model, cx);
                                cx.notify();
                            }),
                        )
                    })
                    .collect::<Vec<_>>();
                model_row = model_row.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(10.))
                        .children(model_buttons),
                );
            }
            if apple {
                body = body.child(div().h(px(1.)).bg(theme.colors.hairline));
            }
            body = body.child(model_row);
        }
        Some(settings_section(Icon::Download, "Read along", body, cx))
    }

    /// Uses Whisper `model` from now on: straight away when it's downloaded,
    /// otherwise after downloading it here, with progress in the model row.
    fn choose_speech_model(&mut self, model: crate::whisper::Model, cx: &mut Context<Self>) {
        self.prefs.speech_model = model;
        self.save_prefs(cx);
        crate::whisper::select(model);
        // Already downloaded: switching is instant.
        if crate::whisper::installed(model) {
            self.retry_read_along(cx);
            return;
        }
        self.speech_model_busy = true;
        let progress = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        self.speech_model_progress = Some(progress.clone());
        // Redraws the percentage while the download runs.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(300))
                    .await;
                let busy = this
                    .update(cx, |this, cx| {
                        cx.notify();
                        this.speech_model_busy
                    })
                    .unwrap_or(false);
                if !busy {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    crate::whisper::download(|fraction| {
                        progress.store(fraction.to_bits(), std::sync::atomic::Ordering::Relaxed)
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.speech_model_busy = false;
                if let Err(error) = result {
                    this.download_notice = Some(error.to_string());
                } else {
                    this.retry_read_along(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn account_settings(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let Account::Ready(library) = &self.account else {
            return None;
        };
        let theme = cx.theme().clone();
        if library.is_own_files() {
            let row = setting_row(
                "Audible".into(),
                "Not connected. Connect to add your Audible library; your own books stay.".into(),
                Button::new("settings-connect-audible")
                    .label("Connect Audible…")
                    .on_click(cx.listener(|this, _, _, cx| this.connect_audible(cx))),
                &theme,
            );
            return Some(settings_section(Icon::UserCircle, "Account", row, cx));
        }
        let status = if library.offline {
            &device_copy("Offline. Showing the library saved on this Mac.")
        } else {
            "Connected. Progress syncs with your other devices."
        };
        let marketplace = library.marketplace.clone();
        let actions = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .when(!self.confirm_sign_out, |row| {
                row.child(
                    Button::new("settings-refresh")
                        .label(if self.refreshing {
                            "Refreshing…"
                        } else {
                            "Refresh library"
                        })
                        .icon(Icon::Refresh)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.library_fetched = None;
                            this.refresh_library(cx);
                        })),
                )
                .child(
                    Button::new("settings-change-store")
                        .label("Sign out")
                        .icon(Icon::Logout)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.confirm_sign_out = true;
                            cx.notify();
                        })),
                )
            })
            .when(self.confirm_sign_out, |row| {
                row.child(
                    Button::new("settings-cancel-sign-out")
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.confirm_sign_out = false;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("settings-confirm-sign-out")
                        .label("Sign out")
                        .variant(ButtonVariant::Primary)
                        .on_click(cx.listener(|this, _, _, cx| this.change_store(cx))),
                )
            });
        let caption = if self.confirm_sign_out {
            format!(
                "Sign out of Audible {marketplace}? You can sign in again with any store. {}",
                device_copy("Downloads stay on this Mac.")
            )
        } else {
            status.to_string()
        };
        let row = setting_row(format!("Audible {marketplace}"), caption, actions, &theme);
        Some(settings_section(Icon::UserCircle, "Account", row, cx))
    }

    /// The version, and "Check for Updates…" in release builds.
    fn about_settings(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        let updates = crate::UPDATES_AVAILABLE.load(std::sync::atomic::Ordering::Relaxed);
        let (caption, action) = if updates {
            self.update_status(cx)
        } else {
            (
                "This copy was built locally, so it doesn’t update itself.".into(),
                div().into_any_element(),
            )
        };
        let version_row = setting_row(
            format!("Unabridged {}", env!("CARGO_PKG_VERSION")),
            caption,
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    Button::new("whats-new-settings")
                        .label("What’s New")
                        .icon(Icon::Sparkles)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.open_whats_new(window, cx)),
                        ),
                )
                .child(action),
            &theme,
        );
        let feedback_row = setting_row(
            "Feedback".into(),
            "Found a bug or have an idea? Tell the developer here. No account needed.".into(),
            Button::new("send-feedback")
                .label("Send Feedback…")
                .on_click(cx.listener(|this, _, window, cx| this.open_feedback(window, cx))),
            &theme,
        );
        // A standing invitation, never a prompt: it only shows here. The same
        // links as the website's "Like Unabridged?" line.
        let links = div()
            .flex()
            .flex_wrap()
            .gap(px(10.))
            .child(
                Button::new("star-on-github")
                    .label("Star on GitHub")
                    .icon(Icon::Github)
                    .on_click(|_, _, cx| cx.open_url(crate::REPOSITORY_URL)),
            )
            .child(
                Button::new("buy-me-a-coffee")
                    .label("Buy me a coffee")
                    .image(COFFEE.clone())
                    .on_click(|_, _, cx| cx.open_url(crate::COFFEE_URL)),
            )
            .child(
                Button::new("sponsor-on-github")
                    .label("Sponsor")
                    .icon(Icon::Heart)
                    .icon_color(gpui_kit::rgb(0xdb61a2).into())
                    .on_click(|_, _, cx| cx.open_url(crate::SPONSOR_URL)),
            );
        let star_row = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(setting_row(
                "Enjoying Unabridged?".into(),
                if cfg!(target_os = "macos") {
                    "It’s free and open source. A star helps other Mac listeners find it, and a coffee keeps it going."
                } else {
                    "It’s free and open source. A star helps other PC listeners find it, and a coffee keeps it going."
                }
                .into(),
                div(),
                &theme,
            ))
            .child(links);
        let content = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(version_row)
            .child(div().h(px(1.)).bg(theme.colors.hairline))
            .child(feedback_row)
            .child(div().h(px(1.)).bg(theme.colors.hairline))
            .child(star_row);
        settings_section(Icon::Settings, "About", content, cx)
    }

    /// Sparkle reports in its own window on macOS.
    #[cfg(target_os = "macos")]
    fn update_status(&self, _: &mut Context<Self>) -> (String, gpui_kit::AnyElement) {
        (
            "Checks for updates once a day and installs them when you agree.".into(),
            Button::new("check-for-updates")
                .label("Check for Updates…")
                .icon(Icon::Refresh)
                .on_click(|_, _, _| crate::check_for_updates())
                .into_any_element(),
        )
    }

    /// Windows and Linux report here: checking, downloading, then a restart.
    #[cfg(not(target_os = "macos"))]
    fn update_status(&self, cx: &mut Context<Self>) -> (String, gpui_kit::AnyElement) {
        use crate::self_update::State;
        let state = crate::self_update::state();
        let caption = match &state {
            State::Idle => {
                "Checks for updates once a day and installs them when you restart.".into()
            }
            State::Checking => "Checking for updates…".into(),
            State::UpToDate => "You have the latest version.".into(),
            State::Downloading { version, progress } => {
                format!("Downloading {version}… {:.0}%", progress * 100.)
            }
            State::Ready { version, .. } => {
                format!("Version {version} is ready. It installs when you restart or quit.")
            }
            State::Failed(error) => format!("Couldn’t check for updates: {error}"),
        };
        let action = if matches!(state, State::Ready { .. }) {
            Button::new("restart-to-update")
                .label("Restart to Update")
                .icon(Icon::Refresh)
                .variant(ButtonVariant::Primary)
                .on_click(cx.listener(
                    |this, _, _, cx| match crate::self_update::restart_to_update() {
                        Ok(()) => cx.quit(),
                        Err(error) => {
                            this.download_notice = Some(error.to_string());
                            cx.notify();
                        }
                    },
                ))
        } else {
            Button::new("check-for-updates")
                .label("Check for Updates…")
                .icon(Icon::Refresh)
                .on_click(cx.listener(|_, _, _, cx| {
                    crate::check_for_updates();
                    // Redraws the status until the check settles.
                    cx.spawn(async move |this, cx| {
                        loop {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(300))
                                .await;
                            if this.update(cx, |_, cx| cx.notify()).is_err() {
                                break;
                            }
                            if !matches!(
                                crate::self_update::state(),
                                crate::self_update::State::Checking
                                    | crate::self_update::State::Downloading { .. }
                            ) {
                                break;
                            }
                        }
                    })
                    .detach();
                }))
        };
        (caption, action.into_any_element())
    }

    fn storage_settings(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let Account::Ready(library) = &self.account else {
            return None;
        };
        // Everything here is about Audible downloads.
        if library.is_own_files() {
            return None;
        }
        let theme = cx.theme().clone();
        let directory = backend::books_directory(&library.account_key)?;

        // Download quality: applies to new downloads.
        let current = self.prefs.download_quality;
        let qualities = backend::DownloadQuality::ALL
            .into_iter()
            .map(|quality| {
                Button::new(format!("download-quality-{}", quality.label()))
                    .label(quality.label())
                    .aria_label(format!("Download quality, {}", quality.label()))
                    .toggled(quality == current)
                    .variant(if quality == current {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.set_download_quality(quality, cx)),
                    )
            })
            .collect::<Vec<_>>();
        let quality_caption = match current {
            backend::DownloadQuality::High => {
                "Best sound, about 55 MB per hour of listening. Applies to new downloads."
            }
            backend::DownloadQuality::Standard => {
                "Half the size, about 28 MB per hour. Voices still sound clear. Applies to new downloads."
            }
        };
        let quality_row = setting_row(
            "Download quality".into(),
            quality_caption.into(),
            div().flex().gap(px(8.)).children(qualities),
            &theme,
        );

        // What is downloaded, and how to free the space.
        let books = backend::downloaded_books(&library.account_key);
        let total: u64 = books.iter().map(|book| book.bytes).sum();
        let removable = books.iter().filter(|book| !self.in_use(&book.asin)).count();
        let summary = match books.len() {
            0 => "No books downloaded yet.".to_string(),
            1 => format!(
                "1 book, {} {}",
                backend::size_label(total),
                device_copy("on this Mac.")
            ),
            count => format!(
                "{count} books, {} {}",
                backend::size_label(total),
                device_copy("on this Mac.")
            ),
        };
        let caption = if self.confirm_clear_downloads {
            let kept = books.len() - removable;
            format!(
                "Remove {} {}{} Your progress and bookmarks stay, and you can download them again.",
                model::format::plural(removable as u64, "book"),
                device_copy("from this Mac?"),
                if kept > 0 {
                    " The book you’re listening to stays."
                } else {
                    ""
                }
            )
        } else {
            summary
        };
        let actions = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .when(!self.confirm_clear_downloads, |row| {
                row.child(
                    Button::new("settings-reveal")
                        .label(crate::file_browser::SHOW_LABEL)
                        .icon(Icon::Folder)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let _ = std::fs::create_dir_all(&directory);
                            if let Err(error) = crate::file_browser::open(&directory, false) {
                                this.download_notice = Some(format!(
                                    "Could not open {}: {error}",
                                    crate::file_browser::NAME
                                ));
                                cx.notify();
                            }
                        })),
                )
                .when(removable > 0, |row| {
                    row.child(
                        Button::new("settings-clear-downloads")
                            .label("Remove all")
                            .icon(Icon::Delete)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_clear_downloads = true;
                                cx.notify();
                            })),
                    )
                })
            })
            .when(self.confirm_clear_downloads, |row| {
                row.child(
                    Button::new("settings-cancel-clear")
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.confirm_clear_downloads = false;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("settings-confirm-clear")
                        .label("Remove")
                        .variant(ButtonVariant::Primary)
                        .on_click(cx.listener(|this, _, _, cx| this.remove_all_downloads(cx))),
                )
            });
        let downloads_row = setting_row("Downloaded books".into(), caption, actions, &theme);

        // One line per book, biggest first, each removable on its own.
        let rows =
            books.iter().map(|book| {
                let title = library
                    .items
                    .iter()
                    .find(|item| item.asin == book.asin)
                    .and_then(|item| item.product.title.clone())
                    .unwrap_or_else(|| book.asin.to_string());
                let in_use = self.in_use(&book.asin);
                let asin = book.asin.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .min_h(px(30.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .type_style(ui::text::BODY)
                            .child(title.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .type_style(ui::text::CAPTION.tabular())
                            .text_color(theme.colors.ink_secondary)
                            .child(if in_use {
                                format!("{} · in use", backend::size_label(book.bytes))
                            } else {
                                backend::size_label(book.bytes)
                            }),
                    )
                    .child(div().flex_none().w(px(30.)).when(!in_use, |slot| {
                        let remove_label = format!("Remove download for {title}");
                        slot.child(
                            IconButton::new(
                                format!("remove-download-{}", book.asin),
                                Icon::Delete,
                                16.,
                            )
                            .hit_area(30.)
                            .color(theme.colors.ink_secondary)
                            .hover_fill(theme.colors.fill)
                            .tooltip("Remove download")
                            .aria_label(remove_label)
                            .on_click(cx.listener(
                                move |this, _, _, cx| this.remove_download(asin.clone(), cx),
                            )),
                        )
                    }))
            });

        let content = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(quality_row)
            .child(div().h(px(1.)).bg(theme.colors.hairline))
            .child(downloads_row)
            .when(!books.is_empty(), |content| {
                content.child(div().flex().flex_col().gap(px(2.)).children(rows))
            });
        Some(settings_section(Icon::HardDrive, "Storage", content, cx))
    }
}

/// A titled settings group: an icon and title over a rounded card.
pub(super) fn settings_section(
    icon: Icon,
    title: &'static str,
    content: impl IntoElement,
    cx: &Context<Shell>,
) -> gpui_kit::AnyElement {
    let theme = cx.theme();
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(ui::icon(icon).size(px(18.)).text_color(theme.accent.text))
                .child(
                    div()
                        .id(gpui_kit::SharedString::from(format!(
                            "settings-section-{title}"
                        )))
                        .role(Role::Heading)
                        .aria_level(2)
                        .aria_label(title)
                        .type_style(ui::text::GROUP_TITLE)
                        .child(title),
                ),
        )
        .child(
            div()
                .p(px(18.))
                .rounded(px(ui::metrics::radius::WINDOW))
                .bg(theme.colors.fill)
                .child(content),
        )
        .into_any_element()
}

/// Buy Me a Coffee's own cup, as the website shows it.
static COFFEE: std::sync::LazyLock<std::sync::Arc<gpui_kit::Image>> =
    std::sync::LazyLock::new(|| {
        std::sync::Arc::new(gpui_kit::Image::from_bytes(
            gpui_kit::ImageFormat::Png,
            include_bytes!("../../../../assets/images/buymeacoffee.png").to_vec(),
        ))
    });

/// A label with a caption on the left and an action on the right.
fn setting_row(
    title: String,
    caption: String,
    action: impl IntoElement,
    theme: &ui::Theme,
) -> gpui_kit::Div {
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
                .child(div().type_style(ui::text::CALLOUT).child(title))
                .child(
                    div()
                        .type_style(ui::text::CAPTION)
                        .text_color(theme.colors.ink_secondary)
                        .child(caption),
                ),
        )
        .child(action)
}
