//! A scripted walk through the app for memory measurements (debug builds only).
//!
//! `BETTER_AUDIBLE_TOUR=1` visits each page and then plays a silent file from
//! `BETTER_AUDIBLE_TOUR_AUDIO` in the player and the mini player. It prints a
//! `TOUR <state>` line once each state has settled, so a script can read the
//! process footprint at that moment (see `tools/measure-memory.sh`).
use crate::*;

const SETTLE: std::time::Duration = std::time::Duration::from_secs(4);

/// `BETTER_AUDIBLE_IMPORT_DEMO` runs imports in an invisible window, for
/// screenshots of On this Mac: scenarios are separated by `;`, the paths of
/// one by `|`, and an empty scenario is the page before any import.
/// `hover:<path>` drags a file over the window without dropping it (a drop
/// would bring the app to the front), `page:<name>` shows another page, and
/// `signed-out` and `own-files` leave the stand-in Audible account. A home
/// folder that chose own files before starts there.
/// It prints `DEMO <n>` once each has settled. Run it with HOME set
/// to a scratch folder, so the imports don't touch the real library.
fn import_demo(handle: gpui_kit::WindowHandle<Root>, cx: &mut gpui_kit::App) {
    let Ok(scenarios) = std::env::var("BETTER_AUDIBLE_IMPORT_DEMO") else {
        return;
    };
    let shell = handle.update(cx, |root, window, _| {
        ghost(window);
        root.view().clone().downcast::<Shell>().ok()
    });
    let Ok(Some(shell)) = shell else {
        eprintln!("DEMO failed: no app view");
        return;
    };
    cx.spawn(async move |cx| {
        let executor = cx.background_executor().clone();
        let wait = |ms: u64| executor.timer(std::time::Duration::from_millis(ms));
        wait(1500).await;
        shell.update(cx, |shell, cx| {
            if shell.prefs.own_files {
                return;
            }
            shell.account = Account::Ready(backend::Library {
                items: Vec::new(),
                marketplace: "us".into(),
                account_key: "d".repeat(64),
                offline: true,
                listened: Default::default(),
                episodes: Default::default(),
            });
            shell.reload_local_books(cx);
            shell.page = Page::OnThisMac;
            cx.notify();
        });
        let drag = |event: gpui_kit::FileDropEvent, cx: &mut gpui_kit::AsyncApp| {
            let _ = handle.update(cx, |_, window, cx| {
                window.dispatch_event(gpui_kit::PlatformInput::FileDrop(event), cx);
            });
        };
        let position = point(px(500.), px(300.));
        for (n, scenario) in scenarios.split(';').enumerate() {
            match scenario {
                "signed-out" => shell.update(cx, |shell, cx| shell.connect_audible(cx)),
                "own-files" => shell.update(cx, |shell, cx| shell.use_own_files(cx)),
                _ => {}
            }
            if let Some(name) = scenario.strip_prefix("page:") {
                shell.update(cx, |shell, cx| {
                    shell.page = match name {
                        "library" => Page::Library,
                        "all" => Page::AllBooks,
                        "progress" => Page::Progress,
                        "settings" => Page::Settings,
                        _ => Page::OnThisMac,
                    };
                    cx.notify();
                });
            }
            let hover = scenario.strip_prefix("hover:");
            let paths: Vec<std::path::PathBuf> = hover
                .unwrap_or(scenario)
                .split('|')
                // Commands aren't paths.
                .filter(|path| path.starts_with('/'))
                .map(Into::into)
                .collect();
            if !paths.is_empty() {
                if hover.is_some() {
                    // Right after typing, which GPUI's own drops ignore.
                    let _ = cx.update_window(handle.into(), |_, window, cx| {
                        let key = gpui_kit::KeyDownEvent {
                            keystroke: gpui_kit::Keystroke::parse("down").unwrap_or_default(),
                            is_held: false,
                            prefer_character_input: false,
                        };
                        window.dispatch_event(gpui_kit::PlatformInput::KeyDown(key), cx);
                    });
                    let paths = gpui_kit::ExternalPaths(paths.into_iter().collect());
                    drag(gpui_kit::FileDropEvent::Entered { position, paths }, cx);
                } else {
                    shell.update(cx, |shell, cx| shell.import_local_books(paths, cx));
                }
                while shell.update(cx, |shell, _| {
                    matches!(shell.import, crate::library::LocalImport::Reading)
                }) {
                    wait(200).await;
                }
            }
            // Covers load once drawn.
            wait(2500).await;
            println!("DEMO {n}");
            wait(2500).await;
            if hover.is_some() {
                drag(gpui_kit::FileDropEvent::Exited, cx);
            }
        }
        println!("DEMO done");
        shell.update(cx, |_, cx| cx.quit());
    })
    .detach();
}

pub(crate) fn start(handle: gpui_kit::WindowHandle<Root>, cx: &mut gpui_kit::App) {
    import_demo(handle, cx);
    if std::env::var_os("BETTER_AUDIBLE_TOUR").is_none() {
        return;
    }
    // GPUI stops drawing a fully covered window, and covers load only when
    // drawn: keep the window on top but invisible and click-through.
    let shell = handle.update(cx, |root, window, _| {
        ghost(window);
        root.view().clone().downcast::<Shell>().ok()
    });
    let Ok(Some(shell)) = shell else {
        eprintln!("TOUR failed: no app view");
        return;
    };
    cx.spawn(async move |cx| {
        let executor = cx.background_executor().clone();
        let wait = |seconds: u64| executor.timer(std::time::Duration::from_secs(seconds));
        // Wait for the library and its covers, as a user would after launch.
        for _ in 0..120 {
            wait(1).await;
            let ready = shell.update(cx, |shell, _| {
                matches!(shell.account, Account::Ready(_)) && shell.covers_pending.is_empty()
            });
            if ready {
                break;
            }
        }
        wait(SETTLE.as_secs() * 2).await;
        let (ready, books, covers) = shell.update(cx, |shell, _| match &shell.account {
            Account::Ready(library) => (true, library.items.len(), shell.covers.len()),
            _ => (false, 0, shell.covers.len()),
        });
        eprintln!("tour: ready {ready}, {books} books, {covers} covers");
        println!("TOUR launch");

        let pages = [
            (Page::AllBooks, "all-books"),
            (Page::Progress, "in-progress"),
            (Page::Explore, "explore"),
            (Page::Finished, "finished"),
            (Page::Authors, "authors"),
            (Page::Series, "series"),
            (Page::Settings, "settings"),
            (Page::Library, "home"),
        ];
        for (page, name) in pages {
            shell.update(cx, |shell, cx| {
                shell.page = page;
                if page == Page::Explore {
                    shell.load_explore(cx);
                }
                cx.notify();
            });
            wait(if page == Page::Explore {
                10
            } else {
                SETTLE.as_secs()
            })
            .await;
            println!("TOUR page {name}");
        }
        wait(10).await;
        println!("TOUR idle-after-pages");

        let Some(audio) = std::env::var_os("BETTER_AUDIBLE_TOUR_AUDIO") else {
            println!("TOUR done");
            return;
        };
        let started = shell.update(cx, |shell, cx| {
            let asin = audible::Asin::new("SMOKETEST")?;
            if let Some(cover) = std::env::var_os("BETTER_AUDIBLE_TOUR_COVER") {
                shell.covers.insert(asin.clone(), cover.into());
            } else if let Some(cover) = shell.covers.values().next().cloned() {
                shell.covers.insert(asin.clone(), cover);
            }
            // `BETTER_AUDIBLE_TOUR_DOCK=1` or `0` sets the Dock cover for this
            // run only, to compare its cost; the saved setting is untouched.
            if let Some(dock) = std::env::var_os("BETTER_AUDIBLE_TOUR_DOCK") {
                shell.prefs.dock_cover = dock == "1";
            }
            let player = player::Player::open(std::path::Path::new(&audio))?;
            player.play()?;
            shell.player = Some(ActivePlayer {
                asin,
                account_key: "0".repeat(64),
                title: "Test audio".into(),
                player: player.into(),
                was_playing: true,
                chapters: Vec::new(),
                outline: Vec::new(),
                chapters_loading: false,
                streaming: false,
                stream: None,
                abs_stream: None,
                abs_multi: None,
                abs_track_index: 0,
                abs_switching_track: false,
                stall: None,
            });
            shell.open_player(cx);
            Ok::<_, anyhow::Error>(())
        });
        if let Err(error) = started {
            println!("TOUR failed: {error:#}");
            return;
        }
        // `BETTER_AUDIBLE_TOUR_HOLD` keeps playing longer (seconds), to sample
        // steady playback.
        let hold = std::env::var("BETTER_AUDIBLE_TOUR_HOLD")
            .ok()
            .and_then(|seconds| seconds.parse().ok())
            .unwrap_or(15);
        println!("TOUR started");
        wait(hold).await;
        println!("TOUR playing");
        shell.update(cx, |shell, cx| shell.open_mini_player(cx));
        wait(1).await;
        let mini = shell.update(cx, |shell, _| shell.mini_window);
        if let Some(mini) = mini {
            let _ = mini.update(cx, |_, window, _| ghost(window));
        }
        wait(9).await;
        println!("TOUR mini-player");
        shell.update(cx, |shell, cx| {
            if let Some(active) = &mut shell.player {
                active.player.pause();
                active.was_playing = false;
            }
            cx.notify();
        });
        wait(10).await;
        println!("TOUR done");
    })
    .detach();
}

#[cfg(not(target_os = "macos"))]
fn ghost(_: &Window) {}

#[cfg(target_os = "macos")]
fn ghost(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    unsafe extern "C" {
        fn ba_window_ghost(view: *mut std::ffi::c_void);
    }
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::AppKit(appkit) = handle.as_raw()
    {
        // SAFETY: `ns_view` is the live content view of this window, on the
        // main thread.
        unsafe { ba_window_ghost(appkit.ns_view.as_ptr()) }
    }
}
