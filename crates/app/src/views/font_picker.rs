//! Command-palette Font Picker modal (`⌘⇧F` / `Ctrl+Shift+F`, right-click on
//! Read along / `Aa`, or "Search & add fonts…" in the `Aa` popover).
//!
//! Lets listeners search curated, imported, and installed device fonts, preview
//! any font live on the right against the current book's palette & transcript
//! lines, and download Google Fonts or direct `.ttf`/`.otf` URLs inline without
//! leaving Now Playing.

use std::collections::HashSet;

use crate::*;
use gpui_kit::{Focusable as _, Role, Toggled, base::FocusTrapElement as _};
use ui::components::{AccessibleControlExt as _, window_focus_ring};

/// One selectable entry in the left column of the Font Picker modal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PaletteItem {
    Font {
        family: String,
        label: String,
        badge: String,
        note: Option<String>,
        removable: bool,
    },
    Download {
        query: String,
        label: String,
        subtitle: String,
    },
}

/// One row with an optional section heading rendered above it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PaletteRow {
    pub heading: Option<String>,
    pub item: PaletteItem,
}

const FONT_PICKER_SHORTCUT: &str = if cfg!(target_os = "macos") {
    "⌘⇧F"
} else {
    "Ctrl+Shift+F"
};

pub(crate) const fn font_picker_shortcut_hint() -> &'static str {
    FONT_PICKER_SHORTCUT
}

/// Three read along lines at the real text size, in a box of fixed `height` so
/// the size buttons under it stay put. The lines either side of the spoken one
/// give way when the text is too large for them.
pub(crate) fn read_along_preview(
    [before, spoken, after]: [String; 3],
    family: gpui_kit::SharedString,
    scale: f32,
    height: f32,
    palette: &ui::theme::BookPalette,
) -> gpui_kit::Div {
    const GAP: f32 = 6.;
    let style = ui::text::BOOK_READ_ALONG.scaled(scale);
    let line_height = style.size * style.leading;
    let neighbours = 4. * line_height + 2. * GAP <= height;
    let room = if neighbours {
        height - 2. * (line_height + GAP)
    } else {
        height
    };
    let spoken_lines = ((room / line_height) as usize).max(1);
    let neighbour = |text: String, opacity: f32| {
        neighbours.then(|| {
            div()
                .flex_none()
                .w_full()
                .min_w_0()
                .truncate()
                .text_color(palette.on_field_muted.opacity(opacity))
                .child(text)
        })
    };
    div()
        .h(px(height))
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(GAP))
        .type_style(style)
        .font_family(family)
        .children(neighbour(before, 0.7))
        .child(
            div()
                .flex_none()
                .w_full()
                .min_w_0()
                .line_clamp(spoken_lines)
                .text_color(palette.on_field)
                .child(spoken),
        )
        .children(neighbour(after, 0.55))
}

/// Builds the ordered, deduplicated command-palette list for `query`.
pub(crate) fn build_palette_rows(
    query: &str,
    active: &str,
    recent: &[String],
    custom: &[fonts::CustomFont],
    system: &[String],
) -> Vec<PaletteRow> {
    let trimmed = query.trim();
    let lower = trimmed.to_lowercase();
    let mut rows = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let describe = |name: &str| -> Option<PaletteItem> {
        if let Some(curated) = ui::typography::CURATED_READ_ALONG_FONTS
            .iter()
            .find(|f| f.family.eq_ignore_ascii_case(name))
        {
            return Some(PaletteItem::Font {
                family: curated.family.to_owned(),
                label: curated.label.to_owned(),
                badge: "Curated".to_owned(),
                note: Some(curated.note.to_owned()),
                removable: false,
            });
        }
        if let Some(entry) = custom.iter().find(|c| c.family.eq_ignore_ascii_case(name)) {
            return Some(PaletteItem::Font {
                family: entry.family.clone(),
                label: entry.label.clone(),
                badge: entry.source.label().to_owned(),
                note: Some(format!("Saved offline · {}", entry.source.label())),
                removable: true,
            });
        }
        if let Some(sys) = system.iter().find(|s| s.eq_ignore_ascii_case(name)) {
            return Some(PaletteItem::Font {
                family: sys.clone(),
                label: sys.clone(),
                badge: "Installed".to_owned(),
                note: Some(device_copy("Installed on this Mac")),
                removable: false,
            });
        }
        None
    };

    if trimmed.is_empty() {
        // 1. Recently used fonts (active first, up to 4)
        let mut recent_heading = Some("Recent".to_owned());
        let mut recent_added = 0usize;
        for name in std::iter::once(active).chain(recent.iter().map(String::as_str)) {
            if recent_added >= 4 {
                break;
            }
            if let Some(item) = describe(name)
                && let PaletteItem::Font { ref family, .. } = item
                && seen.insert(family.to_ascii_lowercase())
            {
                rows.push(PaletteRow {
                    heading: recent_heading.take(),
                    item,
                });
                recent_added += 1;
            }
        }

        // 2. Remaining curated reading fonts
        let mut curated_heading = Some("Curated".to_owned());
        for font in ui::typography::CURATED_READ_ALONG_FONTS {
            if seen.insert(font.family.to_ascii_lowercase()) {
                rows.push(PaletteRow {
                    heading: curated_heading.take(),
                    item: PaletteItem::Font {
                        family: font.family.to_owned(),
                        label: font.label.to_owned(),
                        badge: "Curated".to_owned(),
                        note: Some(font.note.to_owned()),
                        removable: false,
                    },
                });
            }
        }

        // 3. Remaining user-imported fonts
        let mut added_heading = Some("Added".to_owned());
        for entry in custom {
            if seen.insert(entry.family.to_ascii_lowercase()) {
                rows.push(PaletteRow {
                    heading: added_heading.take(),
                    item: PaletteItem::Font {
                        family: entry.family.clone(),
                        label: entry.label.clone(),
                        badge: entry.source.label().to_owned(),
                        note: Some(format!("Saved offline · {}", entry.source.label())),
                        removable: true,
                    },
                });
            }
        }

        // 4. Installed device fonts (capped for smooth scrolling; typing filters all)
        let mut installed_heading = Some(device_copy("Installed on this Mac"));
        for sys in system.iter().take(60) {
            if seen.insert(sys.to_ascii_lowercase()) {
                rows.push(PaletteRow {
                    heading: installed_heading.take(),
                    item: PaletteItem::Font {
                        family: sys.clone(),
                        label: sys.clone(),
                        badge: "Installed".to_owned(),
                        note: Some(device_copy("Installed on this Mac")),
                        removable: false,
                    },
                });
            }
        }
        return rows;
    }

    // Filtered mode: rank exact & prefix matches before substring matches, across
    // curated, custom, and installed fonts.
    let mut matches: Vec<(u8, PaletteItem)> = Vec::new();
    let mut exact_local_match = false;
    let is_url = fonts::is_link(trimmed);

    let mut consider = |item: PaletteItem| {
        if let PaletteItem::Font {
            ref family,
            ref label,
            ref note,
            ..
        } = item
        {
            let f_low = family.to_lowercase();
            let l_low = label.to_lowercase();
            let n_low = note.as_deref().unwrap_or("").to_lowercase();
            let rank = if f_low == lower || l_low == lower {
                exact_local_match = true;
                Some(0)
            } else if f_low.starts_with(&lower) || l_low.starts_with(&lower) {
                Some(1)
            } else if f_low.contains(&lower) || l_low.contains(&lower) || n_low.contains(&lower) {
                Some(2)
            } else {
                None
            };
            if let Some(rank) = rank
                && seen.insert(f_low)
            {
                matches.push((rank, item));
            }
        }
    };

    for font in ui::typography::CURATED_READ_ALONG_FONTS {
        consider(PaletteItem::Font {
            family: font.family.to_owned(),
            label: font.label.to_owned(),
            badge: "Curated".to_owned(),
            note: Some(font.note.to_owned()),
            removable: false,
        });
    }
    for entry in custom {
        consider(PaletteItem::Font {
            family: entry.family.clone(),
            label: entry.label.clone(),
            badge: entry.source.label().to_owned(),
            note: Some(format!("Saved offline · {}", entry.source.label())),
            removable: true,
        });
    }
    for sys in system {
        consider(PaletteItem::Font {
            family: sys.clone(),
            label: sys.clone(),
            badge: "Installed".to_owned(),
            note: Some(device_copy("Installed on this Mac")),
            removable: false,
        });
    }

    matches.sort_by(|(ra, ia), (rb, ib)| {
        ra.cmp(rb).then_with(|| {
            let la = match ia {
                PaletteItem::Font { label, .. } => label.to_lowercase(),
                PaletteItem::Download { label, .. } => label.to_lowercase(),
            };
            let lb = match ib {
                PaletteItem::Font { label, .. } => label.to_lowercase(),
                PaletteItem::Download { label, .. } => label.to_lowercase(),
            };
            la.cmp(&lb)
        })
    });
    matches.truncate(100);

    let download_row = (!exact_local_match).then(|| {
        let (label, subtitle) = match fonts::parse_font_request(trimmed) {
            Ok(fonts::FontRequest::DirectUrl(_)) => (
                "Download font from link".to_owned(),
                "Saves offline for Read along".to_owned(),
            ),
            Ok(fonts::FontRequest::GoogleFamilies(ref fams)) if fams.len() == 1 => (
                format!("Download “{}”", fams[0]),
                "From Google Fonts · saves offline".to_owned(),
            ),
            Ok(fonts::FontRequest::GoogleFamilies(ref fams)) => {
                (format!("Download {} fonts", fams.len()), fams.join(", "))
            }
            Err(err) => (format!("Try downloading “{trimmed}”"), err.to_string()),
        };
        PaletteRow {
            heading: Some("Get from Google Fonts".to_owned()),
            item: PaletteItem::Download {
                query: trimmed.to_owned(),
                label,
                subtitle,
            },
        }
    });

    if is_url && let Some(dl) = download_row {
        rows.push(dl);
        return rows;
    }

    let mut match_heading = Some("Matching fonts".to_owned());
    for (_, item) in matches {
        rows.push(PaletteRow {
            heading: match_heading.take(),
            item,
        });
    }

    if let Some(dl) = download_row {
        rows.push(dl);
    }

    rows
}

impl Shell {
    /// Opens the command-palette Font Picker modal over the current page.
    pub(crate) fn open_font_picker(&mut self, cx: &mut Context<Self>) {
        if self.font_picker_open {
            self.font_picker_needs_focus = true;
            cx.notify();
            return;
        }
        self.font_picker_open = true;
        self.font_picker_needs_focus = true;
        self.font_picker_cursor = 0;
        self.font_import_notice = None;
        if !self.font_picker_input.read(cx).value().is_empty()
            && let Some(handle) = self.main_window
        {
            let input = self.font_picker_input.clone();
            cx.spawn(async move |_, cx| {
                let _ = handle.update(cx, |_, window, cx| {
                    input.update(cx, |field, cx| field.set_value("", window, cx));
                });
            })
            .detach();
        }
        cx.notify();
    }

    /// Closes the command-palette Font Picker modal and restores previous focus.
    pub(crate) fn close_font_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.font_picker_open {
            return;
        }
        self.font_picker_open = false;
        self.font_picker_needs_focus = false;
        if let Some(previous) = self.font_picker_return_focus.take() {
            previous.focus(window, cx);
        }
        cx.notify();
    }

    fn current_font_picker_rows(&self, cx: &gpui_kit::App) -> Vec<PaletteRow> {
        let query = self.font_picker_input.read(cx).value();
        let active = cx.theme().settings.read_along_font_family();
        build_palette_rows(
            query.as_ref(),
            active.as_ref(),
            &self.recent_fonts,
            &self.custom_fonts,
            &self.system_fonts,
        )
    }

    pub(crate) fn move_font_picker_cursor(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.current_font_picker_rows(cx).len();
        if len == 0 {
            self.font_picker_cursor = 0;
            return;
        }
        let next = (self.font_picker_cursor as isize + delta).clamp(0, len as isize - 1) as usize;
        if next != self.font_picker_cursor {
            self.font_picker_cursor = next;
            self.font_picker_scroll.scroll_to_item(next);
            cx.notify();
        }
    }

    pub(crate) fn activate_font_picker_selection(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.current_font_picker_rows(cx);
        let Some(row) = rows.get(self.font_picker_cursor).or_else(|| rows.first()) else {
            return;
        };
        match &row.item {
            PaletteItem::Font { family, .. } => {
                self.set_read_along_font(gpui_kit::SharedString::from(family.clone()), cx);
                self.close_font_picker(window, cx);
            }
            PaletteItem::Download { query, .. } => {
                self.download_font_in_picker(query.clone(), cx);
            }
        }
    }

    /// Downloads a Google Font / direct URL typed directly in the command palette.
    pub(crate) fn download_font_in_picker(&mut self, raw: String, cx: &mut Context<Self>) {
        if self.font_import_busy {
            return;
        }
        let trimmed = raw.trim().to_owned();
        if trimmed.is_empty() {
            return;
        }
        self.font_import_busy = true;
        self.font_import_notice = None;
        let main_window = self.main_window;
        let input = self.font_picker_input.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { fonts::download_from_input(&trimmed) })
                .await;
            let succeeded = result.is_ok();
            let _ = this.update(cx, |this, cx| {
                this.font_import_busy = false;
                match result {
                    Ok(imported) => {
                        this.register_and_select_imported_fonts(imported, cx);
                        this.font_picker_cursor = 0;
                    }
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

    /// Pulls 3 live transcript lines around the current playback position for
    /// the preview pane, or returns sample book lines if no transcript is ready.
    fn font_preview_lines(&self) -> (String, String, String, bool) {
        if let Some(read) = &self.read_along
            && let Ok(job) = read.job.lock()
            && job.lines.len() >= 3
        {
            let mid = self
                .read_along_follow
                .followed
                .unwrap_or(1)
                .clamp(1, job.lines.len() - 2);
            return (
                job.lines[mid - 1].text.clone(),
                job.lines[mid].text.clone(),
                job.lines[mid + 1].text.clone(),
                true,
            );
        }
        (
            "The night was quiet along the ridge,".to_owned(),
            "and every lantern along the harbor burned steady.".to_owned(),
            "Somewhere below, a bell struck the half hour.".to_owned(),
            false,
        )
    }

    /// Floating command-palette Font Picker modal with split list & live preview.
    pub(crate) fn font_picker_sheet(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let sheet_focus = window
            .use_keyed_state("font-picker-sheet-focus", cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        if !self.font_picker_open {
            return None;
        }
        if self.font_picker_needs_focus {
            self.font_picker_needs_focus = false;
            if self.font_picker_return_focus.is_none() {
                self.font_picker_return_focus = window.focused(cx);
            }
            self.font_picker_cursor = 0;
            self.font_picker_input.focus_handle(cx).focus(window, cx);
        }

        let theme = cx.theme().clone();
        let colors = theme.colors;
        let settings = theme.settings.clone();
        let active_font = settings.read_along_font_family();
        let ring = window_focus_ring(cx);
        let rows = self.current_font_picker_rows(cx);
        let cursor = if rows.is_empty() {
            0
        } else {
            self.font_picker_cursor.min(rows.len() - 1)
        };

        let highlighted = rows.get(cursor).map(|row| &row.item);
        let (preview_family, preview_label, preview_note, preview_is_download) = match highlighted {
            Some(PaletteItem::Font {
                family,
                label,
                badge,
                note,
                ..
            }) => (
                gpui_kit::SharedString::from(family.clone()),
                label.clone(),
                note.clone().unwrap_or_else(|| badge.clone()),
                None,
            ),
            Some(PaletteItem::Download {
                query,
                label,
                subtitle,
            }) => (
                active_font.clone(),
                label.clone(),
                subtitle.clone(),
                Some(query.clone()),
            ),
            None => (
                active_font.clone(),
                ui::typography::read_along_font_label(active_font.as_ref()).to_owned(),
                "Current Read along font".to_owned(),
                None,
            ),
        };
        let preview_is_active = preview_is_download.is_none()
            && preview_family.eq_ignore_ascii_case(active_font.as_ref());

        // Left pane: scrollable font & inline-download list
        let left_rows: Vec<gpui_kit::AnyElement> = rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let is_highlighted = index == cursor;
                let heading = row.heading.as_ref().map(|title| {
                    div()
                        .px(px(12.))
                        .pt(px(if index == 0 { 6. } else { 12. }))
                        .pb(px(4.))
                        .type_style(ui::text::FOOTNOTE_STRONG)
                        .text_color(colors.ink_secondary)
                        .child(title.clone())
                });

                let row_el = match &row.item {
                    PaletteItem::Font {
                        family,
                        label,
                        removable,
                        ..
                    } => {
                        let is_active = family.eq_ignore_ascii_case(active_font.as_ref());
                        let fam = gpui_kit::SharedString::from(family.clone());
                        let remove_family = family.clone();
                        let fill = colors.fill;
                        div()
                            .id(("font-palette-row", index))
                            .mx(px(8.))
                            .rounded(px(8.))
                            .bg(if is_highlighted {
                                theme.accent.tint
                            } else {
                                gpui_kit::transparent_black()
                            })
                            .hover(move |style| {
                                if is_highlighted {
                                    style
                                } else {
                                    style.bg(fill)
                                }
                            })
                            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                                if this.font_picker_cursor != index {
                                    this.font_picker_cursor = index;
                                    cx.notify();
                                }
                            }))
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .id(("font-palette-pick", index))
                                    .flex_1()
                                    .min_w_0()
                                    .cursor_pointer()
                                    .px(px(10.))
                                    .py(px(8.))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .on_click(cx.listener({
                                        let fam = fam.clone();
                                        move |this, _, window, cx| {
                                            this.set_read_along_font(fam.clone(), cx);
                                            this.close_font_picker(window, cx);
                                        }
                                    }))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .type_style(if is_active || is_highlighted {
                                                ui::text::BODY_MEDIUM
                                            } else {
                                                ui::text::BODY
                                            })
                                            .font_family(fam)
                                            .text_color(if is_highlighted {
                                                theme.accent.on_tint
                                            } else {
                                                colors.ink
                                            })
                                            .truncate()
                                            .child(label.clone()),
                                    )
                                    .children(is_active.then(|| {
                                        ui::icon(Icon::Tick)
                                            .size(px(14.))
                                            .flex_none()
                                            .text_color(theme.accent.text)
                                    })),
                            )
                            .when(*removable, |el| {
                                el.child(
                                    IconButton::new(
                                        ("font-palette-remove", index),
                                        Icon::Cancel,
                                        11.,
                                    )
                                    .hit_area(24.)
                                    .color(colors.ink_secondary)
                                    .hover_fill(colors.fill)
                                    .tooltip(format!("Remove {label}"))
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.remove_custom_font(remove_family.clone(), cx);
                                        },
                                    )),
                                )
                            })
                            .into_any_element()
                    }
                    PaletteItem::Download {
                        query,
                        label,
                        subtitle,
                    } => {
                        let query = query.clone();
                        let fill = colors.fill;
                        div()
                            .id(("font-palette-download", index))
                            .mx(px(8.))
                            .px(px(10.))
                            .py(px(8.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .bg(if is_highlighted {
                                theme.accent.tint
                            } else {
                                gpui_kit::transparent_black()
                            })
                            .hover(move |style| {
                                if is_highlighted {
                                    style
                                } else {
                                    style.bg(fill)
                                }
                            })
                            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                                if this.font_picker_cursor != index {
                                    this.font_picker_cursor = index;
                                    cx.notify();
                                }
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.download_font_in_picker(query.clone(), cx);
                            }))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                ui::icon(Icon::Download)
                                    .size(px(15.))
                                    .flex_none()
                                    .text_color(theme.accent.text),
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
                                            .text_color(theme.accent.text)
                                            .truncate()
                                            .child(if self.font_import_busy {
                                                "Downloading…".to_owned()
                                            } else {
                                                label.clone()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .type_style(ui::text::FOOTNOTE)
                                            .text_color(colors.ink_secondary)
                                            .truncate()
                                            .child(subtitle.clone()),
                                    ),
                            )
                            .into_any_element()
                    }
                };

                div()
                    .flex()
                    .flex_col()
                    .children(heading)
                    .child(row_el)
                    .into_any_element()
            })
            .collect();

        // Right pane: live book-field preview of the highlighted font
        let cover_palette = self
            .player
            .as_ref()
            .and_then(|active| self.palettes.get(&active.asin).copied());
        let preview_palette = theme.book_palette(cover_palette);
        let (line_prev, line_curr, line_next, from_book) = self.font_preview_lines();
        let at_min = settings.with_read_along_step(-1) == settings;
        let at_max = settings.with_read_along_step(1) == settings;

        let step_size_btn = |id: &'static str, icon: Icon, delta: i8, disabled: bool| {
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

        let preview_action = if let Some(query) = preview_is_download {
            let mut btn = Button::new("font-palette-download-btn")
                .label(if self.font_import_busy {
                    "Downloading…"
                } else {
                    "Download & use"
                })
                .icon(Icon::Download)
                .variant(ButtonVariant::Primary);
            if !self.font_import_busy {
                btn = btn.on_click(cx.listener(move |this, _, _, cx| {
                    this.download_font_in_picker(query.clone(), cx);
                }));
            }
            btn.into_any_element()
        } else if preview_is_active {
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .type_style(ui::text::CAPTION_MEDIUM)
                .text_color(theme.accent.text)
                .child(
                    ui::icon(Icon::Tick)
                        .size(px(13.))
                        .text_color(theme.accent.text),
                )
                .child("Active font")
                .into_any_element()
        } else {
            let fam = preview_family.clone();
            Button::new("font-palette-apply")
                .label("Use font")
                .variant(ButtonVariant::Primary)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_read_along_font(fam.clone(), cx);
                    this.close_font_picker(window, cx);
                }))
                .into_any_element()
        };

        let right_pane = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .p(px(18.))
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(14.))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .items_baseline()
                            .justify_between()
                            .gap(px(10.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .type_style(ui::text::SECTION_TITLE)
                                            .font_family(preview_family.clone())
                                            .truncate()
                                            .child(preview_label),
                                    )
                                    .child(
                                        div()
                                            .type_style(ui::text::CAPTION)
                                            .text_color(colors.ink_secondary)
                                            .truncate()
                                            .child(preview_note),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .font_family(preview_family.clone())
                                    .text_size(px(22.))
                                    .text_color(colors.ink_secondary)
                                    .child("Aa"),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .overflow_hidden()
                            .rounded(px(12.))
                            .bg(preview_palette.field)
                            .border_1()
                            .border_color(preview_palette.on_field_track)
                            .px(px(16.))
                            .py(px(15.))
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(read_along_preview(
                                [line_prev, line_curr, line_next],
                                preview_family,
                                settings.read_along_scale(),
                                124.,
                                &preview_palette,
                            ))
                            .child(
                                div()
                                    .mt(px(6.))
                                    .pt(px(10.))
                                    .border_t_1()
                                    .border_color(preview_palette.on_field_track)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .type_style(ui::text::FOOTNOTE)
                                            .text_color(preview_palette.on_field_muted)
                                            .child(if from_book {
                                                "From this chapter"
                                            } else {
                                                "Sample text"
                                            }),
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
                                            .child(step_size_btn(
                                                "font-palette-smaller",
                                                Icon::Minus,
                                                -1,
                                                at_min,
                                            ))
                                            .child(step_size_btn(
                                                "font-palette-larger",
                                                Icon::Plus,
                                                1,
                                                at_max,
                                            )),
                                    ),
                            ),
                    )
                    .children(self.font_import_notice.as_ref().map(|(is_err, msg)| {
                        div()
                            .type_style(ui::text::CAPTION)
                            .text_color(if *is_err {
                                theme.accent.text
                            } else {
                                colors.ink_secondary
                            })
                            .child(msg.clone())
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(8.))
                    .child(preview_action),
            );

        let mut file_btn = Button::new("font-palette-from-file")
            .label("From file…")
            .icon(Icon::Folder);
        if !self.font_import_busy {
            file_btn = file_btn.on_click(cx.listener(|this, _, _, cx| {
                this.choose_local_font_files(cx);
            }));
        }

        let sheet = div()
            .id("font-picker-sheet")
            .role(Role::Dialog)
            .aria_label("Choose Read along font")
            .key_context("ModalSheet")
            .track_focus(&sheet_focus)
            .focus_trap("font-picker-trap", &sheet_focus)
            .capture_key_down(
                cx.listener(|this, event: &gpui_kit::KeyDownEvent, window, cx| {
                    if event.keystroke.modifiers.number_of_modifiers() != 0 {
                        return;
                    }
                    match event.keystroke.key.as_str() {
                        "escape" => {
                            cx.stop_propagation();
                            this.close_font_picker(window, cx);
                        }
                        "down" => {
                            cx.stop_propagation();
                            this.move_font_picker_cursor(1, cx);
                        }
                        "up" => {
                            cx.stop_propagation();
                            this.move_font_picker_cursor(-1, cx);
                        }
                        _ => {}
                    }
                }),
            )
            .occlude()
            .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .w(px(680.))
            .h(px(490.))
            .max_w(gpui_kit::relative(0.92))
            .max_h(gpui_kit::relative(0.86))
            .rounded(px(ui::metrics::radius::WINDOW))
            .bg(colors.surface_raised)
            .text_color(colors.ink)
            .font_family(ui::typography::family::UI)
            .border_1()
            .border_color(colors.border)
            .shadow_lg()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                // Command-palette search / add header bar
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(16.))
                    .py(px(11.))
                    .border_b_1()
                    .border_color(colors.hairline)
                    .child(
                        ui::icon(Icon::Search)
                            .size(px(16.))
                            .flex_none()
                            .text_color(colors.ink_secondary),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .type_style(ui::text::BODY)
                            .text_color(colors.ink)
                            .child(
                                gpui_kit::component::input::Input::new(&self.font_picker_input)
                                    .appearance(false)
                                    .aria_label("Search fonts or paste a Google Font name or link"),
                            ),
                    )
                    .child(file_btn)
                    .child(
                        IconButton::new("font-palette-close", Icon::Cancel, 12.)
                            .hit_area(26.)
                            .color(colors.ink_secondary)
                            .hover_fill(colors.fill)
                            .tooltip("Close")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_font_picker(window, cx);
                            })),
                    ),
            )
            .child(
                // Split list (left) + live book-field preview (right)
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .id("font-palette-list")
                            .w(px(268.))
                            .flex_none()
                            .h_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.font_picker_scroll)
                            .border_r_1()
                            .border_color(colors.hairline)
                            .py(px(6.))
                            .flex()
                            .flex_col()
                            .children(left_rows),
                    )
                    .child(right_pane),
            )
            .child(
                // Footer: keyboard hints + Settings shortcut
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(16.))
                    .py(px(9.))
                    .border_t_1()
                    .border_color(colors.hairline)
                    .child(
                        div()
                            .type_style(ui::text::FOOTNOTE)
                            .text_color(colors.ink_secondary)
                            .child("Click a font to use it · ↑↓ to preview · Esc to close"),
                    )
                    .child(
                        div()
                            .id("font-palette-open-settings")
                            .accessible_control(
                                Role::Button,
                                "Open Read along settings",
                                ring,
                                None,
                                None,
                            )
                            .aria_toggled(Toggled::False)
                            .cursor_pointer()
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(6.))
                            .type_style(ui::text::FOOTNOTE)
                            .text_color(colors.ink_secondary)
                            .hover(|style| style.bg(colors.fill))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_font_picker(window, cx);
                                this.open_read_along_font_settings(cx);
                            }))
                            .child("Open Settings"),
                    ),
            );

        Some(
            gpui_kit::deferred(
                div()
                    .id("font-picker-backdrop")
                    .occlude()
                    .on_mouse_down(
                        gpui_kit::MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.close_font_picker(window, cx);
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
                            0.60
                        } else {
                            0.36
                        }))
                    .child(sheet),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_filters_and_offers_inline_google_font_download() {
        let custom = vec![fonts::CustomFont {
            family: "Lora".into(),
            label: "Lora".into(),
            file: "lora.ttf".into(),
            source: fonts::FontSource::GoogleFonts,
        }];
        let system = vec!["Georgia".into(), "Helvetica".into()];

        // Empty query puts Recent first, then remaining curated, added, installed.
        let empty = build_palette_rows("", "Literata", &["Literata".into()], &custom, &system);
        assert!(matches!(
            &empty[0].item,
            PaletteItem::Font { family, .. } if family == "Literata"
        ));

        // Typing a new Google Font name offers inline download.
        let merriweather = build_palette_rows("Merriweather", "Literata", &[], &custom, &system);
        assert_eq!(merriweather.len(), 1);
        assert!(matches!(
            &merriweather[0].item,
            PaletteItem::Download { label, .. } if label.contains("Merriweather")
        ));

        // Exact match on installed font suppresses unnecessary download row.
        let georgia = build_palette_rows("Georgia", "Literata", &[], &custom, &system);
        assert!(
            georgia
                .iter()
                .all(|r| !matches!(r.item, PaletteItem::Download { .. }))
        );

        // Direct URL goes straight to inline download row.
        let url = build_palette_rows(
            "https://fonts.google.com/specimen/EB+Garamond",
            "Literata",
            &[],
            &custom,
            &system,
        );
        assert_eq!(url.len(), 1);
        assert!(matches!(
            &url[0].item,
            PaletteItem::Download { label, .. } if label.contains("EB Garamond")
        ));
    }
}
