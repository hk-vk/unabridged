//! Headless GPUI keyboard-navigation and accessibility tests for shared
//! components, pickers, book context menus, and modal sheets.

use std::cell::Cell;
use std::rc::Rc;

use crate::*;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke,
    ParentElement as _, Render, Role, StatefulInteractiveElement as _, Styled as _, TestAppContext,
    VisualTestContext, Window, div,
};
use ui::components::{
    AccessibleControlExt as _, Button, IconButton, MenuTrigger, NavDirection, Scrubber,
    ScrubberColors, SidebarItem, Switch, nav_handles, window_focus_ring,
};

fn init_test_ui(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_global(playback::HeldSpace::default());
        Root::register_plugin(cx, playback::PlaybackShortcutSurface::new);
        ui::Theme::init(ui::ThemeSettings::default(), cx);
    });
}

fn press_key(cx: &mut VisualTestContext, key: &str) {
    let keystroke =
        cx.update(|_, cx| Keystroke::parse_with_os(key, cx.platform_info().os).unwrap());
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn activate_and_draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.activate_window();
        window.draw(cx).clear(cx);
        window.draw(cx).clear(cx);
    });
}

struct ControlsFixture {
    clicks: Rc<Cell<u32>>,
    icon_clicks: Rc<Cell<u32>>,
    switch_on: bool,
    scrub_value: f32,
}

impl Render for ControlsFixture {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let clicks = self.clicks.clone();
        let icon_clicks = self.icon_clicks.clone();
        let weak = cx.entity().downgrade();
        let scrub_weak = cx.entity().downgrade();
        div()
            .id("fixture-root")
            .size_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                Button::new("btn-play")
                    .label("Play")
                    .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
            )
            .child(
                IconButton::new("btn-skip", Icon::Forward30, 18.)
                    .tooltip("Forward 30 seconds")
                    .on_click(move |_, _, _| icon_clicks.set(icon_clicks.get() + 1)),
            )
            .child(
                Switch::new("sw-tint", self.switch_on)
                    .aria_label("Tint Now Playing")
                    .on_toggle(move |on, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.switch_on = on;
                            cx.notify();
                        });
                    }),
            )
            .child(
                Scrubber::new("scrubber", self.scrub_value, ScrubberColors::window(cx))
                    .aria_label("Chapter progress")
                    .step(0.1)
                    .on_seek(move |value, _, cx| {
                        let _ = scrub_weak.update(cx, |this, cx| {
                            this.scrub_value = value;
                            cx.notify();
                        });
                    }),
            )
    }
}

#[gpui::test]
fn tab_return_space_and_scrubber_keys_drive_shared_controls(cx: &mut TestAppContext) {
    init_test_ui(cx);
    let clicks = Rc::new(Cell::new(0u32));
    let icon_clicks = Rc::new(Cell::new(0u32));
    let (view, cx) = cx.add_window_view(|window, cx| {
        let fixture = cx.new(|_| ControlsFixture {
            clicks: clicks.clone(),
            icon_clicks: icon_clicks.clone(),
            switch_on: false,
            scrub_value: 0.5,
        });
        Root::new(fixture, window, cx)
    });
    let fixture = view.read_with(cx, |root, _| {
        root.view().clone().downcast::<ControlsFixture>().unwrap()
    });
    activate_and_draw(cx);

    // Tab to Button -> Enter activates it, Space activates it too.
    press_key(cx, "tab");
    press_key(cx, "enter");
    press_key(cx, "space");
    assert_eq!(clicks.get(), 2);

    // Tab to IconButton -> Enter activates it.
    press_key(cx, "tab");
    press_key(cx, "enter");
    assert_eq!(icon_clicks.get(), 1);

    // Tab to Switch -> Space toggles on, Enter toggles off.
    press_key(cx, "tab");
    press_key(cx, "space");
    assert!(fixture.read_with(cx, |f, _| f.switch_on));
    press_key(cx, "enter");
    assert!(!fixture.read_with(cx, |f, _| f.switch_on));

    // Tab to Scrubber -> Right increments by 0.1, Left decrements, Home=0, End=1.
    press_key(cx, "tab");
    press_key(cx, "right");
    assert!((fixture.read_with(cx, |f, _| f.scrub_value) - 0.6).abs() < 0.01);
    press_key(cx, "left");
    assert!((fixture.read_with(cx, |f, _| f.scrub_value) - 0.5).abs() < 0.01);
    press_key(cx, "home");
    assert!((fixture.read_with(cx, |f, _| f.scrub_value) - 0.0).abs() < 0.01);
    press_key(cx, "end");
    assert!((fixture.read_with(cx, |f, _| f.scrub_value) - 1.0).abs() < 0.01);
}

struct NavListsFixture {
    active_sidebar: usize,
    opened_book: Option<usize>,
}

impl Render for NavListsFixture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sidebar_handles = nav_handles("test-sidebar", 3, window, cx);
        let shelf_handles = nav_handles("test-shelf", 3, window, cx);
        let ring = window_focus_ring(cx);
        div()
            .id("nav-fixture")
            .size_full()
            .flex()
            .gap(px(16.))
            .child(
                div()
                    .id("sidebar")
                    .role(Role::Navigation)
                    .aria_label("Sidebar")
                    .flex()
                    .flex_col()
                    .children(
                        ["Library", "In progress", "Settings"]
                            .into_iter()
                            .enumerate()
                            .map(|(i, label)| {
                                SidebarItem::new(label, Icon::Library, label)
                                    .selected(self.active_sidebar == i)
                                    .nav(sidebar_handles.clone(), i)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.active_sidebar = i;
                                        cx.notify();
                                    }))
                            }),
                    ),
            )
            .child(
                div().id("shelf").flex().gap(px(12.)).children(
                    ["Dune", "Foundation", "Neuromancer"]
                        .into_iter()
                        .enumerate()
                        .map(|(i, title)| {
                            div()
                                .id(("book", i))
                                .accessible_control(
                                    Role::Button,
                                    title,
                                    ring,
                                    None,
                                    shelf_handles.get(i),
                                )
                                .arrow_nav(
                                    shelf_handles.clone(),
                                    i,
                                    NavDirection::Horizontal,
                                    false,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.opened_book = Some(i);
                                    cx.notify();
                                }))
                                .child(title)
                        }),
                ),
            )
    }
}

#[gpui::test]
fn arrow_keys_navigate_sidebar_vertically_and_shelf_horizontally(cx: &mut TestAppContext) {
    init_test_ui(cx);
    let (root, cx) = cx.add_window_view(|window, cx| {
        let fixture = cx.new(|_| NavListsFixture {
            active_sidebar: 0,
            opened_book: None,
        });
        Root::new(fixture, window, cx)
    });
    let fixture = root.read_with(cx, |root, _| {
        root.view().clone().downcast::<NavListsFixture>().unwrap()
    });
    activate_and_draw(cx);

    // Tab to first sidebar item ("Library"), press Down twice -> "Settings", press Enter.
    for key in ["tab", "down", "down", "enter"] {
        press_key(cx, key);
    }
    assert_eq!(fixture.read_with(cx, |f, _| f.active_sidebar), 2);

    // Press Home -> "Library", Down -> "In progress", Space activates it.
    for key in ["home", "down", "space"] {
        press_key(cx, key);
    }
    assert_eq!(fixture.read_with(cx, |f, _| f.active_sidebar), 1);

    // Tab past "Settings" into shelf item 0 ("Dune"), press Right twice -> "Neuromancer", Enter.
    for key in ["tab", "tab", "right", "right", "enter"] {
        press_key(cx, key);
    }
    assert_eq!(fixture.read_with(cx, |f, _| f.opened_book), Some(2));

    // Left -> "Foundation", Space opens it.
    press_key(cx, "left");
    press_key(cx, "space");
    assert_eq!(fixture.read_with(cx, |f, _| f.opened_book), Some(1));
}

struct PopoverFixture {
    picked: Option<usize>,
}

impl Render for PopoverFixture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity().downgrade();
        let container_focus = window
            .use_keyed_state("popover-fixture-focus", cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let content_focus = container_focus.clone();
        let ring = window_focus_ring(cx);
        div().id("popover-fixture").size_full().child(
            gpui_kit::component::popover::Popover::new("speed-test")
                .track_focus(&container_focus)
                .trigger(
                    MenuTrigger::new("speed-test-trigger", div().child("1×"))
                        .aria_label("Playback speed, 1×"),
                )
                .content(move |_, window, cx| {
                    let popover = cx.entity();
                    let handles = nav_handles("test-popover-rows", 3, window, cx);
                    let open_handles = handles.clone();
                    let focus = content_focus.clone();
                    div()
                        .id("test-popover-body")
                        .track_focus(&focus)
                        .on_key_down(move |event, window, cx| {
                            if event.keystroke.key == "down" {
                                cx.stop_propagation();
                                open_handles[0].focus(window, cx);
                            }
                        })
                        .children(
                            ["1×", "1.5×", "2×"]
                                .into_iter()
                                .enumerate()
                                .map(|(i, label)| {
                                    let entity = entity.clone();
                                    let popover = popover.clone();
                                    div()
                                        .id(("speed-opt", i))
                                        .accessible_control(
                                            Role::MenuItemRadio,
                                            label,
                                            ring,
                                            None,
                                            handles.get(i),
                                        )
                                        .arrow_nav(handles.clone(), i, NavDirection::Vertical, true)
                                        .on_click(move |_, window, cx| {
                                            let _ = entity.update(cx, |this, cx| {
                                                this.picked = Some(i);
                                                cx.notify();
                                            });
                                            popover
                                                .update(cx, |state, cx| state.dismiss(window, cx));
                                        })
                                        .child(label)
                                }),
                        )
                        .into_any_element()
                }),
        )
    }
}

#[gpui::test]
fn popover_opens_with_enter_navigates_with_arrows_and_dismisses_with_escape(
    cx: &mut TestAppContext,
) {
    init_test_ui(cx);
    let (root, cx) = cx.add_window_view(|window, cx| {
        let fixture = cx.new(|_| PopoverFixture { picked: None });
        Root::new(fixture, window, cx)
    });
    let fixture = root.read_with(cx, |root, _| {
        root.view().clone().downcast::<PopoverFixture>().unwrap()
    });
    activate_and_draw(cx);

    // Tab onto trigger -> Enter opens popover -> Down enters row 0 -> Down moves to row 1 -> Enter picks it.
    for key in ["tab", "enter", "down", "down", "enter"] {
        press_key(cx, key);
    }
    assert_eq!(fixture.read_with(cx, |f, _| f.picked), Some(1));

    // Focus was restored to the trigger, so pressing Space opens it again and Escape dismisses without changing selection.
    press_key(cx, "space");
    press_key(cx, "escape");
    assert_eq!(fixture.read_with(cx, |f, _| f.picked), Some(1));
}

fn sample_local_item(asin: &str, title: &str) -> audible::models::LibraryItem {
    serde_json::from_value(serde_json::json!({
        "asin": asin,
        "title": title,
        "authors": [{"name": "Frank Herbert"}],
        "narrators": [{"name": "Scott Brick"}],
        "runtime_length_min": 600,
    }))
    .unwrap()
}

#[gpui::test]
fn shell_keyboard_context_menu_and_whats_new_modal_flow(cx: &mut TestAppContext) {
    init_test_ui(cx);
    let (root, cx) = cx.add_window_view(|window, cx| {
        let shell = cx.new(|cx| Shell::new(window, cx));
        Root::new(shell, window, cx)
    });
    let shell = root.read_with(cx, |root, _| {
        root.view().clone().downcast::<Shell>().unwrap()
    });
    activate_and_draw(cx);
    // Launch ends signed out here; put the stand-in library back.
    cx.run_until_parked();
    shell.update(cx, |shell, _| {
        shell.account = Account::Ready(backend::Library {
            account_key: "test-key".into(),
            marketplace: "Your files".into(),
            items: vec![
                sample_local_item("LOCALBOOK1", "Dune"),
                sample_local_item("LOCALBOOK2", "Dune Messiah"),
            ],
            offline: true,
            listened: Default::default(),
            episodes: Default::default(),
        });
        shell.page = Page::Library;
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));

    // Open What's new sheet and verify Escape closes it immediately (proving focus entered the dialog).
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_whats_new(window, cx));
        window.draw(cx).clear(cx);
    });
    assert!(shell.read_with(cx, |s, _| s.whats_new_open));
    press_key(cx, "escape");
    assert!(!shell.read_with(cx, |s, _| s.whats_new_open));

    // Your feedback: the keyboard opens a conversation and starts a reply, and
    // Escape keeps a reply being written but closes the sheet otherwise.
    shell.update(cx, |shell, _| {
        shell
            .conversations
            .started("a".into(), "Books missing\nSecond line", 0);
        // Counts as checked, so nothing goes to the website.
        shell.conversations.begin_check(std::time::Duration::ZERO);
    });
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_conversations(window, cx));
        window.draw(cx).clear(cx);
    });
    let is_open = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |shell, _| shell.conversations_sheet.is_some())
    };
    for key in ["tab", "tab", "enter"] {
        press_key(cx, key);
    }
    assert!(shell.read_with(cx, |shell, _| shell.open_conversation().is_some()));
    for key in ["tab", "tab", "tab", "enter"] {
        press_key(cx, key);
    }
    cx.simulate_input("Still missing");
    press_key(cx, "escape");
    assert!(is_open(cx));
    shell.update(cx, |shell, cx| shell.show_conversation(None, cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    press_key(cx, "escape");
    assert!(!is_open(cx));

    let first_asin = shell.read_with(cx, |s, _| match &s.account {
        Account::Ready(lib) => lib.items[0].asin.as_str().to_string(),
        _ => panic!("expected ready library"),
    });

    // Tab forward until a book row receives focus (past sidebar + toolbar search),
    // then open its context menu via ctrl-enter.
    let mut opened = false;
    for _ in 0..20 {
        press_key(cx, "tab");
        press_key(cx, "ctrl-enter");
        if shell.read_with(cx, |s, _| s.book_menu.is_some()) {
            opened = true;
            break;
        }
    }
    assert!(opened, "Tab + Ctrl+Enter should open a book's context menu");

    // Escape closes the book menu and restores focus to that book row.
    press_key(cx, "escape");
    assert!(shell.read_with(cx, |s, _| s.book_menu.is_none()));

    // Shift+F10 reopens it on the same book row; Down -> "Details" -> Enter opens Book page.
    for key in ["shift-f10", "down", "enter"] {
        press_key(cx, key);
    }
    assert!(shell.read_with(cx, |s, _| s.book_menu.is_none()));
    assert!(shell.read_with(cx, |s, _| s.page == Page::Book));
    assert_eq!(
        shell.read_with(cx, |s, _| s
            .selected_book
            .as_ref()
            .map(|a| a.as_str().to_string())),
        Some(first_asin)
    );

    // Open the command-palette Font Picker, render it, arrow down, and close with Escape.
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_font_picker(cx));
        window.draw(cx).clear(cx);
    });
    assert!(shell.read_with(cx, |s, _| s.font_picker_open));
    press_key(cx, "down");
    assert_eq!(shell.read_with(cx, |s, _| s.font_picker_cursor), 1);
    press_key(cx, "escape");
    assert!(!shell.read_with(cx, |s, _| s.font_picker_open));

    // Open the Read along right-click context menu, draw it inside Shell::render, and close with Escape.
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open_read_along_context_menu(point(px(220.), px(200.)), window, cx);
        });
        window.draw(cx).clear(cx);
    });
    assert!(shell.read_with(cx, |s, _| s.read_along_context_menu.is_some()));
    press_key(cx, "escape");
    assert!(shell.read_with(cx, |s, _| s.read_along_context_menu.is_none()));
}

#[gpui::test]
fn each_connection_has_its_own_sync_switch(cx: &mut TestAppContext) {
    use crate::sync::Connection;
    init_test_ui(cx);
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let mut shell = Shell::new(window, cx);
        // Without a connection there is nothing to sync.
        shell.account = Account::Ready(backend::own_files());
        shell
    });
    let sync_shows = |shell: &Shell| {
        shell
            .available_settings_tabs()
            .contains(&views::settings::SettingsTab::Sync)
    };
    assert!(!shell.read_with(cx, |s, _| sync_shows(s)));

    shell.update(cx, |shell, _| {
        let mut library = backend::own_files();
        library.account_key = "e".repeat(64);
        shell.account = Account::Ready(library);
        shell.place_elsewhere = Some((audible::Asin::new("B000000001").unwrap(), 60_000));
    });
    assert!(shell.read_with(cx, |s, _| sync_shows(s)));

    crate::sync::with_choice(Default::default(), || {
        shell.update(cx, |shell, cx| {
            shell.set_sync(Connection::Audiobookshelf, false, cx);
            // The question about an Audible book still stands.
            assert!(shell.place_elsewhere.is_some());
            assert!(shell.prefs.sync.audible && !shell.prefs.sync.audiobookshelf);
            assert!(crate::sync::is_on(Connection::Audible));
            assert!(!crate::sync::is_on(Connection::Audiobookshelf));

            shell.set_sync(Connection::Audible, false, cx);
            assert!(shell.place_elsewhere.is_none());
            assert!(!crate::sync::is_on(Connection::Audible));
        });
    });
}

#[gpui::test]
fn a_save_that_ends_after_sync_is_off_asks_nothing(cx: &mut TestAppContext) {
    init_test_ui(cx);
    let asin = audible::Asin::new("B0INFLIGHT").unwrap();
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let mut shell = Shell::new(window, cx);
        shell.player = Some(ActivePlayer {
            asin: asin.clone(),
            account_key: "e".repeat(64),
            title: "A book".into(),
            player: playback::PlayerSlot::loading(5.0, 1200.0, 1.0, 1.0),
            was_playing: false,
            chapters: Vec::new(),
            outline: Vec::new(),
            chapters_loading: false,
            stream: None,
            abs_stream: None,
            abs_multi: None,
            abs_track_index: 0,
            abs_switching_track: false,
            streaming: true,
            stall: None,
        });
        shell
    });
    for (audible, asked) in [(false, None), (true, Some((asin.clone(), 60_000)))] {
        let prefs = crate::sync::Prefs {
            audible,
            audiobookshelf: true,
        };
        crate::sync::with_choice(prefs, || {
            shell.update(cx, |shell, cx| {
                let found = Ok(backend::PlaceSync::Elsewhere(60_000));
                shell.report_place(&asin, "A book", found, cx);
                assert_eq!(shell.place_elsewhere, asked);
            });
        });
    }
}

#[gpui::test]
fn read_along_lines_font_picker_settings_and_discord_screens_handle_all_clicks(
    cx: &mut TestAppContext,
) {
    init_test_ui(cx);
    let (root, cx) = cx.add_window_view(|window, cx| {
        let shell = cx.new(|cx| {
            let mut shell = Shell::new(window, cx);
            shell.account = Account::Ready(backend::Library {
                account_key: "test-key".into(),
                marketplace: "Your files".into(),
                items: vec![sample_local_item("LOCALBOOK1", "The Mountain Is You")],
                offline: true,
                listened: Default::default(),
                episodes: Default::default(),
            });
            let job = std::sync::Arc::new(std::sync::Mutex::new(transcript::Job {
                phase: transcript::Phase::Ready,
                lines: vec![
                    phrases::Phrase {
                        start: 0.0,
                        end: 4.0,
                        text: "The night was quiet along the ridge,".into(),
                        words: Vec::new(),
                        opens: true,
                    },
                    phrases::Phrase {
                        start: 4.0,
                        end: 9.0,
                        text: "and every lantern along the harbor burned steady.".into(),
                        words: Vec::new(),
                        opens: false,
                    },
                    phrases::Phrase {
                        start: 9.0,
                        end: 14.0,
                        text: "Somewhere below, a bell struck the half hour.".into(),
                        words: Vec::new(),
                        opens: true,
                    },
                ],
                prepended: 0,
            }));
            shell.player = Some(ActivePlayer {
                asin: audible::Asin::new("LOCALBOOK1").unwrap(),
                account_key: "test-key".into(),
                title: "The Mountain Is You".into(),
                player: playback::PlayerSlot::loading(5.0, 1200.0, 1.0, 1.0),
                was_playing: false,
                chapters: Vec::new(),
                outline: Vec::new(),
                chapters_loading: false,
                stream: None,
                abs_stream: None,
                abs_multi: None,
                abs_track_index: 0,
                abs_switching_track: false,
                streaming: true,
                stall: None,
            });
            shell.read_along = Some(ReadAlong {
                asin: audible::Asin::new("LOCALBOOK1").unwrap(),
                start_ms: 0,
                started_at: 0.0,
                seek_generation: 0,
                locale: "en",
                job,
                downloading: false,
            });
            shell.read_along_open = true;
            shell.page = Page::NowPlaying;
            shell
        });
        Root::new(shell, window, cx)
    });
    let shell = root.read_with(cx, |root, _| {
        root.view().clone().downcast::<Shell>().unwrap()
    });
    activate_and_draw(cx);

    // 1. Now Playing with Read Along lines: exercise left-click seek & right-click context menu.
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.seek_fraction(0.2, cx);
            shell.open_read_along_context_menu(point(px(420.), px(260.)), window, cx);
        });
        window.draw(cx).clear(cx);
    });
    assert!(shell.read_with(cx, |s, _| s.read_along_context_menu.is_some()));

    // A click on the menu must not reach the line under it, which would seek.
    // Click a line to be sure one is there, then open the menu over that spot.
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.close_read_along_context_menu(window, cx)
        });
        window.draw(cx).clear(cx);
    });
    let position = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, _| s.player.as_ref().unwrap().player.position())
    };
    // Where the lines sit differs with each platform's title bar.
    let line = (6..30)
        .map(|step| point(px(900.), px(20. * step as f32)))
        .find(|line| {
            shell.update(cx, |shell, cx| shell.seek_fraction(0.5, cx));
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.simulate_click(*line, gpui_kit::Modifiers::none());
            cx.update(|window, cx| window.draw(cx).clear(cx));
            position(cx) < 10.
        })
        .expect("a line to click");
    let elsewhere = cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.seek_fraction(0.5, cx);
            shell.open_read_along_context_menu(line - point(px(40.), px(16.)), window, cx);
        });
        window.draw(cx).clear(cx);
        shell.read(cx).player.as_ref().unwrap().player.position()
    });
    cx.simulate_click(line, gpui_kit::Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(position(cx), elsewhere, "the click went through the menu");
    assert!(shell.read_with(cx, |s, _| s.read_along_context_menu.is_some()));

    // Expand every disclosure group (Font=3, Style=2, Current line=0, Lines ahead=1) inside the context menu.
    for group in [3u8, 2, 0, 1] {
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.read_along_menu_open = Some(group);
                cx.notify();
            });
            window.draw(cx).clear(cx);
        });
    }

    // Pick a font & step size while the context menu is open, then open Font Picker and dismiss context menu.
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.set_read_along_font(gpui_kit::SharedString::new_static("Lexend"), cx);
            shell.step_read_along_size(1, cx);
            shell.step_read_along_size(-1, cx);
            shell.open_font_picker(cx);
            shell.close_read_along_context_menu(window, cx);
        });
        window.draw(cx).clear(cx);
    });
    assert!(shell.read_with(cx, |s, _| s.read_along_context_menu.is_none()));
    assert!(shell.read_with(cx, |s, _| s.font_picker_open));

    // 2. Font Picker modal: search local font, search Google Font (inline download row), arrow nav, Enter select.
    for query in [
        "Newsreader",
        "Merriweather",
        "https://fonts.google.com/specimen/Lora",
        "",
    ] {
        cx.update(|window, cx| {
            let input = shell.read(cx).font_picker_input.clone();
            input.update(cx, |field, cx| field.set_value(query, window, cx));
            window.draw(cx).clear(cx);
        });
    }
    press_key(cx, "down");
    press_key(cx, "up");
    press_key(cx, "enter");
    assert!(!shell.read_with(cx, |s, _| s.font_picker_open));

    // Read along with nothing to read the book with: every option can be drawn.
    for locale in ["en-US", "ml-IN", "ca-ES"] {
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                let read = shell.read_along.as_mut().unwrap();
                read.locale = locale;
                read.job.lock().unwrap().phase = transcript::Phase::NeedsModel;
                cx.notify();
            });
            window.draw(cx).clear(cx);
        });
    }

    // A pack on its way when another engine is picked: it's waited for, but the
    // later choice stays.
    let before = transcript::preference();
    shell.update(cx, |shell, cx| {
        let on_its_way = |phase| crate::SpeechDownload {
            source: transcript::Source::Pack(speech::packs_for("en").next().unwrap()),
            wanted: true,
            locale: "en-US",
            job: transcript::empty(phase),
        };
        shell.speech_download = Some(on_its_way(transcript::Phase::Downloading(0.5)));
        assert!(!shell.speech_downloaded(cx));
        shell.outdate_speech_download();
        let job = shell.speech_download.as_ref().unwrap().job.clone();
        job.lock().unwrap().phase = transcript::Phase::Checking;
        assert!(shell.speech_downloaded(cx), "the open chapter needs it");
        assert!(shell.speech_download.is_none());
        // One that failed is forgotten, and changes nothing either.
        shell.speech_download = Some(on_its_way(transcript::Phase::Failed("Offline".into())));
        assert!(!shell.speech_downloaded(cx));
        assert!(shell.speech_download.is_none());
    });
    assert_eq!(transcript::preference(), before);

    // 3. Settings page: jump to Read along, cycle every Settings tab, search, and open Discord Customize modal.
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_read_along_font_settings(cx));
        window.draw(cx).clear(cx);
    });
    assert!(shell.read_with(cx, |s, _| s.page == Page::Settings));

    for tab in views::settings::SettingsTab::ALL {
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.settings_tab = tab;
                cx.notify();
            });
            window.draw(cx).clear(cx);
        });
    }

    // The language packs start closed, list every one once asked for, and are found by a language's name.
    assert!(shell.read_with(cx, |s, _| !s.packs_open && !s.all_packs_shown));
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.packs_open = true;
            shell.all_packs_shown = true;
            cx.notify();
        });
        window.draw(cx).clear(cx);
    });
    for q in [
        "malayalam",
        "headphones",
        "language packs",
        "font",
        "discord",
        "hardcover",
        "whisper",
        "zzzz-no-match",
        "",
    ] {
        cx.update(|window, cx| {
            let input = shell.read(cx).settings_search.clone();
            input.update(cx, |field, cx| field.set_value(q, window, cx));
            window.draw(cx).clear(cx);
        });
    }

    // Exercise Settings → Read along font filter + curated selection + empty import error notice.
    cx.update(|window, cx| {
        let sys_search = shell.read(cx).font_system_search.clone();
        sys_search.update(cx, |field, cx| field.set_value("a", window, cx));
        shell.update(cx, |shell, cx| {
            shell.set_read_along_font(
                gpui_kit::SharedString::new_static("Atkinson Hyperlegible Next"),
                cx,
            );
            shell.import_font_from_input(cx);
        });
        window.draw(cx).clear(cx);
    });

    // 4. Discord Customize modal: open, toggle preferences, draw, and close with Escape.
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open_discord_sheet(window, cx);
        });
        window.draw(cx).clear(cx);
    });
    assert!(shell.read_with(cx, |s, _| s.discord_sheet_open));
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.update_discord_prefs(
                |p| {
                    p.enabled = true;
                    p.hide_when_paused = !p.hide_when_paused;
                    p.badge = crate::discord::BadgeStyle::Book;
                },
                cx,
            );
        });
        window.draw(cx).clear(cx);
    });
    press_key(cx, "escape");
    assert!(!shell.read_with(cx, |s, _| s.discord_sheet_open));
}

fn open_library(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    init_test_ui(cx);
    let (root, cx) = cx.add_window_view(|window, cx| {
        let shell = cx.new(|cx| Shell::new(window, cx));
        Root::new(shell, window, cx)
    });
    let shell = root.read_with(cx, |root, _| {
        root.view().clone().downcast::<Shell>().unwrap()
    });
    activate_and_draw(cx);
    cx.run_until_parked();
    shell.update(cx, |shell, _| {
        shell.account = Account::Ready(backend::Library {
            account_key: "test-key".into(),
            marketplace: "Your files".into(),
            items: vec![sample_local_item("LOCALBOOK1", "Dune")],
            offline: true,
            listened: Default::default(),
            episodes: Default::default(),
        });
        shell.page = Page::Library;
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (shell, cx)
}

/// Puts `count` books in the library, GRIDBOOK000 onwards, as covers or rows.
fn fill_library(shell: &Entity<Shell>, cx: &mut VisualTestContext, count: usize, grid: bool) {
    shell.update(cx, |shell, cx| {
        if let Account::Ready(library) = &mut shell.account {
            library.items = (0..count)
                .map(|n| sample_local_item(&format!("GRIDBOOK{n:03}"), &format!("Book {n:03}")))
                .collect();
        }
        shell.prefs.library_view = library_view::LibraryView {
            home_list: !grid,
            ..Default::default()
        };
        cx.notify();
    });
}

#[gpui::test]
fn the_menu_hides_a_book_and_disconnect_turns_sharing_off(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    shell.update(cx, |shell, cx| {
        shell.update_discord_prefs(
            |p| {
                p.enabled = true;
                p.hidden_books.clear();
            },
            cx,
        )
    });
    for _ in 0..20 {
        press_key(cx, "tab");
        press_key(cx, "ctrl-enter");
        if shell.read_with(cx, |s, _| s.book_menu.is_some()) {
            break;
        }
    }
    press_key(cx, "end");
    press_key(cx, "enter");
    assert!(shell.read_with(cx, |s, _| s.prefs.discord.is_book_hidden("LOCALBOOK1")));
    shell.update(cx, |shell, cx| shell.disconnect_discord_account(cx));
    assert!(!shell.read_with(cx, |s, _| s.prefs.discord.enabled));
}

#[gpui::test]
fn a_sign_in_the_keyring_refused_is_asked_about_until_answered(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    let asked = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.debug_bounds("sign-in-place").is_some()
    };
    assert!(!asked(cx));
    shell.update(cx, |shell, cx| {
        shell.ask_where_to_save_sign_in = true;
        shell.page = Page::Settings;
        cx.notify();
    });
    assert!(asked(cx));
    for place in [
        None,
        Some(backend::SignInPlace::File),
        Some(backend::SignInPlace::Keyring),
    ] {
        shell.update(cx, |shell, cx| {
            shell.ask_where_to_save_sign_in = true;
            shell.choose_sign_in_place(place, cx);
        });
        cx.run_until_parked();
        assert!(!asked(cx));
    }
}

/// A book in the player, still loading.
fn loaded(asin: &str) -> ActivePlayer {
    ActivePlayer {
        asin: audible::Asin::new(asin).unwrap(),
        account_key: "test-key".into(),
        title: "Dune".into(),
        player: playback::PlayerSlot::loading(5.0, 1200.0, 1.0, 1.0),
        was_playing: false,
        chapters: Vec::new(),
        outline: Vec::new(),
        chapters_loading: false,
        stream: None,
        abs_stream: None,
        abs_multi: None,
        abs_track_index: 0,
        abs_switching_track: false,
        streaming: true,
        stall: None,
    }
}

/// A book playing with the main window closed, as after a click on its close
/// button while the mini player is up.
fn play_without_a_main_window(cx: &mut TestAppContext) -> (Entity<Shell>, &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    let cx = &mut cx.cx;
    shell.update(cx, |shell, _| shell.player = Some(loaded("LOCALBOOK1")));
    cx.update(|cx| {
        cx.set_quit_mode(gpui_kit::QuitMode::Explicit);
        let main = shell.read(cx).main_window.unwrap();
        main.update(cx, |_, window, _| window.remove_window())
            .unwrap();
    });
    cx.run_until_parked();
    (shell, cx)
}

#[gpui::test]
fn next_and_previous_outside_the_app_skip_or_change_chapter(cx: &mut TestAppContext) {
    let (shell, cx) = play_without_a_main_window(cx);
    // Chapters of five minutes, in a book of twenty.
    let chapter = |index: u64| audible::models::Chapter {
        title: format!("Chapter {}", index + 1),
        start_offset_ms: index * 300_000,
        length_ms: 300_000,
        chapters: Vec::new(),
    };
    let press = |cx: &mut TestAppContext, forward| {
        shell.update(cx, |shell, cx| {
            shell.seek_fraction(0.3, cx);
            shell.run_media_command(media::Command::Track { forward }, cx);
            shell.player.as_ref().unwrap().player.position().round()
        })
    };
    let choose = |cx: &mut TestAppContext, choice| {
        shell.update(cx, |shell, _| shell.prefs.track_buttons = choice);
    };

    choose(cx, backend::TrackButtons::Chapter);
    assert_eq!(press(cx, true), 390., "a book without chapters");

    shell.update(cx, |shell, _| {
        shell.player.as_mut().unwrap().chapters = (0..4).map(chapter).collect();
    });
    assert_eq!(press(cx, true), 600.);
    assert_eq!(press(cx, false), 300.);

    choose(cx, backend::TrackButtons::Skip);
    assert_eq!(press(cx, true), 390.);
    assert_eq!(press(cx, false), 330.);
}

/// Windows and Linux quit the app when its last window closes, so the mini
/// player has to stay until the main window is open.
#[gpui::test]
fn the_mini_player_stays_until_the_main_window_is_back(cx: &mut TestAppContext) {
    let (shell, cx) = play_without_a_main_window(cx);
    shell.update(cx, |shell, cx| shell.open_mini_player(cx));
    cx.run_until_parked();
    let mini = shell.read_with(cx, |s, _| s.mini_window);
    assert_eq!(cx.windows(), vec![mini.expect("the mini player opens")]);
    assert!(!shell.read_with(cx, |s, _| s.mini_opening));

    let fewest = Rc::new(Cell::new(usize::MAX));
    let _closed = cx.update(|cx| {
        let fewest = fewest.clone();
        cx.on_window_closed(move |cx, _| fewest.set(fewest.get().min(cx.windows().len())))
    });
    shell.update(cx, |shell, cx| shell.show_main_player(cx));
    cx.run_until_parked();
    assert_eq!(fewest.get(), 1, "a window has to be open the whole time");
    let (main, mini) = shell.read_with(cx, |s, _| (s.main_window, s.mini_window));
    assert_eq!(cx.windows(), vec![main.unwrap()]);
    assert_eq!(mini, None);
}

#[gpui::test]
fn a_mini_player_still_opening_goes_away_with_its_book(cx: &mut TestAppContext) {
    let (shell, cx) = play_without_a_main_window(cx);
    shell.update(cx, |shell, cx| {
        shell.open_mini_player(cx);
        shell.close_mini_player(cx);
        shell.player = None;
    });
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |s, _| s.mini_window), None);
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn a_second_dock_click_does_not_open_a_second_main_window(cx: &mut TestAppContext) {
    init_test_ui(cx);
    cx.update(|cx| {
        reopen(cx);
        reopen(cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    // Once it's open, a click brings that window forward.
    cx.update(reopen);
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
}

fn focused(shell: &Entity<Shell>, cx: &mut VisualTestContext, asin: &str) -> bool {
    press_key(cx, "ctrl-enter");
    let open = shell.read_with(cx, |s, _| {
        s.book_menu.as_ref().map(|(asin, _)| asin.to_string())
    });
    // Escape with no menu open would drop the focus.
    if open.is_some() {
        press_key(cx, "escape");
    }
    open.as_deref() == Some(asin)
}

#[gpui::test]
fn the_library_grid_moves_by_rows_and_keeps_its_place(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    fill_library(&shell, cx, 400, true);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let columns = cx.update(|window, cx| shell.read(cx).grid_columns(window).0);
    assert!(columns > 1);

    // Tab reaches the first cover, Down the one below it, Up comes back.
    let reached = (0..30).any(|_| {
        press_key(cx, "tab");
        focused(&shell, cx, "GRIDBOOK000")
    });
    assert!(reached, "Tab should reach the first cover");
    press_key(cx, "down");
    assert!(focused(&shell, cx, &format!("GRIDBOOK{columns:03}")));
    press_key(cx, "right");
    press_key(cx, "up");
    assert!(focused(&shell, cx, "GRIDBOOK001"));

    // Opening a book shows its top; going back returns to the same row.
    let scrolled = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        shell.read_with(cx, |s, _| s.content_scroll().offset().y)
    };
    shell.update(cx, |s, _| {
        s.content_scroll().set_offset(point(px(0.), px(-300.)))
    });
    assert_eq!(scrolled(cx), px(-300.));
    shell.update(cx, |s, cx| {
        s.open_book(audible::Asin::new("GRIDBOOK009").unwrap(), cx)
    });
    assert_eq!(scrolled(cx), px(0.));
    shell.update(cx, |s, cx| s.back(cx));
    assert_eq!(scrolled(cx), px(-300.));
}

#[gpui::test]
fn a_new_release_opens_and_goes_back_to_new_releases(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    let release = |asin: &str, language: &str| -> audible::models::Product {
        serde_json::from_value(serde_json::json!({
            "asin": asin, "title": "New", "language": language,
            "release_date": "2026-12-20", "runtime_length_min": 552,
        }))
        .unwrap()
    };
    for order in [releases::Order::Newest, releases::Order::Popular] {
        shell.update(cx, |shell, cx| {
            shell.releases.order = order;
            shell.releases.put(vec![
                release("LOCALBOOK1", "english"),
                release("STOREBOOK1", "english"),
                release("STOREBOOK2", "german"),
            ]);
            shell.open_releases(cx);
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    shell.update(cx, |shell, cx| {
        shell.open_catalog_book(release("STOREBOOK1", "english"), cx);
        assert!(shell.page == Page::CatalogBook);
        shell.back(cx);
        assert!(shell.page == Page::NewReleases);
        // One already in the library opens there.
        shell.open_catalog_book(release("LOCALBOOK1", "english"), cx);
        assert!(shell.page == Page::Book);
        shell.back(cx);
        assert!(shell.page == Page::NewReleases);
    });
}

#[gpui::test]
fn every_page_of_library_books_switches_between_list_and_grid(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    shell.update(cx, |shell, _| {
        if let Account::Ready(library) = &mut shell.account {
            library.items = (0..12)
                .map(|n| {
                    let mut item = sample_local_item(&format!("LOCALBOOK{n}"), "Dune");
                    item.percent_complete = Some(40.);
                    item
                })
                .collect();
        }
        shell.prefs.library_view = Default::default();
    });
    let is_grid = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            shell.read(cx).shows_grid()
        })
    };
    for page in [Page::Library, Page::Progress, Page::OnThisMac] {
        shell.update(cx, |shell, cx| {
            shell.page = page;
            shell.set_grid(false, cx);
        });
        assert!(!is_grid(cx));
        shell.update(cx, |shell, cx| shell.set_grid(true, cx));
        assert!(is_grid(cx));
    }
    // Library keeps its own choice.
    shell.update(cx, |shell, cx| {
        shell.page = Page::Library;
        shell.set_grid(false, cx);
    });
    assert!(!is_grid(cx));
    shell.update(cx, |shell, _| shell.page = Page::Progress);
    assert!(is_grid(cx));
}

/// The All books covers drawn for `asins`, in the order given.
fn listed<'a>(cx: &mut VisualTestContext, asins: &[&'a str]) -> Vec<&'a str> {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let mut shown = asins.to_vec();
    shown.retain(|asin| {
        let selector: &'static str = format!("grid-{asin}").leak();
        cx.debug_bounds(selector).is_some()
    });
    shown
}

#[gpui::test]
fn library_lists_every_book_and_narrows_it_by_progress_and_download(cx: &mut TestAppContext) {
    use library_view::Filter;
    let (shell, cx) = open_library(cx);
    let asins = ["NEWBOOK001", "STARTED001", "FINISHED01"];
    let key = "f".repeat(64);
    let books = backend::books_directory(&key).unwrap();
    std::fs::create_dir_all(&books).unwrap();
    std::fs::write(books.join("STARTED001.m4b"), "").unwrap();
    shell.update(cx, |shell, _| {
        if let Account::Ready(library) = &mut shell.account {
            library.account_key = key;
            library.items = asins.map(|asin| sample_local_item(asin, asin)).to_vec();
            library.items[1].percent_complete = Some(40.);
            library.items[2].is_finished = Some(true);
        }
        shell.prefs.library_view = Default::default();
    });
    // The one in progress is the hero too.
    assert_eq!(listed(cx, &asins), asins);
    for (pick, left) in [
        (Filter::Unfinished, vec!["NEWBOOK001", "STARTED001"]),
        (Filter::NotDownloaded, vec!["NEWBOOK001"]),
        (Filter::Finished, vec!["FINISHED01"]),
        (Filter::Downloaded, vec![]),
        (Filter::InProgress, vec!["STARTED001"]),
    ] {
        shell.update(cx, |shell, cx| shell.toggle_filter(pick, cx));
        assert_eq!(listed(cx, &asins), left, "after {pick:?}");
    }
    // Going elsewhere and back keeps them.
    shell.update(cx, |shell, cx| {
        shell.open_book(audible::Asin::new("STARTED001").unwrap(), cx);
        shell.back(cx);
        assert!(shell.page == Page::Library);
    });
    assert_eq!(listed(cx, &asins), ["STARTED001"]);
}

/// The Library page keeps its place by the book at the top, whatever is above
/// the list.
#[gpui::test]
fn changing_the_cover_size_keeps_the_book_at_the_top(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    fill_library(&shell, cx, 400, true);
    shell.update(cx, |shell, _| {
        if let Account::Ready(library) = &mut shell.account {
            library.items[0].percent_complete = Some(40.);
        }
    });
    let draw = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.draw(cx).clear(cx));
    };
    draw(cx);
    shell.update(cx, |s, cx| {
        let middle = s.content_scroll().max_offset().y / 2.;
        s.content_scroll().set_offset(point(px(0.), -middle));
        cx.notify();
    });
    draw(cx);
    draw(cx);
    let edge = shell.read_with(cx, |s, _| s.content_scroll().bounds().top());
    let card = |cx: &mut VisualTestContext, index: usize| {
        cx.debug_bounds(format!("grid-GRIDBOOK{index:03}").leak())
    };
    let top = (1..399)
        .find(|n| card(cx, *n).is_some_and(|card| card.bottom() > edge))
        .unwrap();
    assert!(top > 100, "{top}");
    for side in [240., 96.] {
        shell.update(cx, |shell, cx| shell.set_cover_side(side, cx));
        // In the frame that changes, and once the page has caught up.
        for _ in 0..2 {
            draw(cx);
            let card = card(cx, top).expect("still on screen");
            assert!(
                card.top() < edge + px(1.) && card.bottom() > edge,
                "{card:?} at {side}"
            );
        }
    }
}

/// A control as a screen reader tells of it.
#[derive(Clone, Debug, PartialEq)]
struct Spoken {
    role: String,
    label: String,
    ticked: Option<bool>,
}

/// Everything with a label in the last frame, and the one with the focus.
fn spoken(cx: &mut VisualTestContext) -> (Vec<Spoken>, Option<Spoken>) {
    let json = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.debug_a11y_tree_json().unwrap()
    });
    let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
    let read = |node: &serde_json::Value| {
        let about = node.as_object()?.values().find(|v| v["role"].is_string())?;
        Some(Spoken {
            role: about["role"].as_str()?.into(),
            label: about["label"].as_str()?.into(),
            ticked: about["toggled"].as_str().map(|state| state == "True"),
        })
    };
    let nodes = tree["nodes"].as_object().unwrap();
    let focus = tree["gpui_focus"].as_str().and_then(|id| read(&nodes[id]));
    (nodes.values().filter_map(read).collect(), focus)
}

/// Presses Tab until the control called `label` has the focus.
fn tab_to(cx: &mut VisualTestContext, label: &str) {
    let found = (0..80).any(|_| {
        press_key(cx, "tab");
        spoken(cx).1.is_some_and(|focus| focus.label == label)
    });
    assert!(found, "Tab should reach {label}");
}

#[gpui::test]
fn the_filter_menu_stays_open_and_says_what_is_ticked(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    cx.simulate_accessibility_activation();
    let focus = |cx: &mut VisualTestContext| spoken(cx).1.unwrap();
    let row = |label: &str, ticked| Spoken {
        role: "MenuItemCheckBox".into(),
        label: label.into(),
        ticked: Some(ticked),
    };
    tab_to(cx, "Filter");
    press_key(cx, "enter");
    press_key(cx, "down");
    assert_eq!(focus(cx), row("Not started", false));
    for _ in 0..2 {
        press_key(cx, "down");
    }
    press_key(cx, "space");
    assert_eq!(focus(cx), row("Unfinished", true));
    // Another of the same kind takes its place. One of the other kind adds to it.
    press_key(cx, "down");
    press_key(cx, "enter");
    assert_eq!(focus(cx), row("Finished", true));
    press_key(cx, "down");
    press_key(cx, "enter");
    let (all, focused) = spoken(cx);
    assert_eq!(focused, Some(row("Downloaded", true)));
    let rows: Vec<_> = all
        .into_iter()
        .filter(|one| one.role == "MenuItemCheckBox")
        .collect();
    // No podcasts here, so no filter for them.
    assert_eq!(rows.len(), 6, "{rows:?}");
    assert!(rows.contains(&row("Unfinished", false)) && rows.contains(&row("Finished", true)));

    press_key(cx, "escape");
    assert_eq!(focus(cx).label, "Filter, Finished, Downloaded");
    let labels: Vec<_> = spoken(cx).0.into_iter().map(|one| one.label).collect();
    assert!(
        labels.contains(&"All books, 0 books".to_owned()),
        "{labels:?}"
    );

    // Each pill takes its filter off, and the keyboard goes on from there.
    tab_to(cx, "Remove Finished filter");
    press_key(cx, "enter");
    assert_eq!(focus(cx).label, "Remove Downloaded filter");
    press_key(cx, "enter");
    assert_eq!(focus(cx).label, "Filter");
    assert!(shell.read_with(cx, |s, _| s.library_filters.is_empty()));
}

/// Opens the menu of the book `asin` and picks `label` from it with the keyboard.
fn pick_from_menu(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    asin: &str,
    label: &str,
) -> bool {
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let at = point(px(300.), px(200.));
            shell.open_book_menu(audible::Asin::new(asin).unwrap(), at, window, cx);
        });
    });
    for _ in 0..12 {
        if spoken(cx).1.is_some_and(|focus| focus.label == label) {
            press_key(cx, "enter");
            return true;
        }
        press_key(cx, "down");
    }
    press_key(cx, "escape");
    false
}

fn labels(cx: &mut VisualTestContext) -> Vec<String> {
    spoken(cx).0.into_iter().map(|one| one.label).collect()
}

/// Three books in progress, last listened to first, and one not started. No other
/// test has them, as what's set aside is saved where every test reads it.
fn start_books(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> [&'static str; 4] {
    let asins = ["LOCALREAD1", "LOCALREAD2", "LOCALREAD3", "LOCALREAD4"];
    shell.update(cx, |shell, cx| {
        if let Account::Ready(library) = &mut shell.account {
            library.items = asins.map(|asin| sample_local_item(asin, asin)).to_vec();
            for (index, item) in library.items.iter_mut().take(3).enumerate() {
                item.percent_complete = Some(40.);
                let heard = 30 - index as i64;
                library.listened.insert(item.asin.to_string(), heard);
            }
        }
        shell.prefs.library_view = Default::default();
        shell.prefs.set_aside = Default::default();
        cx.notify();
    });
    asins
}

#[gpui::test]
fn a_book_taken_off_still_listening_comes_back_when_it_is_played(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    cx.simulate_accessibility_activation();
    let asins = start_books(&shell, cx);
    let remove = "Remove from Still listening";
    let hero =
        |cx: &mut VisualTestContext, asin: &str| labels(cx).contains(&format!("Open {asin}"));
    assert!(hero(cx, "LOCALREAD1"));
    assert!(!pick_from_menu(&shell, cx, "LOCALREAD4", remove));

    // The next one takes its place, and Undo puts it back.
    assert!(pick_from_menu(&shell, cx, "LOCALREAD1", remove));
    assert!(hero(cx, "LOCALREAD2"));
    assert!(labels(cx).contains(&"Removed. Play it to bring it back.".to_owned()));
    tab_to(cx, "Undo");
    press_key(cx, "enter");
    assert!(hero(cx, "LOCALREAD1"));
    assert!(!labels(cx).contains(&"Undo".to_owned()));

    // It stays in the library with its place, but not on the In progress page.
    assert!(pick_from_menu(&shell, cx, "LOCALREAD1", remove));
    assert!(!pick_from_menu(&shell, cx, "LOCALREAD1", remove));
    shell.update(cx, |shell, cx| {
        shell.toggle_filter(library_view::Filter::InProgress, cx)
    });
    assert_eq!(listed(cx, &asins), asins[..3]);
    shell.update(cx, |shell, _| {
        shell.page = Page::Progress;
        shell.prefs.library_view.grid = true;
    });
    assert_eq!(listed(cx, &asins), asins[1..3]);

    // Pausing it changes nothing. Playing it puts it back.
    shell.update(cx, |shell, cx| {
        shell.player = Some(loaded("LOCALREAD1"));
        shell.toggle_playback(cx);
    });
    assert_eq!(listed(cx, &asins), asins[1..3]);
    shell.update(cx, |shell, cx| shell.toggle_playback(cx));
    assert_eq!(listed(cx, &asins), asins[..3]);

    // With every one taken off, the page says so rather than list them.
    for asin in &asins[..3] {
        assert!(pick_from_menu(&shell, cx, asin, remove));
    }
    assert_eq!(listed(cx, &asins), [""; 0]);
}

#[gpui::test]
fn a_hidden_book_leaves_every_list_until_it_is_shown_again(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    cx.simulate_accessibility_activation();
    let asins = start_books(&shell, cx);
    shell.update(cx, |shell, _| {
        if let Account::Ready(library) = &mut shell.account {
            for item in &mut library.items {
                item.product.authors = serde_json::from_str(r#"[{"name": "One Writer"}]"#).unwrap();
            }
            library.items[3].is_finished = Some(true);
        }
        shell.prefs.library_view.grid = true;
        shell.browse_name = Some("One Writer".into());
    });
    let on = |cx: &mut VisualTestContext, page: Page| {
        shell.update(cx, |shell, cx| {
            shell.page = page;
            cx.notify();
        });
        listed(cx, &asins)
    };
    let has = |cx: &mut VisualTestContext, label: &str| labels(cx).iter().any(|one| one == label);

    // The finished one and the one in the hero.
    assert!(pick_from_menu(
        &shell,
        cx,
        "LOCALREAD4",
        "Hide from library"
    ));
    assert!(has(cx, "LOCALREAD4 is hidden"));
    assert!(pick_from_menu(
        &shell,
        cx,
        "LOCALREAD1",
        "Hide from library"
    ));
    assert!(has(cx, "Open LOCALREAD2"));
    assert_eq!(on(cx, Page::Library), asins[1..3]);
    assert_eq!(on(cx, Page::Progress), asins[1..3]);
    assert_eq!(on(cx, Page::AuthorBooks), asins[1..3]);
    assert_eq!(on(cx, Page::Finished), [""; 0]);
    on(cx, Page::Authors);
    assert!(has(cx, "One Writer, 2 books"));

    // Searching by name still finds it, and its menu says it's hidden.
    cx.update(|window, cx| {
        let search = shell.read(cx).library_search.clone();
        search.update(cx, |search, cx| search.set_value("localread1", window, cx));
    });
    assert_eq!(on(cx, Page::Search), ["LOCALREAD1"]);
    assert!(!pick_from_menu(
        &shell,
        cx,
        "LOCALREAD1",
        "Hide from library"
    ));

    // The end of the library leads to them.
    on(cx, Page::Library);
    tab_to(cx, "See 2 hidden books");
    press_key(cx, "enter");
    assert_eq!(listed(cx, &asins), ["LOCALREAD1", "LOCALREAD4"]);
    assert_eq!(spoken(cx).1.unwrap().label, "Filter, Hidden");
    assert!(!has(cx, "See 2 hidden books"));

    // Showing the last one again goes back to the whole library.
    tab_to(cx, "Show LOCALREAD1 again");
    press_key(cx, "enter");
    assert!(has(cx, "LOCALREAD1 is back in your library"));
    assert_eq!(listed(cx, &asins), ["LOCALREAD4"]);
    assert!(pick_from_menu(&shell, cx, "LOCALREAD4", "Show in library"));
    assert_eq!(listed(cx, &asins), asins);
    assert!(shell.read_with(cx, |shell, _| shell.library_filters.is_empty()));

    // With every one hidden the page says so, and how to get them back.
    for asin in asins {
        assert!(pick_from_menu(&shell, cx, asin, "Hide from library"));
    }
    assert_eq!(listed(cx, &asins), [""; 0]);
    assert!(has(cx, "See 4 hidden books"));
    tab_to(cx, "Undo");
    press_key(cx, "enter");
    assert_eq!(listed(cx, &asins), ["LOCALREAD4"]);
}

/// Clicks the book `asin` in Library's grid with `modifiers` held.
fn click_book(cx: &mut VisualTestContext, asin: &str, modifiers: gpui_kit::Modifiers) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let card = cx.debug_bounds(format!("grid-{asin}").leak()).unwrap();
    let at = card.origin + point(px(20.), px(20.));
    cx.simulate_click(at, modifiers);
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn command() -> gpui_kit::Modifiers {
    if cfg!(target_os = "macos") {
        gpui_kit::Modifiers::command()
    } else {
        gpui_kit::Modifiers::control()
    }
}

/// Four books no other test hides or finishes, all on screen.
fn open_four_books<'a>(
    cx: &'a mut TestAppContext,
    asins: [&'static str; 4],
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    let (shell, cx) = open_library(cx);
    cx.simulate_accessibility_activation();
    cx.simulate_resize(gpui_kit::size(px(1200.), px(1400.)));
    shell.update(cx, |shell, cx| {
        if let Account::Ready(library) = &mut shell.account {
            library.items = asins.map(|asin| sample_local_item(asin, asin)).to_vec();
        }
        shell.prefs.library_view = Default::default();
        shell.prefs.set_aside = Default::default();
        cx.notify();
    });
    (shell, cx)
}

#[gpui::test]
fn several_books_are_picked_by_clicking_and_escape_lets_them_go(cx: &mut TestAppContext) {
    let asins = ["LOCALPICK1", "LOCALPICK2", "LOCALPICK3", "LOCALPICK4"];
    let (shell, cx) = open_four_books(cx, asins);
    let picked = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |shell, _| {
            asins.map(|asin| shell.is_selected(&audible::Asin::new(asin).unwrap()))
        })
    };
    let has = |cx: &mut VisualTestContext, label: &str| labels(cx).iter().any(|one| one == label);

    // Command-click starts, then a plain click adds and drops, and Shift takes what's between.
    click_book(cx, asins[0], command());
    assert_eq!(picked(cx), [true, false, false, false]);
    assert!(has(cx, "1 selected"));
    click_book(cx, asins[1], Default::default());
    click_book(cx, asins[1], Default::default());
    assert_eq!(picked(cx), [true, false, false, false]);
    click_book(cx, asins[3], gpui_kit::Modifiers::shift());
    assert_eq!(picked(cx), [true, true, true, true]);
    assert!(shell.read_with(cx, |shell, _| shell.page == Page::Library));

    // A menu open above the page takes the first Escape.
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let book = audible::Asin::new(asins[0]).unwrap();
            shell.open_book_menu(book, point(px(300.), px(200.)), window, cx);
        });
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    press_key(cx, "escape");
    assert!(shell.read_with(cx, |shell, _| shell.selecting()));
    press_key(cx, "escape");
    assert_eq!(picked(cx), [false; 4]);

    // The circle does the same without a key, and dropping the last one ends it.
    let circle = cx.debug_bounds("select-LOCALPICK3").unwrap();
    cx.simulate_click(circle.center(), Default::default());
    assert_eq!(picked(cx), [false, false, true, false]);
    click_book(cx, asins[2], Default::default());
    assert!(shell.read_with(cx, |shell, _| !shell.selecting()));

    // Another page, and it's over.
    assert!(pick_from_menu(&shell, cx, asins[1], "Select"));
    assert!(shell.read_with(cx, |shell, _| shell.selecting()));
    shell.update(cx, |shell, cx| {
        shell.page = Page::Progress;
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    shell.update(cx, |shell, _| shell.page = Page::Library);
    assert_eq!(picked(cx), [false; 4]);

    // A plain click opens the book again.
    click_book(cx, asins[1], Default::default());
    assert!(shell.read_with(cx, |shell, _| shell.page == Page::Book));
}

#[gpui::test]
fn picked_books_are_hidden_and_finished_together_and_undo_takes_all_back(cx: &mut TestAppContext) {
    let asins = ["LOCALMANY1", "LOCALMANY2", "LOCALMANY3", "LOCALMANY4"];
    let (shell, cx) = open_four_books(cx, asins);
    let has = |cx: &mut VisualTestContext, label: &str| labels(cx).iter().any(|one| one == label);
    let finished = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |shell, _| match &shell.account {
            Account::Ready(library) => library.items.iter().filter(|i| book_finished(i)).count(),
            _ => 0,
        })
    };

    click_book(cx, asins[1], command());
    click_book(cx, asins[2], Default::default());
    tab_to(cx, "Hide");
    press_key(cx, "enter");
    assert!(has(cx, "2 books hidden"));
    assert!(shell.read_with(cx, |shell, _| !shell.selecting()));
    assert_eq!(listed(cx, &asins), [asins[0], asins[3]]);
    tab_to(cx, "Undo");
    press_key(cx, "enter");
    assert_eq!(listed(cx, &asins), asins);

    // Select all takes what the filters show, and Show again is there for hidden books.
    click_book(cx, asins[0], command());
    click_book(cx, asins[1], Default::default());
    tab_to(cx, "Hide");
    press_key(cx, "enter");
    shell.update(cx, |shell, cx| {
        shell.toggle_filter(library_view::Filter::Hidden, cx)
    });
    click_book(cx, asins[0], command());
    tab_to(cx, "Select all");
    press_key(cx, "enter");
    assert!(has(cx, "2 selected") && has(cx, "Clear") && !has(cx, "Hide"));
    tab_to(cx, "Show again");
    press_key(cx, "enter");
    assert!(has(cx, "2 books are back in your library"));
    assert_eq!(listed(cx, &asins), asins);

    // One of them is finished already, so only the others change and come back.
    shell.update(cx, |shell, _| {
        if let Account::Ready(library) = &mut shell.account {
            library.items[3].is_finished = Some(true);
        }
    });
    click_book(cx, asins[3], command());
    assert!(has(cx, "Mark as unfinished"));
    tab_to(cx, "Select all");
    press_key(cx, "enter");
    tab_to(cx, "Mark as finished");
    press_key(cx, "enter");
    assert!(has(cx, "3 books marked as finished"));
    assert_eq!(finished(cx), 4);
    tab_to(cx, "Undo");
    press_key(cx, "enter");
    assert_eq!(finished(cx), 1);
}

/// The line that leads to hidden books is below the whole library, so the page has
/// to go back up for them.
#[gpui::test]
fn hidden_books_show_from_the_top(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    fill_library(&shell, cx, 3000, true);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    shell.update(cx, |shell, cx| {
        let Account::Ready(library) = &shell.account else {
            unreachable!()
        };
        let key = library.account_key.clone();
        for item in &library.items[..1500] {
            shell.prefs.set_aside.set_hidden(&key, &item.asin, true);
        }
        let end = shell.content_scroll().max_offset().y;
        shell.content_scroll().set_offset(point(px(0.), -end));
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let line = cx.debug_bounds("see-hidden").unwrap();
    cx.simulate_click(line.center(), Default::default());
    assert!(shell.read_with(cx, |shell, _| shell.lists_hidden()));
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
        window.draw(cx).clear(cx);
    });
    let page = shell.read_with(cx, |shell, _| shell.content_scroll().bounds());
    let first = cx.debug_bounds("grid-GRIDBOOK000").unwrap();
    assert!(page.contains(&first.origin), "{first:?} in {page:?}");
}

/// Windows and Linux screens are often at 125% or 150%, where each cover's width
/// is rounded to whole pixels by itself.
#[gpui::test]
fn every_row_of_covers_is_full_at_any_display_scale(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    fill_library(&shell, cx, 24, true);
    for scale in [1., 1.25, 1.5, 1.75, 2.] {
        cx.simulate_scale_factor_change(scale);
        for width in (760..1500).step_by(37) {
            cx.simulate_resize(gpui_kit::size(px(width as f32), px(800.)));
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let columns = cx.update(|window, cx| shell.read(cx).grid_columns(window).0);
            let top = |cx: &mut VisualTestContext, index: usize| {
                let selector: &'static str = format!("grid-GRIDBOOK{index:03}").leak();
                cx.debug_bounds(selector).unwrap().top()
            };
            let first = top(cx, 0);
            assert_eq!(top(cx, columns - 1), first, "{width} wide at {scale}x");
            // Rows are placed by the height a card is expected to have.
            let card = cx.debug_bounds("grid-GRIDBOOK000").unwrap().size.height;
            let gap = cx.update(|window, _| window.pixel_snap(px(26.)));
            let next = top(cx, columns) - first - gap;
            assert!(
                (next - card).abs() < px(0.01),
                "{width} wide at {scale}x: {next:?} for a card {card:?} high"
            );
        }
    }
}

/// Only the books near the screen are built, until someone uses the keyboard.
#[gpui::test]
fn a_long_library_builds_the_books_near_the_screen(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    let draw = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.draw(cx).clear(cx));
    };
    let built = |cx: &mut VisualTestContext, index: usize| {
        cx.debug_bounds(format!("grid-GRIDBOOK{index:03}").leak())
            .is_some()
    };
    fill_library(&shell, cx, 3000, true);
    cx.simulate_mouse_move(point(px(5.), px(5.)), None, Default::default());
    draw(cx);
    assert!(built(cx, 0) && !built(cx, 200) && built(cx, 2999));
    let count = (0..3000).filter(|n| built(cx, *n)).count();
    assert!(count < 100, "{count} of 3000 books built");

    // Scrolling builds the ones it reaches and drops the ones it left.
    let all = shell.read_with(cx, |s, _| s.content_scroll().max_offset().y);
    shell.update(cx, |s, cx| {
        s.content_scroll().set_offset(point(px(0.), -all / 2.));
        cx.notify();
    });
    draw(cx);
    assert!(built(cx, 1500) && !built(cx, 60));

    // A key press alone, such as Space to play, doesn't build the rest.
    press_key(cx, "space");
    draw(cx);
    assert!(built(cx, 1500) && !built(cx, 60));
}

/// Tab and the arrow keys go through a long list as if every row were built.
#[gpui::test]
fn the_keyboard_reaches_every_book_in_a_long_library(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    let draw = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.draw(cx).clear(cx));
    };
    for grid in [true, false] {
        fill_library(&shell, cx, 400, grid);
        shell.update(cx, |shell, _| shell.scroll_to_top());
        cx.update(|window, cx| window.blur(cx));
        draw(cx);
        let tab_to = |cx: &mut VisualTestContext, index: usize, most: usize| {
            let asin = format!("GRIDBOOK{index:03}");
            (0..most).any(|_| {
                press_key(cx, "tab");
                draw(cx);
                focused(&shell, cx, &asin)
            })
        };
        // Tab visits the books in order, well past the ones on screen.
        assert!(tab_to(cx, 0, 40), "grid {grid}");
        for index in 1..120 {
            assert!(tab_to(cx, index, 5), "book {index}, grid {grid}");
        }

        // On one of a book's buttons, scrolled out of sight, then on to the next.
        press_key(cx, "tab");
        draw(cx);
        shell.update(cx, |s, cx| {
            let end = s.content_scroll().max_offset().y;
            s.content_scroll().set_offset(point(px(0.), -end));
            cx.notify();
        });
        cx.simulate_mouse_move(point(px(5.), px(5.)), None, Default::default());
        draw(cx);
        draw(cx);
        assert!(tab_to(cx, 120, 5), "after scrolling away, grid {grid}");

        // End goes to the last book, and Shift-Tab back from it.
        press_key(cx, "end");
        draw(cx);
        assert!(focused(&shell, cx, "GRIDBOOK399"), "grid {grid}");
        let back = (0..5).any(|_| {
            press_key(cx, "shift-tab");
            draw(cx);
            focused(&shell, cx, "GRIDBOOK398")
        });
        assert!(back, "grid {grid}");
    }
}

/// A page lays out every cover, but only those near the screen are loaded.
#[gpui::test]
fn a_long_library_only_loads_the_covers_near_the_screen(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    let covers = std::env::temp_dir().join(format!("better-audible-covers-{}", std::process::id()));
    std::fs::create_dir_all(&covers).unwrap();
    shell.update(cx, |shell, _| {
        let ids = (0..200).map(|n| format!("GRIDBOOK{n:03}"));
        let books = ids.clone().map(|id| sample_local_item(&id, &id));
        if let Account::Ready(library) = &mut shell.account {
            library.items = books.collect();
        }
        for id in ids {
            let path = covers.join(format!("{id}.png"));
            image::RgbImage::new(4, 4).save(&path).unwrap();
            shell.covers.insert(audible::Asin::new(id).unwrap(), path);
        }
        shell.prefs.library_view = Default::default();
    });
    cx.simulate_resize(gpui_kit::size(px(1200.), px(800.)));
    let draw = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    };
    draw(cx);
    let on_opening = cx.update(|_, cx| ui::components::covers_in_memory(cx));
    assert!((10..80).contains(&on_opening), "{on_opening} covers loaded");

    // The ones scrolled to are loaded as they come near.
    cx.simulate_event(gpui_kit::ScrollEvent {
        position: point(px(700.), px(500.)),
        delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-3000.))),
        ..Default::default()
    });
    draw(cx);
    let after = cx.update(|_, cx| ui::components::covers_in_memory(cx));
    assert!(after > on_opening && after < 160, "{after} covers loaded");
    std::fs::remove_dir_all(covers).unwrap();
}

/// Half of a small Windows screen is under 800 wide.
#[gpui::test]
fn search_stays_clear_of_the_window_buttons_in_a_narrow_window(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    let controls = if cfg!(target_os = "macos") { 0. } else { 138. };
    for page in [Page::Library, Page::OnThisMac, Page::NewReleases] {
        shell.update(cx, |shell, _| shell.page = page);
        for width in [630., 700., 800., 1062.] {
            cx.simulate_resize(gpui_kit::size(px(width + controls), px(700.)));
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let search = cx.debug_bounds("toolbar-search").unwrap();
            assert!(search.right() <= px(width - 28.), "{width}: {search:?}");
            assert!(search.size.width >= px(160.), "{width}: {search:?}");
        }
        assert_eq!(
            cx.debug_bounds("toolbar-search").unwrap().size.width,
            px(320.)
        );
    }
}

#[gpui::test]
fn the_view_menu_changes_layout_and_size_and_stays_open(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    shell.update(cx, |shell, cx| {
        shell.prefs.library_view = library_view::LibraryView {
            home_list: true,
            ..Default::default()
        };
        cx.notify();
    });
    let redraw = |cx: &mut VisualTestContext| {
        for _ in 0..2 {
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
    };
    redraw(cx);
    // Just left of the search field, which leaves room for the window's own
    // buttons where the app draws them.
    let controls = if cfg!(target_os = "macos") { 0. } else { 138. };
    let width = cx.update(|window, _| f32::from(window.viewport_size().width)) - controls;
    let button = point(px(width - 28. - 320. - 12. - 20.), px(26.));
    cx.simulate_click(button, gpui_kit::Modifiers::none());
    redraw(cx);
    let view = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, _| (s.shows_grid(), s.prefs.library_view.cover_side))
    };
    assert_eq!(view(cx), (false, 144));
    for key in ["down", "enter"] {
        press_key(cx, key);
    }
    assert_eq!(view(cx), (true, 144));
    // Still open: Tab goes on to the slider.
    let resized = (0..4).any(|_| {
        press_key(cx, "tab");
        press_key(cx, "end");
        view(cx).1 == 240
    });
    assert!(resized, "Tab should reach the cover size slider");

    // Reset puts the usual size back.
    let reset = (0..6).any(|_| {
        press_key(cx, "tab");
        press_key(cx, "enter");
        view(cx).1 == 144
    });
    assert!(reset, "Tab should reach Reset");
    shell.update(cx, |shell, cx| {
        shell.prefs.library_view.cover_side = 240;
        cx.notify();
    });
    redraw(cx);

    // The knob hangs past the slider's end, and can be grabbed there too.
    for (from_right, size) in [(true, 96), (false, 240)] {
        let slider = cx.debug_bounds("cover-size-grab").unwrap();
        let (right, left) = (slider.right() - px(2.), slider.left() + px(2.));
        let (from, to) = if from_right {
            (right, left)
        } else {
            (left, right)
        };
        let y = slider.center().y;
        let (button, none) = (gpui_kit::MouseButton::Left, gpui_kit::Modifiers::none());
        cx.simulate_mouse_down(point(from, y), button, none);
        cx.simulate_mouse_move(point(to, y), button, none);
        cx.simulate_mouse_up(point(to, y), button, none);
        redraw(cx);
        assert_eq!(view(cx).1, size, "dragged from {from:?} to {to:?}");
    }

    // A drag goes on when the pointer leaves the slider.
    let menu_right = width - 28. - 320. - 12.;
    let slider_y = (90..230).step_by(4).find(|y| {
        let at = point(px(menu_right - 110.), px(*y as f32));
        cx.simulate_mouse_down(at, gpui_kit::MouseButton::Left, gpui_kit::Modifiers::none());
        redraw(cx);
        view(cx).1 != 240
    });
    assert!(
        slider_y.is_some(),
        "the slider should be under List and Grid"
    );
    let far = point(px(menu_right - 400.), px(500.));
    cx.simulate_mouse_move(
        far,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::none(),
    );
    redraw(cx);
    assert_eq!(view(cx), (true, 96));
    cx.simulate_mouse_up(
        far,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::none(),
    );
    cx.simulate_mouse_move(
        point(px(menu_right - 60.), px(500.)),
        None,
        gpui_kit::Modifiers::none(),
    );
    assert_eq!(view(cx), (true, 96));
}

#[gpui::test]
fn explore_switches_picks_and_pages_through_a_row(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    let books = |name: &str, count: usize| -> Vec<audible::models::Product> {
        (0..count)
            .map(|n| {
                serde_json::from_value(serde_json::json!({
                    "asin": format!("{name}{n}"), "title": format!("{name} {n}"),
                }))
                .unwrap()
            })
            .collect()
    };
    let picks = books("PICK", 5)
        .into_iter()
        .map(|product| audible::api::home::Pick {
            reason: "Based on your listening".into(),
            product,
        })
        .collect();
    shell.update(cx, |shell, cx| {
        shell.explore_feed = Some(backend::ExploreFeed::new(
            audible::api::home::HomeFeed {
                picks,
                new_releases: books("NEW", 20),
                popular: books("POPULAR", 2),
                best_sellers: Vec::new(),
            },
            Vec::new(),
            "english",
            None,
        ));
        shell.page = Page::Explore;
        cx.notify();
    });
    let draw = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    };
    draw(cx);
    let shown = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |shell, _| {
            shell.explore_pick().unwrap().product.asin.to_string()
        })
    };
    assert_eq!(shown(cx), "PICK0");
    // The last small cover, at the banner's bottom right.
    let width = cx.update(|window, _| f32::from(window.viewport_size().width));
    let last_pick = point(px(width - 36. - 28. - 26.), px(52. + 24. + 28. + 158.));
    cx.simulate_click(last_pick, gpui_kit::Modifiers::none());
    draw(cx);
    assert_eq!(shown(cx), "PICK4");

    let scrolled =
        |cx: &mut VisualTestContext| shell.read_with(cx, |shell, _| shell.explore_shelves[0].at());
    assert_eq!(scrolled(cx), 0.);
    let more = point(px(width - 36. - 14.), px(52. + 24. + 240. + 36. + 14.));
    cx.simulate_click(more, gpui_kit::Modifiers::none());
    draw(cx);
    std::thread::sleep(std::time::Duration::from_millis(450));
    draw(cx);
    let screenful = scrolled(cx);
    assert!(screenful > 300., "More should bring in the next covers");
    // The wheel goes on scrolling the page, not the row under the pointer.
    cx.simulate_event(gpui_kit::ScrollEvent {
        position: point(px(width / 2.), px(450.)),
        delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-120.))),
        ..Default::default()
    });
    draw(cx);
    assert_eq!(scrolled(cx), screenful);
}

#[gpui::test]
fn explore_is_fetched_again_after_part_of_it_was_missing(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    let feed = |asin: &str, complete: bool| {
        let book = serde_json::json!({"asin": asin, "title": asin});
        let home = audible::api::home::HomeFeed {
            new_releases: vec![serde_json::from_value(book).unwrap()],
            ..Default::default()
        };
        let mut feed = backend::ExploreFeed::new(home, Vec::new(), "english", None);
        feed.complete = complete;
        feed
    };
    let shown = |shell: &Shell| shell.explore_pick().unwrap().product.asin.to_string();
    shell.update(cx, |shell, cx| {
        // Better than nothing, but not recent enough to leave for an hour.
        shell.receive_explore(feed("PART", false), cx);
        assert_eq!(shown(shell), "PART");
        assert!(shell.explore_fetched.is_none());
        shell.receive_explore(feed("WHOLE", true), cx);
        assert_eq!(shown(shell), "WHOLE");
        assert!(shell.explore_fetched.is_some());
        shell.explore_fetched = None;
        shell.receive_explore(feed("PART", false), cx);
        assert_eq!(shown(shell), "WHOLE");
        assert!(shell.explore_fetched.is_none());
    });
}

#[gpui::test]
fn newer_books_wait_while_explore_is_being_looked_through(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    let feed = |asin: &str, warning: Option<&str>| {
        let book = serde_json::json!({"asin": asin, "title": asin});
        backend::ExploreFeed::new(
            audible::api::home::HomeFeed {
                new_releases: vec![serde_json::from_value(book).unwrap()],
                ..Default::default()
            },
            Vec::new(),
            "english",
            warning.map(str::to_owned),
        )
    };
    let shown = |shell: &Shell| shell.explore_pick().unwrap().product.asin.to_string();
    shell.update(cx, |shell, cx| {
        shell.receive_explore(feed("SAVED", None), cx);
        shell.receive_explore(feed("NEWER", None), cx);
        assert_eq!(shown(shell), "NEWER");
        // Part of a page doesn't replace a whole one.
        shell.receive_explore(
            feed("PARTIAL", Some("Genres are unavailable right now.")),
            cx,
        );
        assert_eq!(shown(shell), "NEWER");
        // Scrolled down: it stays as it is until Explore is opened again.
        shell.scrolls[Page::Explore as usize].set_offset(point(px(0.), px(-200.)));
        shell.receive_explore(feed("LATEST", None), cx);
        assert_eq!(shown(shell), "NEWER");
        // Coming back to the app leaves the page alone too.
        shell.refresh_explore(cx);
        assert_eq!(shown(shell), "NEWER");
        shell.load_explore(cx);
        assert_eq!(shown(shell), "LATEST");
    });
}

#[gpui::test]
fn a_pdf_page_fits_its_area_and_finds_the_character_clicked_at_any_zoom(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    cx.simulate_resize(size(gpui_kit::px(1000.), gpui_kit::px(800.)));
    for zoom in [1., 1.5, 0.7] {
        ui::scale::set_scale(zoom);
        shell.update(cx, |shell, cx| {
            // Ten rows of ten characters, filling a square page.
            let text = (0..100)
                .map(|at| {
                    let (row, column) = ((at / 10) as f32, (at % 10) as f32);
                    pdf::Glyph('a', [column / 10., row / 10., 0.1, 0.1])
                })
                .collect();
            shell.book_pdf = Some(BookPdf {
                asin: audible::Asin::new("LOCALBOOK1").unwrap(),
                title: "Dune".into(),
                file: None,
                pages: vec![pdf::Page {
                    path: "/nonexistent.png".into(),
                    width: 1000,
                    height: 1000,
                }],
                list: gpui_kit::ListState::new(1, gpui_kit::ListAlignment::Top, px(600.)),
                page: Default::default(),
                error: None,
                zoom: 1.,
                sharp: None,
                sharp_requested: false,
                area_width: Default::default(),
                text: std::rc::Rc::new(vec![text]),
                selection: None,
                selecting: None,
            });
            shell.page = Page::BookPdf;
            cx.notify();
        });
        for _ in 0..3 {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
        }
        let (item, area, page) = shell.read_with(cx, |shell, _| {
            let view = shell.book_pdf.as_ref().unwrap();
            (
                view.list.bounds_for_item(0).unwrap(),
                view.list.viewport_bounds().size.width,
                px(crate::shell::pdf_page_width(view)),
            )
        });
        assert!(page <= area, "at {zoom} the page is {page:?} in {area:?}");
        let corner = point(item.origin.x + (item.size.width - page) / 2., item.origin.y);
        shell.update(cx, |shell, cx| {
            shell.pdf_press(corner + point(page * 0.25, page * 0.25), 1, cx)
        });
        let clicked = shell.read_with(cx, |shell, _| shell.book_pdf.as_ref().unwrap().selection);
        assert_eq!(clicked.unwrap().0.index, 22, "at {zoom}");
    }
}

#[gpui::test]
fn the_interface_zooms_from_the_keyboard_while_search_has_focus(cx: &mut TestAppContext) {
    let (shell, cx) = open_library(cx);
    cx.update(|_, cx| cx.set_global(MainShell(shell.downgrade())));
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        let search = shell.read(cx).library_search.clone();
        window.focus(&gpui_kit::Focusable::focus_handle(&search, cx), cx);
        window.draw(cx).clear(cx);
    });
    cx.dispatch_action(ReadAlongLarger);
    assert_eq!(ui::scale::scale(), 1.1);
    cx.dispatch_action(ResetZoom);
    assert_eq!(ui::scale::scale(), 1.);
}

#[gpui::test]
fn a_tracker_connects_from_settings_and_hears_of_a_finished_book(cx: &mut TestAppContext) {
    use reading_log::Tracker;
    use views::trackers::{Sheet, Stage};

    let world = crate::trackers::tests::World::new();
    let (shell, cx) = open_library(cx);
    cx.cx.executor().allow_parking();
    shell.update(cx, |shell, _| {
        shell.reading_log = Some(world.log.clone());
        shell.page = Page::Settings;
    });
    let at_trackers = |shell: &Shell| matches!(shell.log_view.sheet, Some(Sheet::Trackers));
    let draw = |cx: &mut VisualTestContext| cx.update(|window, cx| window.draw(cx).clear(cx));
    let asks = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |shell, _| match &shell.log_view.sheet {
            Some(Sheet::Connect { stage, problem, .. }) => {
                (matches!(stage, Stage::Asking), problem.is_some())
            }
            _ => panic!("nothing is being connected"),
        })
    };

    // Every tracker asks for what it needs, and Escape closes the question.
    for tracker in Tracker::ALL {
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.open_tracker(tracker, window, cx));
        });
        draw(cx);
        assert_eq!(asks(cx), (true, false));
        if matches!(tracker, Tracker::Literal | Tracker::BookOrbit) {
            press_key(cx, "enter");
            assert_eq!(asks(cx), (true, true), "nothing was typed");
        }
        press_key(cx, "escape");
        assert!(shell.read_with(cx, |shell, _| at_trackers(shell)));
        draw(cx);
        press_key(cx, "escape");
        assert!(shell.read_with(cx, |shell, _| shell.log_view.sheet.is_none()));
    }

    // Hardcover opens in the browser, and the answer from there goes back to the trackers.
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open_tracker(Tracker::Hardcover, window, cx);
            shell.connect_tracker(window, cx);
        });
    });
    cx.run_until_parked();
    draw(cx);
    let page = cx.opened_url().expect("the page opened");
    let state = page
        .split("state=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap();
    world.browse(&page, &format!("code=yes&state={state}"));
    // The browser can have its page a moment before the app hears of it.
    for _ in 0..200 {
        shell.update(cx, |shell, cx| shell.tick_reading_log(cx));
        if shell.read_with(cx, |shell, _| at_trackers(shell)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    shell.read_with(cx, |shell, _| {
        assert!(at_trackers(shell));
        let said = shell.download_notice.as_deref();
        assert_eq!(said, Some("Connected to Hardcover."));
    });

    // Marking a book as finished tells Hardcover, which has it as 3, Read.
    let dune = audible::Asin::new("LOCALBOOK1").unwrap();
    shell.update(cx, |shell, cx| shell.set_finished(dune.clone(), true, cx));
    assert_eq!(world.statuses(1), [3]);
    shell.read_with(cx, |shell, _| assert_eq!(shell.shelf_books().len(), 1));

    // It is listed once, and can be called a different book or not logged at all.
    for _ in 0..100 {
        if !world.log.state().books.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(world.log.state().books.len(), 1);
    shell.update(cx, |shell, _| shell.log_view.sheet = Some(Sheet::Books));
    draw(cx);
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.ask_which_book(Tracker::Hardcover, "LOCALBOOK1".into(), window, cx);
        });
    });
    cx.run_until_parked();
    draw(cx);
    shell.read_with(cx, |shell, _| match &shell.log_view.sheet {
        Some(Sheet::WhichBook {
            found: Some(Ok(books)),
            ..
        }) => assert_eq!(books[0].title, "Dune"),
        _ => panic!("nothing was found"),
    });
    press_key(cx, "escape");
    let at_books = |shell: &Shell| matches!(shell.log_view.sheet, Some(Sheet::Books));
    assert!(shell.read_with(cx, |shell, _| at_books(shell)));

    // One switch keeps it from every tracker, and the book stays in the list.
    shell.update(cx, |shell, cx| {
        assert_eq!(shell.is_logged(&dune), Some(true));
        shell.log_book("LOCALBOOK1", false, cx);
        assert_eq!(shell.is_logged(&dune), Some(false));
    });
    draw(cx);
    assert_eq!(world.log.state().books.len(), 1);
}
