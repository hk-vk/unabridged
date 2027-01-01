//! The extra windows: the floating mini player and reopening the main window.
use crate::*;

/// Window options shared by the initial launch and reopening the main window.
pub(crate) fn main_window_options() -> WindowOptions {
    let show = std::env::var_os("BETTER_AUDIBLE_SMOKE_AUDIO").is_none();
    // The window keeps its size across launches; the interface zooms inside it.
    let bounds = Bounds::new(
        point(gpui_kit::px(100.), gpui_kit::px(100.)),
        size(gpui_kit::px(1200.), gpui_kit::px(800.)),
    );
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        show,
        focus: show,
        app_id: Some("unabridged".into()),
        titlebar: if cfg!(target_os = "linux") {
            None
        } else {
            Some(TitlebarOptions {
                appears_transparent: cfg!(any(target_os = "macos", target_os = "windows")),
                ..Default::default()
            })
        },
        window_decorations: cfg!(target_os = "linux")
            .then_some(gpui_kit::WindowDecorations::Client),
        window_background: if cfg!(target_os = "linux") {
            gpui_kit::WindowBackgroundAppearance::Transparent
        } else {
            gpui_kit::WindowBackgroundAppearance::Opaque
        },
        ..Default::default()
    }
}

impl Shell {
    pub(crate) fn open_mini_player(&mut self, cx: &mut Context<Self>) {
        if self.player.is_none() || self.mini_opening {
            return;
        }
        self.mini_opening = true;
        let shell = cx.entity();
        let existing = self.mini_window;
        let main_window = self.main_window;
        let smoke = std::env::var_os("BETTER_AUDIBLE_SMOKE_AUDIO").is_some();
        // Opening a window can render immediately. Defer it until the Shell
        // entity is no longer mutably borrowed by the click handler.
        cx.defer(move |cx| {
            if let Some(handle) = existing
                && handle
                    .update(cx, |_, window, _| window.activate_window())
                    .is_ok()
            {
                if !smoke && let Some(main) = main_window {
                    let _ = main.update(cx, |_, window, _| window.minimize_window());
                }
                shell.update(cx, |this, cx| {
                    this.mini_opening = false;
                    cx.notify();
                });
                return;
            }
            let bounds = Bounds::new(
                point(px(160.), px(160.)),
                size(px(mini_player::SIZE.0), px(mini_player::SIZE.1)),
            );
            let view_shell = shell.clone();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                app_id: Some("unabridged".into()),
                titlebar: if cfg!(target_os = "linux") {
                    None
                } else {
                    Some(TitlebarOptions {
                        appears_transparent: cfg!(any(target_os = "macos", target_os = "windows")),
                        ..Default::default()
                    })
                },
                window_decorations: cfg!(target_os = "linux")
                    .then_some(gpui_kit::WindowDecorations::Client),
                // On Linux, `WindowKind::Floating` sets `WM_TRANSIENT_FOR` on
                // the main window, which ties minimize state to it. Use a
                // normal detached window and set `_NET_WM_STATE_ABOVE` +
                // `_NET_WM_STATE_STICKY` in `float_everywhere` instead.
                kind: if cfg!(target_os = "linux") {
                    gpui_kit::WindowKind::Normal
                } else {
                    gpui_kit::WindowKind::Floating
                },
                // Transparent on Linux (without `Root`/`window_border`) lets
                // the rounded 16px corners composite cleanly with zero
                // `_GTK_FRAME_EXTENTS` inset glitches.
                window_background: if cfg!(target_os = "linux") {
                    gpui_kit::WindowBackgroundAppearance::Transparent
                } else {
                    gpui_kit::WindowBackgroundAppearance::Blurred
                },
                show: !smoke,
                focus: !smoke,
                is_resizable: false,
                ..Default::default()
            };
            // On Linux, `gpui_component::Root` wraps client-decorated windows in
            // `window_border()`, adding a 20px shadow inset, a 1px border, and
            // `_GTK_FRAME_EXTENTS` on every frame — squishing the 420×132 pill
            // and glitching X11. Mount `MiniPlayer` directly so it owns the full
            // borderless surface.
            #[cfg(target_os = "linux")]
            let opening = cx.open_window(options, |window, cx| {
                window.set_window_title("Unabridged");
                chrome::set_window_icon(window);
                mini_player::float_everywhere(window);
                cx.new(|cx| mini_player::MiniPlayer::new(view_shell, window, cx))
            });
            #[cfg(not(target_os = "linux"))]
            let opening = cx.open_window(options, |window, cx| {
                mini_player::float_everywhere(window);
                let mini = cx.new(|cx| mini_player::MiniPlayer::new(view_shell, window, cx));
                cx.new(|cx| Root::new(mini, window, cx))
            });
            cx.spawn(async move |cx| {
                let result: anyhow::Result<gpui_kit::AnyWindowHandle> =
                    opening.await.map(Into::into);
                cx.update(|cx| {
                    // The panel may not be attached to its view until after creation;
                    // apply the native tweaks again now that it is (they are idempotent).
                    if let Ok(handle) = &result {
                        let _ =
                            handle.update(cx, |_, window, _| mini_player::float_everywhere(window));
                        #[cfg(target_os = "linux")]
                        {
                            // X11 window managers ignore `_NET_WM_STATE` client messages
                            // sent before the window finishes mapping; reapply shortly after.
                            let handle = *handle;
                            cx.spawn(async move |cx| {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_millis(150))
                                    .await;
                                cx.update(|cx| {
                                    let _ = handle.update(cx, |_, window, _| {
                                        mini_player::float_everywhere(window)
                                    });
                                });
                            })
                            .detach();
                        }
                        // Unless the book was closed while the window was opening,
                        // which closes the mini player again below.
                        if !smoke
                            && shell.read(cx).player.is_some()
                            && let Some(main) = main_window
                        {
                            let _ = main.update(cx, |_, window, _| window.minimize_window());
                        }
                    }
                    shell.update(cx, |this, cx| {
                        this.mini_opening = false;
                        match result {
                            Ok(handle) => {
                                this.mini_window = Some(handle);
                                #[cfg(debug_assertions)]
                                if std::env::var_os("BETTER_AUDIBLE_SMOKE_AUDIO").is_some() {
                                    eprintln!("Smoke test: mini player window opened");
                                }
                            }
                            Err(error) => {
                                this.download_notice =
                                    Some(format!("Could not open the mini player: {error}"))
                            }
                        }
                        // The book was closed while the window was opening.
                        if this.player.is_none() {
                            this.close_mini_player(cx);
                        }
                        cx.notify();
                    });
                    #[cfg(debug_assertions)]
                    if std::env::var_os("BETTER_AUDIBLE_SMOKE_REOPEN").is_some() {
                        let shell = shell.clone();
                        cx.defer(move |cx| {
                            let main = shell.read(cx).main_window;
                            if let Some(handle) = main {
                                let _ = handle.update(cx, |_, window, _| window.remove_window());
                            }
                            shell.update(cx, |this, cx| this.show_main_player(cx));
                        });
                    }
                });
            })
            .detach();
        });
    }

    pub(crate) fn close_mini_player(&mut self, cx: &mut Context<Self>) {
        // Until the main window is there, this can be the only window, and
        // closing the last one quits the app on Windows and Linux.
        if self.main_opening {
            self.mini_closing = true;
            return;
        }
        // It reopens as the pill.
        self.mini_lyrics = false;
        self.mini_lyrics_at = None;
        if let Some(handle) = self.mini_window.take() {
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            });
        }
        cx.notify();
    }

    pub(crate) fn show_main_player(&mut self, cx: &mut Context<Self>) {
        self.open_player(cx);
        self.show_main_window(cx);
        self.close_mini_player(cx);
    }

    /// Brings the main window forward, reopening it on the current page if
    /// it was closed (for example after a click on the Dock icon).
    pub(crate) fn show_main_window(&mut self, cx: &mut Context<Self>) {
        self.refresh_library(cx);
        self.refresh_explore(cx);
        if self.main_opening {
            return;
        }
        self.main_opening = true;
        let shell = cx.entity();
        let existing = self.main_window;
        cx.defer(move |cx| {
            if let Some(handle) = existing
                && handle
                    .update(cx, |_, window, _| window.activate_window())
                    .is_ok()
            {
                shell.update(cx, |this, cx| this.main_window_ready(cx));
                return;
            }
            let view_shell = shell.clone();
            let opening = cx.open_window(main_window_options(), |window, cx| {
                window.set_window_title("Unabridged");
                #[cfg(target_os = "linux")]
                chrome::set_window_icon(window);
                #[cfg(target_os = "windows")]
                media::attach_window(window);
                cx.new(|cx| Root::new(view_shell, window, cx))
            });
            cx.spawn(async move |cx| {
                let result = opening.await;
                shell.update(cx, |this, cx| {
                    match result {
                        Ok(handle) => {
                            this.main_window = Some(handle.into());
                            #[cfg(debug_assertions)]
                            if std::env::var_os("BETTER_AUDIBLE_SMOKE_REOPEN").is_some() {
                                eprintln!("Smoke test: main player window reopened");
                            }
                        }
                        Err(error) => {
                            this.download_notice =
                                Some(format!("Could not open the main window: {error}"))
                        }
                    }
                    this.main_window_ready(cx);
                });
            })
            .detach();
        });
    }

    /// The main window is in front, or could not be opened: closes the mini
    /// player if that was waiting for it.
    fn main_window_ready(&mut self, cx: &mut Context<Self>) {
        self.main_opening = false;
        if std::mem::take(&mut self.mini_closing) {
            self.close_mini_player(cx);
        }
        cx.notify();
    }
}
