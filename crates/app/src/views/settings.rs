//! Settings: structured by category (Appearance, Read along, Discord, Account,
//! Storage, About) with live keyword search from the toolbar (`⌘F` / `Ctrl+F`).
use super::*;
use gpui_kit::{Role, Toggled};
use ui::components::{
    AccessibleControlExt as _, NavDirection, Switch, nav_handles, window_focus_ring,
};

/// Top-level category tabs inside Settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SettingsTab {
    #[default]
    Appearance,
    ReadAlong,
    Discord,
    Account,
    Storage,
    About,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 6] = [
        SettingsTab::Appearance,
        SettingsTab::ReadAlong,
        SettingsTab::Discord,
        SettingsTab::Account,
        SettingsTab::Storage,
        SettingsTab::About,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            SettingsTab::Appearance => "Appearance",
            SettingsTab::ReadAlong => "Read along",
            SettingsTab::Discord => "Discord",
            SettingsTab::Account => "Account",
            SettingsTab::Storage => "Storage",
            SettingsTab::About => "About",
        }
    }

    pub const fn icon(self) -> Icon {
        match self {
            SettingsTab::Appearance => Icon::PaintBoard,
            SettingsTab::ReadAlong => Icon::Subtitle,
            SettingsTab::Discord => Icon::Discord,
            SettingsTab::Account => Icon::UserCircle,
            SettingsTab::Storage => Icon::HardDrive,
            SettingsTab::About => Icon::Settings,
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            SettingsTab::Appearance => "settings-tab-appearance",
            SettingsTab::ReadAlong => "settings-tab-read-along",
            SettingsTab::Discord => "settings-tab-discord",
            SettingsTab::Account => "settings-tab-account",
            SettingsTab::Storage => "settings-tab-storage",
            SettingsTab::About => "settings-tab-about",
        }
    }
}

/// Case-insensitive multi-token search matcher: every whitespace-separated word
/// in `query` must appear in at least one entry of `haystack`.
pub(crate) fn query_matches(query: &str, haystack: &[&str]) -> bool {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lowered: Vec<String> = haystack.iter().map(|s| s.to_lowercase()).collect();
    trimmed.split_whitespace().all(|token| {
        let needle = token.to_lowercase();
        lowered.iter().any(|entry| entry.contains(&needle))
    })
}

/// Picks which Settings section is active given each section's visual top
/// offset relative to the scroll viewport (`<= 0` once scrolled past the top).
fn active_index_for_scroll(tops: &[f32], at_bottom: bool) -> usize {
    if tops.is_empty() {
        return 0;
    }
    if at_bottom {
        return tops.len() - 1;
    }
    const THRESHOLD: f32 = 56.0;
    tops.iter()
        .enumerate()
        .rev()
        .find(|(_, top)| **top <= THRESHOLD)
        .map(|(index, _)| index)
        .unwrap_or(0)
}

/// Joins rows with a 1px hairline divider between adjacent items.
fn stack_rows(rows: Vec<gpui_kit::AnyElement>, hairline: gpui_kit::Hsla) -> gpui_kit::Div {
    let mut column = div().flex().flex_col().gap(px(16.));
    for (idx, row) in rows.into_iter().enumerate() {
        if idx > 0 {
            column = column.child(div().h(px(1.)).bg(hairline));
        }
        column = column.child(row);
    }
    column
}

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

    fn available_settings_tabs(&self) -> Vec<SettingsTab> {
        let has_account = matches!(self.account, Account::Ready(_));
        let has_storage = matches!(&self.account, Account::Ready(lib) if !lib.is_own_files());
        SettingsTab::ALL
            .into_iter()
            .filter(|tab| match tab {
                SettingsTab::Account => has_account,
                SettingsTab::Storage => has_storage,
                _ => true,
            })
            .collect()
    }

    pub(crate) fn settings_view(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        let query = self.settings_search.read(cx).value().trim().to_string();

        if !query.is_empty() {
            let mut matches: Vec<gpui_kit::AnyElement> = Vec::new();
            if let Some(el) = self.appearance_settings(&query, cx) {
                matches.push(el);
            }
            if let Some(el) = self.read_along_settings(&query, cx) {
                matches.push(el);
            }
            if query_matches(
                &query,
                &[
                    "discord",
                    "rich presence",
                    "rpc",
                    "activity",
                    "status",
                    "share listening",
                    "profile",
                    "badge",
                    "progress",
                    "pause",
                    "connect",
                    "integrations",
                ],
            ) {
                matches.push(self.discord_settings(cx));
            }
            if query_matches(
                &query,
                &[
                    "account",
                    "audible",
                    "amazon",
                    "store",
                    "marketplace",
                    "library",
                    "refresh",
                    "sign out",
                    "logout",
                    "connect",
                    "sync",
                ],
            ) && let Some(el) = self.account_settings(cx)
            {
                matches.push(el);
            }
            if let Some(el) = self.storage_settings(&query, cx) {
                matches.push(el);
            }
            if let Some(el) = self.about_settings(&query, cx) {
                matches.push(el);
            }

            let count = matches.len();
            let summary = if count == 0 {
                format!("No settings match “{query}”")
            } else {
                format!(
                    "{} matching {} for “{query}”",
                    count,
                    if count == 1 { "section" } else { "sections" }
                )
            };
            let clear_bar = div()
                .flex_none()
                .px(px(36.))
                .py(px(12.))
                .border_b_1()
                .border_color(theme.colors.hairline)
                .child(
                    div()
                        .max_w(px(680.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .child(
                            div()
                                .type_style(ui::text::CAPTION_MEDIUM)
                                .text_color(theme.colors.ink_secondary)
                                .child(summary),
                        )
                        .child(
                            Button::new("settings-clear-search")
                                .label("Clear")
                                .icon(Icon::Cancel)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.settings_search
                                        .update(cx, |input, cx| input.set_value("", window, cx));
                                    cx.notify();
                                })),
                        ),
                );

            let body = if matches.is_empty() {
                div()
                    .max_w(px(680.))
                    .p(px(28.))
                    .rounded(px(ui::metrics::radius::WINDOW))
                    .bg(theme.colors.fill)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .type_style(ui::text::LABEL_STRONG)
                            .child(format!("Nothing found for “{query}”")),
                    )
                    .child(
                        div()
                            .type_style(ui::text::CAPTION)
                            .text_color(theme.colors.ink_secondary)
                            .child(
                                "Try searching for theme, accent, dock, read along, whisper, discord, storage, or updates.",
                            ),
                    )
            } else {
                div()
                    .max_w(px(680.))
                    .flex()
                    .flex_col()
                    .gap(px(28.))
                    .children(matches)
            };

            return div()
                .size_full()
                .flex()
                .flex_col()
                .child(clear_bar)
                .child(
                    div()
                        .id("settings-search-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .px(px(36.))
                        .pt(px(24.))
                        .pb(px(40.))
                        .child(body),
                )
                .into_any_element();
        }

        // Build all available sections in order so the whole Settings page stays
        // smoothly scrollable while the pinned bar above jumps to any section.
        let mut sections: Vec<(SettingsTab, gpui_kit::AnyElement)> = Vec::new();
        for tab in self.available_settings_tabs() {
            let section = match tab {
                SettingsTab::Appearance => self.appearance_settings("", cx),
                SettingsTab::ReadAlong => self.read_along_settings("", cx),
                SettingsTab::Discord => Some(self.discord_settings(cx)),
                SettingsTab::Account => self.account_settings(cx),
                SettingsTab::Storage => self.storage_settings("", cx),
                SettingsTab::About => self.about_settings("", cx),
            };
            if let Some(el) = section {
                sections.push((tab, el));
            }
        }

        let scroll_active_tab = if !self.settings_tab_pinned && !sections.is_empty() {
            let viewport = self.settings_scroll.bounds();
            let offset_y = self.settings_scroll.offset().y;
            let max_y = self.settings_scroll.max_offset().y;
            let at_bottom = max_y > px(0.) && (-offset_y) >= (max_y - px(8.));
            let tops: Option<Vec<f32>> = (0..sections.len())
                .map(|i| {
                    self.settings_scroll
                        .bounds_for_item(i)
                        .map(|item| f32::from(item.origin.y + offset_y - viewport.origin.y))
                })
                .collect();
            tops.map(|tops| sections[active_index_for_scroll(&tops, at_bottom)].0)
        } else {
            None
        };

        let active_tab = scroll_active_tab
            .or_else(|| {
                sections
                    .iter()
                    .any(|(tab, _)| *tab == self.settings_tab)
                    .then_some(self.settings_tab)
            })
            .unwrap_or_else(|| {
                sections
                    .first()
                    .map(|(tab, _)| *tab)
                    .unwrap_or(SettingsTab::Appearance)
            });

        let ring = window_focus_ring(cx);
        let handles = nav_handles("settings-tabs", sections.len(), window, cx);
        let tab_items = sections
            .iter()
            .enumerate()
            .map(|(index, (tab, _))| {
                let tab = *tab;
                let selected = tab == active_tab;
                let fill = theme.colors.fill;
                let focus_handle = handles.get(index).cloned();
                div()
                    .id(tab.id())
                    .accessible_control(
                        Role::Button,
                        tab.label(),
                        ring,
                        None,
                        focus_handle.as_ref(),
                    )
                    .aria_selected(selected)
                    .aria_toggled(if selected {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .arrow_nav(handles.clone(), index, NavDirection::Horizontal, false)
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .h(px(32.))
                    .px(px(11.))
                    .rounded(px(9.))
                    .bg(if selected {
                        theme.accent.tint
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .hover(move |style| {
                        if selected {
                            style.opacity(0.88)
                        } else {
                            style.bg(fill)
                        }
                    })
                    .active(|style| style.opacity(0.75))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings_tab = tab;
                        this.settings_tab_pinned = true;
                        this.settings_scroll.scroll_to_top_of_item(index);
                        cx.notify();
                    }))
                    .child(
                        ui::icon(tab.icon())
                            .size(px(14.))
                            .text_color(if selected {
                                theme.accent.text
                            } else {
                                theme.colors.ink_secondary
                            }),
                    )
                    .child(
                        div()
                            .type_style(if selected {
                                ui::text::BODY_MEDIUM
                            } else {
                                ui::text::BODY
                            })
                            .text_color(if selected {
                                theme.accent.on_tint
                            } else {
                                theme.colors.ink
                            })
                            .child(tab.label()),
                    )
            })
            .collect::<Vec<_>>();

        let tab_bar = div()
            .id("settings-tab-bar")
            .role(Role::Navigation)
            .aria_label("Settings sections")
            .flex_none()
            .px(px(36.))
            .py(px(12.))
            .border_b_1()
            .border_color(theme.colors.hairline)
            .child(
                div()
                    .max_w(px(680.))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .children(tab_items),
            );

        // Each section is a direct child of the scroll container so
        // `scroll_to_top_of_item(index)` lands accurately at its top edge.
        let scroll_items = sections.into_iter().enumerate().map(|(index, (_, el))| {
            div()
                .max_w(px(680.))
                .when(index > 0, |slot| slot.pt(px(28.)))
                .child(el)
        });

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(tab_bar)
            .child(
                div()
                    .id("settings-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.settings_scroll)
                    .on_scroll(cx.listener(|this, _, _, cx| {
                        this.settings_tab_pinned = false;
                        cx.notify();
                    }))
                    .px(px(36.))
                    .pt(px(24.))
                    .pb(px(48.))
                    .children(scroll_items),
            )
            .into_any_element()
    }

    fn appearance_settings(
        &self,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let theme = cx.theme().clone();
        let settings = theme.settings;
        let mut rows: Vec<gpui_kit::AnyElement> = Vec::new();

        if query_matches(
            query,
            &[
                "appearance",
                "mode",
                "light",
                "dark",
                "automatic",
                "system",
                "theme",
            ],
        ) {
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
            rows.push(
                setting_row(
                    "Mode".into(),
                    "Choose light, dark, or match your system.".into(),
                    div().flex().gap(px(8.)).children(modes),
                    &theme,
                )
                .into_any_element(),
            );
        }

        #[cfg(target_os = "macos")]
        if query_matches(
            query,
            &["appearance", "app icon", "dock icon", "light", "dark", "automatic"],
        ) {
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
            rows.push(
                setting_row(
                    "App icon".into(),
                    "Choose which icon Unabridged uses in the Dock.".into(),
                    div().flex().gap(px(8.)).children(icons),
                    &theme,
                )
                .into_any_element(),
            );
        }

        if query_matches(
            query,
            &[
                "appearance",
                "accent",
                "theme",
                "colour",
                "color",
                "ember",
                "fjord",
                "plum",
                "moss",
                "saffron",
            ],
        ) {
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
                        .gap(px(10.))
                        .px(px(12.))
                        .py(px(9.))
                        .min_w(px(176.))
                        .rounded(px(10.))
                        .bg(if selected {
                            theme.accent.tint
                        } else {
                            theme.colors.window
                        })
                        .border_1()
                        .border_color(if selected {
                            theme.accent.text
                        } else {
                            theme.colors.hairline
                        })
                        .hover(|style| style.opacity(0.86))
                        .active(|style| style.opacity(0.72))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut settings = cx.theme().settings;
                            settings.accent = accent;
                            this.apply_appearance(settings, cx);
                        }))
                        .child(div().size(px(18.)).flex_none().rounded_full().bg(color.fill))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(1.))
                                .child(
                                    div()
                                        .type_style(ui::text::BODY_MEDIUM)
                                        .child(accent.name()),
                                )
                                .child(
                                    div()
                                        .type_style(ui::text::FOOTNOTE)
                                        .text_color(theme.colors.ink_secondary)
                                        .truncate()
                                        .child(accent.note()),
                                ),
                        )
                        .children(selected.then(|| {
                            ui::icon(Icon::Tick)
                                .size(px(14.))
                                .flex_none()
                                .text_color(theme.accent.text)
                        }))
                })
                .collect::<Vec<_>>();
            rows.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(div().type_style(ui::text::CALLOUT).child("Accent theme"))
                    .child(div().flex().flex_wrap().gap(px(8.)).children(accents))
                    .into_any_element(),
            );
        }

        if query_matches(
            query,
            &[
                "appearance",
                "tint",
                "now playing",
                "cover",
                "colour",
                "color",
                "player",
            ],
        ) {
            let weak = cx.entity().downgrade();
            let toggle = Switch::new("cover-tint", settings.tint_with_cover)
                .aria_label("Tint Now Playing with the cover")
                .aria_description(
                    "The player takes its colour from the book you are listening to.",
                )
                .on_toggle(move |on, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        let mut settings = cx.theme().settings;
                        settings.tint_with_cover = on;
                        this.apply_appearance(settings, cx);
                    });
                });
            rows.push(
                setting_row(
                    "Tint Now Playing with the cover".into(),
                    "The player takes its colour from the book you are listening to.".into(),
                    toggle,
                    &theme,
                )
                .into_any_element(),
            );
        }

        #[cfg(target_os = "macos")]
        if query_matches(
            query,
            &["appearance", "dock", "cover", "progress", "icon", "book"],
        ) {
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
            rows.push(
                setting_row(
                    "Show the book in the Dock".into(),
                    "While a book is loaded, the Dock icon shows its cover and progress.".into(),
                    dock_toggle,
                    &theme,
                )
                .into_any_element(),
            );
        }

        if rows.is_empty() {
            return None;
        }
        let content = stack_rows(rows, theme.colors.hairline);
        Some(settings_section(Icon::PaintBoard, "Appearance", content, cx))
    }

    /// Unified Read along settings: display behaviour, speech recognition
    /// engine, and downloaded Whisper model management.
    fn read_along_settings(
        &self,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        use crate::transcript::Preference;
        let theme = cx.theme().clone();
        let settings = theme.settings;
        let ready = matches!(crate::whisper::status(), Ok(crate::whisper::Status::Ready));
        let apple = crate::transcript::apple_available();
        let mut rows: Vec<gpui_kit::AnyElement> = Vec::new();

        if query_matches(
            query,
            &[
                "read along",
                "word by word",
                "captions",
                "lyrics",
                "transcript",
                "highlight",
                "text",
            ],
        ) {
            let weak = cx.entity().downgrade();
            let word_toggle = Switch::new(
                "read-along-word-by-word",
                settings.read_along_word_by_word,
            )
            .aria_label("Read along word by word")
            .aria_description("Short lines in larger type, each word lit as it is spoken.")
            .on_toggle(move |on, _, cx| {
                let _ = weak.update(cx, |this, cx| this.set_read_along_word_by_word(on, cx));
            });
            rows.push(
                setting_row(
                    "Read along word by word".into(),
                    "Short lines in larger type, each word lit as it is spoken.".into(),
                    word_toggle,
                    &theme,
                )
                .into_any_element(),
            );
        }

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

        if apple
            && query_matches(
                query,
                &[
                    "read along",
                    "speech",
                    "recognition",
                    "engine",
                    "apple",
                    "whisper",
                    "transcript",
                    "model",
                    "automatic",
                    "accurate",
                    "fast",
                ],
            )
        {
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
            rows.push(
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
                    }))
                    .into_any_element(),
            );
        }

        if (ready || self.speech_model_busy)
            && query_matches(
                query,
                &[
                    "read along",
                    "whisper",
                    "speech",
                    "model",
                    "download",
                    "remove",
                    "transcript",
                    "accurate",
                    "fast",
                ],
            )
        {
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
            rows.push(model_row.into_any_element());
        } else if !apple
            && query_matches(
                query,
                &["read along", "whisper", "speech", "model", "transcript"],
            )
        {
            rows.push(
                setting_row(
                    "Speech model".into(),
                    device_copy(
                        "Not downloaded yet. Open Read along while listening to download an on-device Whisper model onto this Mac.",
                    ),
                    div(),
                    &theme,
                )
                .into_any_element(),
            );
        }

        if rows.is_empty() {
            return None;
        }
        let content = stack_rows(rows, theme.colors.hairline);
        Some(settings_section(Icon::Subtitle, "Read along", content, cx))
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
    fn about_settings(
        &self,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let theme = cx.theme().clone();
        let mut rows: Vec<gpui_kit::AnyElement> = Vec::new();

        if query_matches(
            query,
            &[
                "about",
                "version",
                "unabridged",
                "updates",
                "check for updates",
                "what's new",
                "whats new",
                "changelog",
                env!("CARGO_PKG_VERSION"),
            ],
        ) {
            let updates = crate::UPDATES_AVAILABLE.load(std::sync::atomic::Ordering::Relaxed);
            let (caption, action) = if updates {
                self.update_status(cx)
            } else {
                (
                    "This copy was built locally, so it doesn’t update itself.".into(),
                    div().into_any_element(),
                )
            };
            rows.push(
                setting_row(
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
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_whats_new(window, cx)
                                })),
                        )
                        .child(action),
                    &theme,
                )
                .into_any_element(),
            );
        }

        if query_matches(
            query,
            &["about", "feedback", "bug", "idea", "report", "contact", "help"],
        ) {
            rows.push(
                setting_row(
                    "Feedback".into(),
                    "Found a bug or have an idea? Tell the developer here. No account needed."
                        .into(),
                    Button::new("send-feedback")
                        .label("Send Feedback…")
                        .on_click(cx.listener(|this, _, window, cx| this.open_feedback(window, cx))),
                    &theme,
                )
                .into_any_element(),
            );
        }

        if query_matches(
            query,
            &[
                "about",
                "star",
                "github",
                "coffee",
                "buy me a coffee",
                "sponsor",
                "donate",
                "support",
                "open source",
            ],
        ) {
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
            rows.push(
                div()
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
                    .child(links)
                    .into_any_element(),
            );
        }

        if rows.is_empty() {
            return None;
        }
        let content = stack_rows(rows, theme.colors.hairline);
        Some(settings_section(Icon::Settings, "About", content, cx))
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

    fn storage_settings(
        &self,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let Account::Ready(library) = &self.account else {
            return None;
        };
        // Everything here is about Audible downloads.
        if library.is_own_files() {
            return None;
        }
        let theme = cx.theme().clone();
        let directory = backend::books_directory(&library.account_key)?;
        let mut sections: Vec<gpui_kit::AnyElement> = Vec::new();

        if query_matches(
            query,
            &[
                "storage",
                "download",
                "quality",
                "high",
                "standard",
                "audio",
                "bitrate",
                "size",
                "offline",
            ],
        ) {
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
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_download_quality(quality, cx)
                        }))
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
            sections.push(
                setting_row(
                    "Download quality".into(),
                    quality_caption.into(),
                    div().flex().gap(px(8.)).children(qualities),
                    &theme,
                )
                .into_any_element(),
            );
        }

        let books = backend::downloaded_books(&library.account_key);
        let section_matches_downloads = query_matches(
            query,
            &[
                "storage",
                "downloaded",
                "books",
                "disk",
                "space",
                "folder",
                "finder",
                "remove",
                "clear",
                "offline",
            ],
        );
        let matching_books: Vec<_> = books
            .iter()
            .filter_map(|book| {
                let title = library
                    .items
                    .iter()
                    .find(|item| item.asin == book.asin)
                    .and_then(|item| item.product.title.clone())
                    .unwrap_or_else(|| book.asin.to_string());
                if section_matches_downloads || query_matches(query, &[&title]) {
                    Some((book, title))
                } else {
                    None
                }
            })
            .collect();

        if section_matches_downloads || !matching_books.is_empty() {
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
            let rows = matching_books.into_iter().map(|(book, title)| {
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

            let mut block = div().flex().flex_col().gap(px(12.)).child(downloads_row);
            if !books.is_empty() {
                block = block.child(div().flex().flex_col().gap(px(2.)).children(rows));
            }
            sections.push(block.into_any_element());
        }

        if sections.is_empty() {
            return None;
        }
        let content = stack_rows(sections, theme.colors.hairline);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_matches_is_case_insensitive_and_multi_token() {
        let hay = &["Read along", "Whisper speech model", "Most accurate"];
        assert!(query_matches("", hay));
        assert!(query_matches("   ", hay));
        assert!(query_matches("whisper", hay));
        assert!(query_matches("WHISPER accurate", hay));
        assert!(query_matches("read model", hay));
        assert!(!query_matches("whisper discord", hay));
    }

    #[test]
    fn settings_tabs_have_unique_ids_and_labels() {
        let mut ids = std::collections::HashSet::new();
        let mut labels = std::collections::HashSet::new();
        for tab in SettingsTab::ALL {
            assert!(ids.insert(tab.id()));
            assert!(labels.insert(tab.label()));
        }
        assert_eq!(SettingsTab::default(), SettingsTab::Appearance);
    }

    #[test]
    fn active_index_for_scroll_follows_top_section_and_bottom_clamp() {
        assert_eq!(active_index_for_scroll(&[24., 400., 760., 1020.], false), 0);
        assert_eq!(active_index_for_scroll(&[-360., 16., 376., 636.], false), 1);
        assert_eq!(active_index_for_scroll(&[-720., -344., 16., 276.], false), 2);
        // Short final section still activates when scrolled to the bottom.
        assert_eq!(active_index_for_scroll(&[-720., -344., 16., 276.], true), 3);
    }
}
