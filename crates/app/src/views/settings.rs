//! Settings: structured by category (Appearance, Playback, Read along, Discord, Reading
//! log, Account, Sync, Storage, About) with live keyword search from the toolbar (`⌘F` / `Ctrl+F`).
use super::*;
use crate::sync::Connection;
use gpui_kit::{Role, Toggled};
use ui::components::{
    AccessibleControlExt as _, NavDirection, Switch, nav_handles, window_focus_ring,
};

/// Top-level category tabs inside Settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SettingsTab {
    #[default]
    Appearance,
    Playback,
    ReadAlong,
    Discord,
    ReadingLog,
    Account,
    Sync,
    Storage,
    About,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 9] = [
        SettingsTab::Appearance,
        SettingsTab::Playback,
        SettingsTab::ReadAlong,
        SettingsTab::Discord,
        SettingsTab::ReadingLog,
        SettingsTab::Account,
        SettingsTab::Sync,
        SettingsTab::Storage,
        SettingsTab::About,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            SettingsTab::Appearance => "Appearance",
            SettingsTab::Playback => "Playback",
            SettingsTab::ReadAlong => "Read along",
            SettingsTab::Discord => "Discord",
            SettingsTab::ReadingLog => "Reading log",
            SettingsTab::Account => "Account",
            SettingsTab::Sync => "Sync",
            SettingsTab::Storage => "Storage",
            SettingsTab::About => "About",
        }
    }

    pub const fn icon(self) -> Icon {
        match self {
            SettingsTab::Appearance => Icon::PaintBoard,
            SettingsTab::Playback => Icon::Headphones,
            SettingsTab::ReadAlong => Icon::Subtitle,
            SettingsTab::Discord => Icon::Discord,
            SettingsTab::ReadingLog => Icon::Bookmark,
            SettingsTab::Account => Icon::UserCircle,
            SettingsTab::Sync => Icon::Refresh,
            SettingsTab::Storage => Icon::HardDrive,
            SettingsTab::About => Icon::Settings,
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            SettingsTab::Appearance => "settings-tab-appearance",
            SettingsTab::Playback => "settings-tab-playback",
            SettingsTab::ReadAlong => "settings-tab-read-along",
            SettingsTab::Discord => "settings-tab-discord",
            SettingsTab::ReadingLog => "settings-tab-reading-log",
            SettingsTab::Account => "settings-tab-account",
            SettingsTab::Sync => "settings-tab-sync",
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
pub(super) fn stack_rows(
    rows: Vec<gpui_kit::AnyElement>,
    hairline: gpui_kit::Hsla,
) -> gpui_kit::Div {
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
        ui::Theme::apply_settings(settings.clone(), cx);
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

    /// Opens Settings and jumps directly to the Read along section.
    pub(crate) fn open_read_along_font_settings(&mut self, cx: &mut Context<Self>) {
        let target_index = self
            .available_settings_tabs()
            .iter()
            .position(|tab| *tab == SettingsTab::ReadAlong)
            .unwrap_or(1);
        self.page = Page::Settings;
        self.settings_tab = SettingsTab::ReadAlong;
        self.settings_tab_pinned = true;
        self.settings_scroll.scroll_to_top_of_item(target_index);
        let main_window = self.main_window;
        let settings_search = self.settings_search.clone();
        cx.spawn(async move |this, cx| {
            // Clear any active Settings filter and scroll once the Settings
            // view has mounted and laid out its sections.
            if let Some(handle) = main_window {
                let _ = handle.update(cx, |_, window, cx| {
                    settings_search.update(cx, |input, cx| {
                        if !input.value().is_empty() {
                            input.set_value("", window, cx);
                        }
                    });
                });
            }
            cx.background_executor()
                .timer(std::time::Duration::from_millis(40))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.settings_tab = SettingsTab::ReadAlong;
                this.settings_tab_pinned = true;
                this.settings_scroll.scroll_to_top_of_item(target_index);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn register_and_select_imported_fonts(
        &mut self,
        imported: Vec<(fonts::CustomFont, Vec<u8>)>,
        cx: &mut Context<Self>,
    ) {
        let payloads: Vec<std::borrow::Cow<'static, [u8]>> = imported
            .iter()
            .map(|(_, bytes)| std::borrow::Cow::Owned(bytes.clone()))
            .collect();
        if !payloads.is_empty() {
            let _ = cx.text_system().add_fonts(payloads);
        }
        self.custom_fonts = fonts::load_manifest();
        self.system_fonts = fonts::system_font_names(cx, &self.custom_fonts);
        if let Some((first, _)) = imported.first() {
            let notice = if imported.len() == 1 {
                format!("Added {} for offline reading.", first.label)
            } else {
                format!(
                    "Added {} fonts ({} selected) for offline reading.",
                    imported.len(),
                    first.label
                )
            };
            self.font_import_notice = Some((false, notice));
            self.set_read_along_font(gpui_kit::SharedString::from(first.family.clone()), cx);
        }
        cx.notify();
    }

    /// Downloads a Google Font (by name or link) or direct `.ttf`/`.otf` URL,
    /// saves it for offline use, registers it with GPUI, and selects it.
    pub(crate) fn import_font_from_input(&mut self, cx: &mut Context<Self>) {
        if self.font_import_busy {
            return;
        }
        let raw = self.font_import_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            self.font_import_notice = Some((
                true,
                "Enter a Google Font name, Google Fonts link, or .ttf/.otf URL.".into(),
            ));
            cx.notify();
            return;
        }
        self.font_import_busy = true;
        self.font_import_notice = None;
        let main_window = self.main_window;
        let input = self.font_import_input.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { fonts::download_from_input(&raw) })
                .await;
            let succeeded = result.is_ok();
            let _ = this.update(cx, |this, cx| {
                this.font_import_busy = false;
                match result {
                    Ok(imported) => this.register_and_select_imported_fonts(imported, cx),
                    Err(error) => {
                        this.font_import_notice = Some((true, error.to_string()));
                        cx.notify();
                    }
                }
            });
            if succeeded && let Some(handle) = main_window {
                let _ = handle.update(cx, |_, window, cx| {
                    input.update(cx, |field, cx| field.set_value("", window, cx));
                });
            }
        })
        .detach();
    }

    /// Opens the OS file picker to import local `.ttf` / `.otf` files (and
    /// folders on macOS, where one dialog can select both).
    pub(crate) fn choose_local_font_files(&mut self, cx: &mut Context<Self>) {
        if self.font_import_busy {
            return;
        }
        let paths = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: cfg!(target_os = "macos"),
            multiple: true,
            prompt: Some("Add".into()),
        });
        cx.spawn(async move |this, cx| {
            let chosen = match paths.await {
                Ok(Ok(Some(chosen))) => chosen,
                Ok(Err(error)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.font_import_notice =
                            Some((true, format!("Couldn’t choose files: {error}")));
                        cx.notify();
                    });
                    return;
                }
                _ => return,
            };
            if chosen.is_empty() {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                this.font_import_busy = true;
                this.font_import_notice = None;
                cx.notify();
            });
            let result = cx
                .background_spawn(async move { fonts::import_local_paths(&chosen) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.font_import_busy = false;
                match result {
                    Ok(imported) => this.register_and_select_imported_fonts(imported, cx),
                    Err(error) => {
                        this.font_import_notice = Some((true, error.to_string()));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// Deletes a saved custom font; falls back to Literata if it was active.
    pub(crate) fn remove_custom_font(&mut self, family: String, cx: &mut Context<Self>) {
        if let Err(error) = fonts::remove_custom_font(&family) {
            self.font_import_notice = Some((true, format!("Could not remove font: {error}")));
            cx.notify();
            return;
        }
        self.custom_fonts = fonts::load_manifest();
        fonts::remove_recent_font(&mut self.recent_fonts, &family);
        let recent_snapshot = self.recent_fonts.clone();
        cx.background_spawn(async move {
            fonts::save_recent_fonts(&recent_snapshot);
        })
        .detach();
        self.system_fonts = fonts::system_font_names(cx, &self.custom_fonts);
        if cx
            .theme()
            .settings
            .read_along_font
            .eq_ignore_ascii_case(&family)
        {
            self.set_read_along_font(
                gpui_kit::SharedString::new_static(ui::typography::family::BOOK),
                cx,
            );
        }
        self.font_import_notice = Some((false, format!("Removed {family}.")));
        cx.notify();
    }

    pub(crate) fn available_settings_tabs(&self) -> Vec<SettingsTab> {
        let has_account = matches!(self.account, Account::Ready(_));
        let has_storage = matches!(&self.account, Account::Ready(lib) if !lib.is_own_files() || self.abs_connection.is_some());
        SettingsTab::ALL
            .into_iter()
            .filter(|tab| match tab {
                SettingsTab::Account => has_account,
                SettingsTab::Sync => !self.sync_connections().is_empty(),
                SettingsTab::Storage => has_storage,
                SettingsTab::ReadingLog => self.reading_log.is_some(),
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
            if let Some(el) = self.playback_settings(&query, cx) {
                matches.push(el);
            }
            if let Some(el) = self.read_along_settings(&query, window, cx) {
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
                    "reading log",
                    "book tracker",
                    "hardcover",
                    "literal",
                    "neodb",
                    "bookorbit",
                    "goodreads",
                    "storygraph",
                    "progress",
                    "connect",
                    "sync",
                    "import",
                    "export",
                ],
            ) && let Some(el) = self.reading_log_settings(cx)
            {
                matches.push(el);
            }
            if query_matches(
                &query,
                &[
                    "account",
                    "audible",
                    "audiobookshelf",
                    "abs",
                    "server",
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
            if query_matches(
                &query,
                &[
                    "sync",
                    "audible",
                    "audiobookshelf",
                    "abs",
                    "progress",
                    "place",
                    "position",
                    "finished",
                    "bookmarks",
                    "statistics",
                    "stats",
                    "devices",
                    "family",
                    "share",
                ],
            ) && let Some(el) = self.sync_settings(cx)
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
                                "Try searching for theme, accent, font, read along, whisper, discord, storage, or updates.",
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
                SettingsTab::Playback => self.playback_settings("", cx),
                SettingsTab::ReadAlong => self.read_along_settings("", window, cx),
                SettingsTab::Discord => Some(self.discord_settings(cx)),
                SettingsTab::ReadingLog => self.reading_log_settings(cx),
                SettingsTab::Account => self.account_settings(cx),
                SettingsTab::Sync => self.sync_settings(cx),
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
                        .map(|item| ui::scale::design(item.origin.y + offset_y - viewport.origin.y))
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
                    .child(ui::icon(tab.icon()).size(px(14.)).text_color(if selected {
                        theme.accent.text
                    } else {
                        theme.colors.ink_secondary
                    }))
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
        let settings = theme.settings.clone();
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
                            let mut settings = cx.theme().settings.clone();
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

        if query_matches(
            query,
            &[
                "appearance",
                "interface",
                "size",
                "zoom",
                "scale",
                "larger",
                "smaller",
                "bigger",
                "text",
            ],
        ) {
            let zoom = ui::scale::scale();
            let ring = window_focus_ring(cx);
            let step =
                |id: &'static str, label: &'static str, icon: Icon, steps: i8, limit: f32| {
                    let disabled = zoom == limit;
                    div()
                        .id(id)
                        .size(px(ui::metrics::size::BUTTON))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(ui::metrics::radius::BUTTON))
                        .accessible_control(Role::Button, label, ring, None, None)
                        .child(ui::icon(icon).size(px(12.)).text_color(if disabled {
                            theme.colors.ink_secondary.opacity(0.4)
                        } else {
                            theme.colors.ink
                        }))
                        .when(!disabled, |el| {
                            el.cursor_pointer()
                                .hover(|style| style.bg(theme.colors.fill))
                                .active(|style| style.opacity(0.72))
                                .on_click(move |_, _, cx| crate::zoom_app(steps, cx))
                        })
                };
            let stepper = div()
                .flex()
                .items_center()
                .rounded(px(ui::metrics::radius::BUTTON))
                .border_1()
                .border_color(theme.colors.border)
                .child(step(
                    "interface-smaller",
                    "Smaller interface",
                    Icon::Minus,
                    -1,
                    ui::scale::MIN,
                ))
                .child(
                    div()
                        .w(px(46.))
                        .text_center()
                        .type_style(ui::text::BODY_MEDIUM.tabular())
                        .child(format!("{:.0}%", zoom * 100.)),
                )
                .child(step(
                    "interface-larger",
                    "Larger interface",
                    Icon::Plus,
                    1,
                    ui::scale::MAX,
                ));
            let reset = (zoom != 1.).then(|| {
                IconButton::new("interface-reset", Icon::Reset, 14.)
                    .hit_area(30.)
                    .color(theme.colors.ink_secondary)
                    .hover_fill(theme.colors.fill)
                    .tooltip("Back to 100%")
                    .on_click(|_, _, cx| crate::zoom_app(0, cx))
            });
            rows.push(
                setting_row(
                    "Interface size".into(),
                    if cfg!(target_os = "macos") {
                        "Make everything in the app larger or smaller. ⌘+ and ⌘− work too."
                    } else {
                        "Make everything in the app larger or smaller. Ctrl and + or − work too."
                    }
                    .into(),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .children(reset)
                        .child(stepper),
                    &theme,
                )
                .into_any_element(),
            );
        }

        #[cfg(target_os = "macos")]
        if query_matches(
            query,
            &[
                "appearance",
                "app icon",
                "dock icon",
                "light",
                "dark",
                "automatic",
            ],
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
                            let mut settings = cx.theme().settings.clone();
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
                            theme.colors.surface_raised
                        })
                        .border_1()
                        .border_color(if selected {
                            theme.accent.text
                        } else {
                            theme.colors.border
                        })
                        .hover(|style| style.opacity(0.86))
                        .active(|style| style.opacity(0.72))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut settings = cx.theme().settings.clone();
                            settings.accent = accent;
                            this.apply_appearance(settings, cx);
                        }))
                        .child(
                            div()
                                .size(px(18.))
                                .flex_none()
                                .rounded_full()
                                .bg(color.fill),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(1.))
                                .child(div().type_style(ui::text::BODY_MEDIUM).child(accent.name()))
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
                .aria_description("The player takes its colour from the book you are listening to.")
                .on_toggle(move |on, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        let mut settings = cx.theme().settings.clone();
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
        Some(settings_section(
            Icon::PaintBoard,
            "Appearance",
            content,
            cx,
        ))
    }

    /// What next and previous on headphones and keyboards do.
    fn playback_settings(
        &self,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if !query_matches(
            query,
            &[
                "playback",
                "headphones",
                "earbuds",
                "bluetooth",
                "media keys",
                "next and previous buttons",
                "skip 30 seconds",
                "change chapter",
            ],
        ) {
            return None;
        }
        let theme = cx.theme().clone();
        let choices = backend::TrackButtons::ALL.into_iter().map(|choice| {
            let selected = self.prefs.track_buttons == choice;
            Button::new(format!("track-buttons-{}", choice.label()))
                .label(choice.label())
                .aria_label(format!("Next and previous buttons, {}", choice.label()))
                .toggled(selected)
                .variant(if selected {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.prefs.track_buttons = choice;
                    this.save_prefs(cx);
                    cx.notify();
                }))
        });
        let row = setting_row(
            "Next and previous buttons".into(),
            if cfg!(target_os = "macos") {
                "On headphones and on your keyboard."
            } else if cfg!(target_os = "windows") {
                "On headphones, on your keyboard and in the Windows media controls."
            } else {
                "On headphones, on your keyboard and in your desktop’s media controls."
            }
            .into(),
            div().flex().gap(px(8.)).children(choices),
            &theme,
        );
        Some(settings_section(Icon::Headphones, "Playback", row, cx))
    }

    /// Unified Read along settings: display behaviour, speech recognition
    /// engine, and downloaded Whisper model management.
    fn read_along_settings(
        &self,
        query: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        use crate::transcript::Preference;
        let theme = cx.theme().clone();
        let settings = theme.settings.clone();
        let ready = matches!(crate::whisper::status(), Ok(crate::whisper::Status::Ready));
        let apple = crate::transcript::apple_available();
        let mut rows: Vec<gpui_kit::AnyElement> = Vec::new();

        if query_matches(
            query,
            &[
                "read along",
                "font",
                "fonts",
                "typeface",
                "typography",
                "serif",
                "sans",
                "literata",
                "source serif",
                "newsreader",
                "source sans",
                "atkinson",
                "hyperlegible",
                "lexend",
                "dyslexia",
                "google fonts",
                "system font",
                "custom font",
                "ttf",
                "otf",
                "text",
                "size",
                "captions",
                "lyrics",
            ],
        ) {
            let ring = window_focus_ring(cx);
            let active_font = settings.read_along_font_family();
            let active_label = ui::typography::read_along_font_label(active_font.as_ref());
            let cover_palette = self
                .player
                .as_ref()
                .and_then(|active| self.palettes.get(&active.asin).copied());
            let preview_palette = theme.book_palette(cover_palette);
            let at_min = settings.with_read_along_step(-1) == settings;
            let at_max = settings.with_read_along_step(1) == settings;

            let size_step_btn = |id: &'static str, icon: Icon, delta: i8, disabled: bool| {
                let label = if delta < 0 {
                    "Smaller read along text"
                } else {
                    "Larger read along text"
                };
                div()
                    .id(id)
                    .size(px(26.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(preview_palette.on_field_track)
                    .accessible_control(Role::Button, label, preview_palette.on_field, None, None)
                    .child(ui::icon(icon).size(px(12.)).text_color(if disabled {
                        preview_palette.on_field_muted.opacity(0.4)
                    } else {
                        preview_palette.on_field
                    }))
                    .when(!disabled, |el| {
                        el.cursor_pointer()
                            .hover(|style| style.bg(preview_palette.on_field_track))
                            .active(|style| style.opacity(0.72))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.step_read_along_size(delta, cx);
                            }))
                    })
            };

            let preview_strip = div()
                .rounded(px(12.))
                .bg(preview_palette.field)
                .border_1()
                .border_color(preview_palette.on_field_track)
                .px(px(18.))
                .py(px(15.))
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(super::font_picker::read_along_preview(
                    [
                        "The night was quiet along the ridge,".into(),
                        "and every lantern along the harbor burned steady.".into(),
                        "Somewhere below, a bell struck the half hour.".into(),
                    ],
                    active_font.clone(),
                    settings.read_along_scale(),
                    144.,
                    &preview_palette,
                ))
                .child(
                    div()
                        .mt(px(8.))
                        .pt(px(10.))
                        .border_t_1()
                        .border_color(preview_palette.on_field_track)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .child(
                            div()
                                .type_style(ui::text::FOOTNOTE)
                                .text_color(preview_palette.on_field_muted)
                                .child(format!("Preview · {active_label}")),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .type_style(ui::text::FOOTNOTE)
                                        .text_color(preview_palette.on_field_muted)
                                        .child("Size"),
                                )
                                .child(size_step_btn(
                                    "settings-font-smaller",
                                    Icon::Minus,
                                    -1,
                                    at_min,
                                ))
                                .child(size_step_btn(
                                    "settings-font-larger",
                                    Icon::Plus,
                                    1,
                                    at_max,
                                )),
                        ),
                );

            // 2×3 curated offline reading fonts
            let curated_cards = ui::typography::CURATED_READ_ALONG_FONTS
                .into_iter()
                .map(|font| {
                    let selected = active_font.eq_ignore_ascii_case(font.family);
                    let fam = gpui_kit::SharedString::new_static(font.family);
                    let aria = format!("{}, {}", font.label, font.note);
                    div()
                        .id(format!("read-along-font-{}", font.family))
                        .accessible_control(Role::RadioButton, aria, ring, None, None)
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
                        .py(px(10.))
                        .min_w(px(192.))
                        .flex_1()
                        .rounded(px(10.))
                        .bg(if selected {
                            theme.accent.tint
                        } else {
                            theme.colors.surface_raised
                        })
                        .border_1()
                        .border_color(if selected {
                            theme.accent.text
                        } else {
                            theme.colors.border
                        })
                        .hover(|style| style.opacity(0.86))
                        .active(|style| style.opacity(0.72))
                        .on_click(cx.listener({
                            let fam = fam.clone();
                            move |this, _, _, cx| {
                                this.set_read_along_font(fam.clone(), cx);
                            }
                        }))
                        .child(
                            div()
                                .w(px(28.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .font_family(fam.clone())
                                .text_size(px(17.))
                                .text_color(if selected {
                                    theme.accent.text
                                } else {
                                    theme.colors.ink
                                })
                                .child("Aa"),
                        )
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
                                        .font_family(fam)
                                        .truncate()
                                        .child(font.label),
                                )
                                .child(
                                    div()
                                        .type_style(ui::text::FOOTNOTE)
                                        .text_color(theme.colors.ink_secondary)
                                        .truncate()
                                        .child(font.note),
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

            // Added / imported fonts (Google Fonts, direct URLs, local files)
            let custom_chips = self
                .custom_fonts
                .iter()
                .enumerate()
                .map(|(index, custom)| {
                    let selected = active_font.eq_ignore_ascii_case(&custom.family);
                    let fam = gpui_kit::SharedString::from(custom.family.clone());
                    let remove_family = custom.family.clone();
                    div()
                        .flex()
                        .items_center()
                        .rounded(px(10.))
                        .bg(if selected {
                            theme.accent.tint
                        } else {
                            theme.colors.surface_raised
                        })
                        .border_1()
                        .border_color(if selected {
                            theme.accent.text
                        } else {
                            theme.colors.border
                        })
                        .child(
                            div()
                                .id(("read-along-custom-font", index))
                                .accessible_control(
                                    Role::RadioButton,
                                    format!("{}, {}", custom.label, custom.source.label()),
                                    ring,
                                    None,
                                    None,
                                )
                                .aria_selected(selected)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .pl(px(11.))
                                .pr(px(8.))
                                .py(px(7.))
                                .hover(|style| style.opacity(0.84))
                                .on_click(cx.listener({
                                    let fam = fam.clone();
                                    move |this, _, _, cx| {
                                        this.set_read_along_font(fam.clone(), cx);
                                    }
                                }))
                                .child(
                                    div()
                                        .type_style(ui::text::BODY_MEDIUM)
                                        .font_family(fam)
                                        .child(custom.label.clone()),
                                )
                                .child(
                                    div()
                                        .type_style(ui::text::FOOTNOTE)
                                        .text_color(theme.colors.ink_secondary)
                                        .child(custom.source.label()),
                                )
                                .children(selected.then(|| {
                                    ui::icon(Icon::Tick)
                                        .size(px(13.))
                                        .text_color(theme.accent.text)
                                })),
                        )
                        .child(
                            IconButton::new(("read-along-remove-font", index), Icon::Cancel, 12.)
                                .hit_area(28.)
                                .color(theme.colors.ink_secondary)
                                .hover_fill(theme.colors.fill)
                                .tooltip(format!("Remove {}", custom.label))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.remove_custom_font(remove_family.clone(), cx);
                                })),
                        )
                })
                .collect::<Vec<_>>();

            let mut download_btn = Button::new("settings-font-download")
                .label(if self.font_import_busy {
                    "Adding…"
                } else {
                    "Add font"
                })
                .variant(ButtonVariant::Primary);
            if !self.font_import_busy {
                download_btn = download_btn.on_click(cx.listener(|this, _, _, cx| {
                    this.import_font_from_input(cx);
                }));
            }
            let mut file_btn = Button::new("settings-font-from-file")
                .label("From file…")
                .icon(Icon::Folder);
            if !self.font_import_busy {
                file_btn = file_btn.on_click(cx.listener(|this, _, _, cx| {
                    this.choose_local_font_files(cx);
                }));
            }

            let add_any_block = div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().type_style(ui::text::BODY_MEDIUM).child("Add any font"))
                        .child(
                            div()
                                .type_style(ui::text::CAPTION)
                                .text_color(theme.colors.ink_secondary)
                                .child(
                                    "Paste a Google Font name, Google Fonts link, direct .ttf/.otf URL, or pick local font files. Saved for offline reading.",
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div().flex_1().min_w_0().child(
                                TextField::new(&self.font_import_input)
                                    .aria_label("Google Font name, Google Fonts link, or font URL"),
                            ),
                        )
                        .child(download_btn)
                        .child(file_btn),
                )
                .children(self.font_import_notice.as_ref().map(|(is_error, msg)| {
                    div()
                        .type_style(ui::text::CAPTION)
                        .text_color(if *is_error {
                            theme.accent.text
                        } else {
                            theme.colors.ink_secondary
                        })
                        .child(msg.clone())
                }))
                .when(!custom_chips.is_empty(), |el| {
                    el.child(div().flex().flex_wrap().gap(px(8.)).children(custom_chips))
                });

            // Installed device fonts (searchable, cross-platform macOS/Windows/Linux)
            let system_filter = self
                .font_system_search
                .read(cx)
                .value()
                .trim()
                .to_lowercase();
            let filtered_system: Vec<&String> = self
                .system_fonts
                .iter()
                .filter(|name| {
                    system_filter.is_empty() || name.to_lowercase().contains(&system_filter)
                })
                .collect();
            let display_cap = if system_filter.is_empty() { 80 } else { 120 };
            let total_matched = filtered_system.len();
            let mut shown_system: Vec<&String> =
                filtered_system.iter().take(display_cap).copied().collect();
            // Always keep the active installed font visible even if past the display cap.
            if let Some(active_entry) = filtered_system
                .iter()
                .find(|name| name.eq_ignore_ascii_case(active_font.as_ref()))
                && !shown_system
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(active_entry))
            {
                shown_system.insert(0, active_entry);
            }

            let system_count_label = if system_filter.is_empty() {
                format!("{} installed", self.system_fonts.len())
            } else {
                format!("{total_matched} matching")
            };

            // One Tab stop for the whole list, at the chosen font; arrows move in it.
            let font_handles = nav_handles("settings-system-fonts", shown_system.len(), window, cx);
            let tab_stop = shown_system
                .iter()
                .position(|name| active_font.eq_ignore_ascii_case(name))
                .unwrap_or(0);
            let system_rows = shown_system
                .into_iter()
                .enumerate()
                .map(|(index, name)| {
                    let selected = active_font.eq_ignore_ascii_case(name);
                    let fam = gpui_kit::SharedString::from(name.clone());
                    let fill = theme.colors.fill;
                    div()
                        .id(("read-along-system-font", index))
                        .accessible_control(Role::RadioButton, name.clone(), ring, None, None)
                        .track_focus(
                            &font_handles[index]
                                .clone()
                                .tab_index(0)
                                .tab_stop(index == tab_stop),
                        )
                        .arrow_nav(font_handles.clone(), index, NavDirection::Vertical, false)
                        .aria_selected(selected)
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.))
                        .px(px(12.))
                        .py(px(7.))
                        .bg(if selected {
                            theme.accent.tint
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .hover(move |style| {
                            if selected {
                                style.opacity(0.9)
                            } else {
                                style.bg(fill)
                            }
                        })
                        .on_click(cx.listener({
                            let fam = fam.clone();
                            move |this, _, _, cx| {
                                this.set_read_along_font(fam.clone(), cx);
                            }
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .type_style(if selected {
                                    ui::text::BODY_MEDIUM
                                } else {
                                    ui::text::BODY
                                })
                                .font_family(fam.clone())
                                .truncate()
                                .child(name.clone()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .font_family(fam)
                                        .text_size(px(14.))
                                        .text_color(theme.colors.ink_secondary)
                                        .child("Aa"),
                                )
                                .children(selected.then(|| {
                                    ui::icon(Icon::Tick)
                                        .size(px(13.))
                                        .text_color(theme.accent.text)
                                })),
                        )
                })
                .collect::<Vec<_>>();

            let system_list_body = if system_rows.is_empty() {
                div()
                    .px(px(12.))
                    .py(px(14.))
                    .type_style(ui::text::CAPTION)
                    .text_color(theme.colors.ink_secondary)
                    .child(if system_filter.is_empty() {
                        device_copy("No additional fonts reported on this Mac.")
                    } else {
                        format!("No installed fonts match “{system_filter}”.")
                    })
                    .into_any_element()
            } else {
                div()
                    .id("settings-system-fonts-scroll")
                    .max_h(px(176.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(system_rows)
                    .when(total_matched > display_cap, |el| {
                        el.child(
                            div()
                                .px(px(12.))
                                .py(px(8.))
                                .border_t_1()
                                .border_color(theme.colors.hairline)
                                .type_style(ui::text::FOOTNOTE)
                                .text_color(theme.colors.ink_secondary)
                                .child(format!(
                                    "Showing {display_cap} of {total_matched} — type above to search all installed fonts."
                                )),
                        )
                    })
                    .into_any_element()
            };

            let system_fonts_block = div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            div()
                                .type_style(ui::text::BODY_MEDIUM)
                                .child(device_copy("Installed on this Mac")),
                        )
                        .child(
                            div()
                                .type_style(ui::text::FOOTNOTE)
                                .text_color(theme.colors.ink_secondary)
                                .child(system_count_label),
                        ),
                )
                .child(
                    TextField::new(&self.font_system_search)
                        .aria_label(device_copy("Filter fonts installed on this Mac")),
                )
                .child(
                    div()
                        .rounded(px(10.))
                        .bg(theme.colors.surface_raised)
                        .border_1()
                        .border_color(theme.colors.border)
                        .overflow_hidden()
                        .child(system_list_body),
                );

            rows.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(div().type_style(ui::text::CALLOUT).child("Font"))
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(theme.colors.ink_secondary)
                                    .child("Choose a reading typeface for Read along in Now Playing and the mini player."),
                            ),
                    )
                    .child(preview_strip)
                    .child(div().flex().flex_wrap().gap(px(8.)).children(curated_cards))
                    .child(system_fonts_block)
                    .child(add_any_block)
                    .into_any_element(),
            );
        }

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
            let word_toggle =
                Switch::new("read-along-word-by-word", settings.read_along_word_by_word)
                    .aria_label("Read along word by word")
                    .aria_description("Short lines in larger type, each word lit as it is spoken.")
                    .on_toggle(move |on, _, cx| {
                        let _ =
                            weak.update(cx, |this, cx| this.set_read_along_word_by_word(on, cx));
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

        if query_matches(
            query,
            &[
                "read along",
                "names",
                "spelling",
                "accuracy",
                "characters",
                "places",
                "enrichment",
                "metadata",
                "online",
                "offline",
                "wikipedia",
                "transcript",
            ],
        ) {
            let enrichment_mode = crate::enrichment::mode();
            let choices = crate::enrichment::Mode::ALL.into_iter().map(|choice| {
                let selected = enrichment_mode == choice;
                Button::new(match choice {
                    crate::enrichment::Mode::Off => "settings-enrichment-off",
                    crate::enrichment::Mode::Device => "settings-enrichment-device",
                    crate::enrichment::Mode::Online => "settings-enrichment-online",
                })
                .label(choice.label())
                .aria_label(format!("Book names and spelling, {}", choice.label()))
                .toggled(selected)
                .variant(if selected {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_read_along_enrichment(choice, cx);
                    cx.notify();
                }))
            });
            let caption = match enrichment_mode {
                crate::enrichment::Mode::Off => {
                    "Raw speech recognition only. Does not use book details or look up names."
                }
                crate::enrichment::Mode::Device => {
                    "Uses the book’s title, author, chapters and summary on this device. Never goes online."
                }
                crate::enrichment::Mode::Online => {
                    "Uses book details and looks up cast and place names once (~2 KB, cached). Falls back to device details when offline."
                }
            };
            rows.push(
                setting_row(
                    "Book names & spelling".into(),
                    caption.into(),
                    div().flex().flex_wrap().gap(px(8.)).children(choices),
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

        if query_matches(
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
                "language packs",
            ],
        ) {
            let locale = self.read_along.as_ref().map(|read| read.locale);
            let apple_offered = apple
                && (preference == Preference::Apple
                    || locale
                        .filter(|locale| !locale.is_empty())
                        .is_none_or(|locale| {
                            crate::transcript::apple_known(locale) != Some(false)
                        }));
            let engine_button = |preference_choice: Preference, label: &'static str| {
                Button::new(match preference_choice {
                    Preference::Automatic => "settings-engine-automatic",
                    Preference::Apple => "settings-engine-apple",
                    Preference::Whisper => "settings-engine-whisper",
                    Preference::Packs => "settings-engine-packs",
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
            buttons.push(engine_button(Preference::Packs, "Language packs"));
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
                Preference::Automatic if apple => {
                    "Picks for each book. Your Mac’s built-in speech recognition where it’s best, and a small language pack for other languages."
                }
                Preference::Automatic => {
                    "Picks for each book: what this computer already has for its language, or else a small language pack."
                }
                Preference::Apple => {
                    "Your Mac’s built-in speech recognition. Books in languages it doesn’t know use a language pack."
                }
                Preference::Packs => {
                    "A small download for each language that runs on any computer and lights each word as it’s spoken."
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
            let model_row = setting_row("Whisper speech model".into(), caption, action, &theme);
            rows.push(model_row.into_any_element());
        }

        rows.extend(self.language_pack_rows(query, &theme, cx));

        if rows.is_empty() {
            return None;
        }
        let content = stack_rows(rows, theme.colors.hairline);
        Some(settings_section(Icon::Subtitle, "Read along", content, cx))
    }

    /// One closed row for read along's languages. It opens to the packs on
    /// this computer, and from there to every other one.
    fn language_pack_rows(
        &self,
        query: &str,
        theme: &ui::Theme,
        cx: &mut Context<Self>,
    ) -> Vec<gpui_kit::AnyElement> {
        const WORDS: &[&str] = &[
            "read along",
            "language packs",
            "languages",
            "speech",
            "model",
            "download",
            "remove",
            "transcript",
        ];
        // Searching for a language finds its pack, downloaded or not.
        let named = |pack: &speech::Pack| !query.is_empty() && query_matches(query, &pack.names());
        let about = query_matches(query, WORDS);
        let mut packs: Vec<&'static speech::Pack> = speech::PACKS.iter().collect();
        packs.sort_by_key(|pack| crate::packs::title(pack, None));
        let upgrading_from = self.pack_download.as_ref().and_then(|(dl, _)| {
            packs
                .iter()
                .copied()
                .find(|p| crate::packs::installed(p) && crate::packs::upgrade_for(p) == Some(*dl))
        });
        let (here, rest): (Vec<_>, Vec<_>) = packs.into_iter().partition(|pack| {
            crate::packs::installed(pack)
                || (upgrading_from.is_none()
                    && self.pack_download.as_ref().is_some_and(|(p, _)| p == pack))
        });
        let open = about && self.packs_open;
        let adding = open && self.all_packs_shown;
        let pack_row = |pack: &'static speech::Pack| {
            let title = crate::packs::title(pack, None);
            let size = format!("{} MB", pack.megabytes());
            let upgrade = crate::packs::installed(pack)
                .then(|| crate::packs::upgrade_for(pack))
                .flatten();
            let in_place_update = upgrade.is_none() && crate::packs::update_available(pack);
            let update_target = upgrade.or_else(|| in_place_update.then_some(pack));
            let progress = self
                .pack_download
                .as_ref()
                .filter(|(p, _)| *p == pack || update_target == Some(*p));
            let removing = self.pack_removing == Some(pack);
            let caption = match progress {
                _ if removing => "Removing…".into(),
                Some((_, progress)) => {
                    let done = f32::from_bits(progress.load(std::sync::atomic::Ordering::Relaxed));
                    format!("Downloading… {:.0}%", done * 100.)
                }
                None if upgrade.is_some() => {
                    format!("{size} · Newer English pack available (~25% fewer mistakes)")
                }
                None if in_place_update => format!("{size} · Update available"),
                None => size,
            };
            // Packs come one at a time; never allow removing while an in-place update runs.
            let waits = self.pack_download.is_some() && !crate::packs::installed(pack);
            let button = if waits || removing || progress.is_some() {
                div().into_any_element()
            } else if crate::packs::installed(pack) {
                let mut actions = div().flex().items_center().gap(px(8.));
                if let Some(target) = update_target
                    && self.pack_download.is_none()
                {
                    actions = actions.child(
                        Button::new(format!("settings-update-pack-{}", pack.id))
                            .label(format!("Update ({} MB)", target.megabytes()))
                            .variant(ButtonVariant::Primary)
                            .aria_label(format!("Update {title}"))
                            .on_click(cx.listener(move |this, _, _, cx| this.add_pack(target, cx))),
                    );
                }
                actions
                    .child(
                        Button::new(format!("settings-remove-pack-{}", pack.id))
                            .label("Remove")
                            .aria_label(format!("Remove {title}"))
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.remove_pack(pack, cx)),
                            ),
                    )
                    .into_any_element()
            } else {
                Button::new(format!("settings-add-pack-{}", pack.id))
                    .label("Add")
                    .aria_label(format!("Add {title}"))
                    .on_click(cx.listener(move |this, _, _, cx| this.add_pack(pack, cx)))
                    .into_any_element()
            };
            setting_row(title, caption, button, theme).into_any_element()
        };
        let mut rows = Vec::new();
        if about {
            let updates = here
                .iter()
                .filter(|pack| {
                    crate::packs::upgrade_for(pack).is_some()
                        || crate::packs::update_available(pack)
                })
                .count();
            let caption = match &self.pack_download {
                Some((pack, progress)) => {
                    let done = f32::from_bits(progress.load(std::sync::atomic::Ordering::Relaxed));
                    format!(
                        "Adding {}… {:.0}%",
                        crate::packs::title(pack, None),
                        done * 100.
                    )
                }
                None if updates > 0 => format!(
                    "{} · {} {} available",
                    crate::packs::summed(&here),
                    updates,
                    if updates == 1 { "update" } else { "updates" }
                ),
                None => crate::packs::summed(&here),
            };
            let toggle = Button::new("settings-show-languages")
                .label(if open { "Close" } else { "Change" })
                .aria_label(if open {
                    "Close languages"
                } else {
                    "Change languages"
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.packs_open = !open;
                    this.all_packs_shown = false;
                    cx.notify();
                }));
            rows.push(setting_row("Languages".into(), caption, toggle, theme).into_any_element());
        }
        rows.extend(here.into_iter().filter(|p| open || named(p)).map(&pack_row));
        if open {
            let toggle = Button::new("settings-show-language-packs")
                .label(if adding { "Show fewer" } else { "Show all" })
                .aria_label(if adding {
                    "Show fewer languages"
                } else {
                    "Show all languages to add"
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.all_packs_shown = !adding;
                    cx.notify();
                }));
            rows.push(
                setting_row(
                    "Add a language".into(),
                    device_copy(
                        "Read along offers the right one when you open a book. Add one here to have it ready on this Mac.",
                    ),
                    toggle,
                    theme,
                )
                .into_any_element(),
            );
        }
        rows.extend(
            rest.into_iter()
                .filter(|p| adding || named(p))
                .map(&pack_row),
        );
        rows
    }

    /// Downloads a language pack from Settings, one at a time.
    fn add_pack(&mut self, pack: &'static speech::Pack, cx: &mut Context<Self>) {
        if self.pack_download.is_some() {
            return;
        }
        let progress = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        self.pack_download = Some((pack, progress.clone()));
        cx.notify();
        // Redraws the percentage while the download runs.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(300))
                    .await;
                let busy = this.update(cx, |this, cx| {
                    cx.notify();
                    this.pack_download.is_some()
                });
                if !busy.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    crate::packs::download(pack, |fraction| {
                        progress.store(fraction.to_bits(), std::sync::atomic::Ordering::Relaxed)
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.pack_download = None;
                match result {
                    Ok(()) => {
                        if let Account::Ready(library) = &this.account {
                            let locales: Vec<String> = library
                                .items
                                .iter()
                                .filter_map(|item| item.product.language.as_deref())
                                .filter_map(|lang| {
                                    crate::transcript::locale_for(Some(lang), &library.marketplace)
                                        .ok()
                                        .map(str::to_owned)
                                })
                                .collect();
                            cx.spawn(async move |this, cx| {
                                cx.background_spawn(async move {
                                    crate::packs::retire_superseded(pack, &locales);
                                })
                                .await;
                                let _ = this.update(cx, |_, cx| cx.notify());
                            })
                            .detach();
                        }
                        this.pack_changed(pack, cx);
                    }
                    Err(error) => this.download_notice = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn remove_pack(&mut self, pack: &'static speech::Pack, cx: &mut Context<Self>) {
        if self.pack_removing.is_some() {
            return;
        }
        self.pack_removing = Some(pack);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { crate::packs::remove(pack) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.pack_removing = None;
                if let Err(error) = result {
                    this.download_notice = Some(error.to_string());
                }
                // Also when it's still there, as reading with it has stopped.
                this.pack_changed(pack, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Reads the open chapter again if the pack is for its language.
    fn pack_changed(&mut self, pack: &speech::Pack, cx: &mut Context<Self>) {
        let reads = |read: &crate::ReadAlong| pack.code(read.locale).is_some();
        if self.read_along.as_ref().is_some_and(reads) {
            self.retry_read_along(cx);
        }
    }

    /// Switches read along to Whisper with `model`, downloading it first if
    /// it isn't on this Mac.
    fn use_whisper_model(&mut self, model: crate::whisper::Model, cx: &mut Context<Self>) {
        self.outdate_speech_download();
        let switched = self.set_read_along_engine(crate::transcript::Preference::Whisper, cx);
        if crate::whisper::selected() != model || !crate::whisper::installed(model) {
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
        let audible_row = if library.is_own_files() {
            setting_row(
                "Audible".into(),
                "Not connected. Connect to add your Audible library; your other books stay.".into(),
                Button::new("settings-connect-audible")
                    .label("Connect Audible…")
                    .on_click(cx.listener(|this, _, _, cx| this.connect_audible(cx))),
                &theme,
            )
            .into_any_element()
        } else {
            let status = if library.offline {
                device_copy("Offline. Showing the library saved on this Mac.")
            } else if self.prefs.sync.audible {
                "Connected. Progress syncs with your other devices.".into()
            } else {
                device_copy("Connected. Progress stays on this Mac.")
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
                status
            };
            setting_row(format!("Audible {marketplace}"), caption, actions, &theme)
                .into_any_element()
        };

        let abs_row = if let Some(conn) = &self.abs_connection {
            let caption = if self.confirm_abs_sign_out {
                format!(
                    "Sign out of {}? Your Audiobookshelf books leave this app. Audible and local books stay.",
                    conn.host
                )
            } else if conn.offline {
                format!("Offline · Signed in as {} on {}", conn.username, conn.host)
            } else {
                format!(
                    "Connected · Signed in as {} on {}",
                    conn.username, conn.host
                )
            };
            let actions = div()
                .flex()
                .items_center()
                .gap(px(8.))
                .when(!self.confirm_abs_sign_out, |row| {
                    row.child(
                        Button::new("settings-abs-refresh")
                            .label(if self.refreshing {
                                "Refreshing…"
                            } else {
                                "Refresh"
                            })
                            .icon(Icon::Refresh)
                            .on_click(cx.listener(|this, _, _, cx| this.abs_refresh(cx))),
                    )
                    .child(
                        Button::new("settings-abs-sign-out")
                            .label("Sign out")
                            .icon(Icon::Logout)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_abs_sign_out = true;
                                cx.notify();
                            })),
                    )
                })
                .when(self.confirm_abs_sign_out, |row| {
                    row.child(
                        Button::new("settings-abs-cancel-sign-out")
                            .label("Stay signed in")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_abs_sign_out = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("settings-abs-confirm-sign-out")
                            .label("Sign out")
                            .variant(ButtonVariant::Primary)
                            .on_click(cx.listener(|this, _, _, cx| this.abs_sign_out(cx))),
                    )
                });
            setting_row("Audiobookshelf".into(), caption, actions, &theme).into_any_element()
        } else {
            setting_row(
                "Audiobookshelf".into(),
                "Stream and download books from your own Audiobookshelf server.".into(),
                Button::new("settings-connect-abs")
                    .label("Connect Audiobookshelf…")
                    .on_click(cx.listener(|this, _, window, cx| this.open_abs_connect(window, cx))),
                &theme,
            )
            .into_any_element()
        };

        Some(settings_section(
            Icon::UserCircle,
            "Account",
            stack_rows(vec![audible_row, abs_row], theme.colors.hairline),
            cx,
        ))
    }

    /// The connected libraries that also keep the listener's progress.
    fn sync_connections(&self) -> Vec<Connection> {
        let audible = matches!(&self.account, Account::Ready(library) if !library.is_own_files());
        [
            audible.then_some(Connection::Audible),
            self.abs_connection
                .is_some()
                .then_some(Connection::Audiobookshelf),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Turns one connection's sync on or off. On again, it catches up at once.
    pub(crate) fn set_sync(&mut self, connection: Connection, on: bool, cx: &mut Context<Self>) {
        // What was heard so far goes by the choice it was heard under.
        self.finish_listening_span(None);
        self.prefs.sync.set(connection, on);
        crate::sync::choose(self.prefs.sync);
        self.save_prefs(cx);
        if on {
            match connection {
                Connection::Audible => {
                    self.library_fetched = None;
                    self.refresh_library(cx);
                }
                // On its own, as it can be reached when Audible can't.
                Connection::Audiobookshelf => {
                    crate::abs::restart_listening_time();
                    self.abs_refresh(cx);
                }
            }
        } else {
            // There is no other device to choose between any more.
            self.place_elsewhere
                .take_if(|(asin, _)| Connection::of(asin) == Some(connection));
        }
        cx.notify();
    }

    /// A switch for each connection, all on to begin with.
    fn sync_settings(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let connections = self.sync_connections();
        if connections.is_empty() {
            return None;
        }
        let theme = cx.theme().clone();
        let rows = connections
            .into_iter()
            .map(|connection| {
                let on = self.prefs.sync.is_on(connection);
                let name = connection.name();
                let caption = match (connection, on) {
                    (Connection::Audible, true) => {
                        "Your place, finished books and listening time are shared with your other devices.".to_owned()
                    }
                    (Connection::Audiobookshelf, true) => {
                        "Your place, finished books, bookmarks and listening time are shared with your other devices.".to_owned()
                    }
                    (_, false) => device_copy(&format!(
                        "Off. Listening stays on this Mac, and nothing changes on {name}. You can still stream and download."
                    )),
                };
                let weak = cx.entity().downgrade();
                let switch = Switch::new(
                    match connection {
                        Connection::Audible => "sync-audible",
                        Connection::Audiobookshelf => "sync-audiobookshelf",
                    },
                    on,
                )
                .aria_label(format!("Sync with {name}"))
                .aria_description(caption.clone())
                .on_toggle(move |on, _, cx| {
                    let _ = weak.update(cx, |this, cx| this.set_sync(connection, on, cx));
                });
                setting_row(name.into(), caption, switch, &theme).into_any_element()
            })
            .collect();
        Some(settings_section(
            Icon::Refresh,
            "Sync",
            stack_rows(rows, theme.colors.hairline),
            cx,
        ))
    }

    /// The version, and "Check for Updates…" in release builds.
    fn about_settings(&self, query: &str, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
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
            &[
                "about", "feedback", "bug", "idea", "report", "contact", "help",
            ],
        ) {
            rows.push(
                setting_row(
                    "Feedback".into(),
                    "Found a bug or have an idea? Tell the developer here. No account needed."
                        .into(),
                    Button::new("send-feedback")
                        .label("Send Feedback…")
                        .on_click(
                            cx.listener(|this, _, window, cx| this.open_feedback(window, cx)),
                        ),
                    &theme,
                )
                .into_any_element(),
            );
        }

        if !self.conversations.all.is_empty()
            && query_matches(
                query,
                &["about", "your feedback", "reply", "replies", "developer"],
            )
        {
            let unread = self.conversations.unread();
            let caption = match unread {
                0 => "What you’ve sent, and any replies.".into(),
                1 => "1 new reply".into(),
                count => format!("{count} new replies"),
            };
            let action = div()
                .flex()
                .items_center()
                .gap(px(10.))
                .when(unread > 0, |el| {
                    el.child(div().size(px(8.)).rounded_full().bg(theme.accent.text))
                })
                .child(Button::new("your-feedback").label("View…").on_click(
                    cx.listener(|this, _, window, cx| this.open_conversations(window, cx)),
                ));
            rows.push(
                setting_row("Your feedback".into(), caption, action, &theme).into_any_element(),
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
        if library.is_own_files() && self.abs_connection.is_none() {
            return None;
        }
        let theme = cx.theme().clone();
        let directory = if library.is_own_files() {
            crate::abs::downloads_root().ok()?
        } else {
            backend::books_directory(&library.account_key)?
        };
        let mut sections: Vec<gpui_kit::AnyElement> = Vec::new();

        if !library.is_own_files()
            && query_matches(
                query,
                &[
                    "storage", "download", "quality", "high", "standard", "audio", "bitrate",
                    "size", "offline",
                ],
            )
        {
            let current = self.prefs.download_quality;
            let qualities =
                backend::DownloadQuality::ALL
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
                    .find(&book.asin)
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
                .bg(theme.colors.surface)
                .when(theme.appearance == ui::theme::Appearance::Dark, |card| {
                    card.border_1().border_color(theme.colors.hairline)
                })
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
pub(super) fn setting_row(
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
        assert_eq!(
            active_index_for_scroll(&[-720., -344., 16., 276.], false),
            2
        );
        // Short final section still activates when scrolled to the bottom.
        assert_eq!(active_index_for_scroll(&[-720., -344., 16., 276.], true), 3);
    }
}
