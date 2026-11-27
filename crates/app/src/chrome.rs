use crate::*;
use gpui_kit::{MouseButton, ResizeEdge, WindowControlArea};

/// Removes the system titlebar on Linux X11 via `_MOTIF_WM_HINTS` while
/// keeping GPUI's `WindowDecorations::Server` mode so `gpui_component::Root`
/// does not wrap the window in a 20px transparent shadow border.
#[cfg(target_os = "linux")]
pub(crate) fn hide_titlebar(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{self, ConnectionExt as _};
    use x11rb::wrapper::ConnectionExt as _;
    if let Ok(handle) = HasWindowHandle::window_handle(window) {
        let xid = match handle.as_raw() {
            RawWindowHandle::Xcb(xcb) => Some(xcb.window.get()),
            RawWindowHandle::Xlib(xlib) => u32::try_from(xlib.window).ok(),
            _ => None,
        };
        if let Some(xid) = xid
            && let Ok((conn, _)) = x11rb::connect(None)
            && let Some(motif) = conn
                .intern_atom(false, b"_MOTIF_WM_HINTS")
                .ok()
                .and_then(|cookie| cookie.reply().ok())
                .map(|reply| reply.atom)
        {
            // MWM_HINTS_DECORATIONS (1 << 1), decorations = 0 (borderless).
            let hints: [u32; 5] = [1 << 1, 0, 0, 0, 0];
            let _ = conn.change_property32(
                xproto::PropMode::REPLACE,
                xid,
                motif,
                motif,
                &hints,
            );
            let _ = conn.flush();
            let _ = conn.get_input_focus().ok().and_then(|c| c.reply().ok());
        }
    }
}

/// Makes a header or title region drag the window (and double-click to
/// maximize/restore on Linux).
pub(crate) fn drag_surface(el: gpui_kit::Div) -> gpui_kit::Div {
    #[cfg(target_os = "windows")]
    {
        el.window_control_area(WindowControlArea::Drag)
    }
    #[cfg(target_os = "linux")]
    {
        el.on_mouse_down(MouseButton::Left, |event, window, _| {
            if event.click_count == 2 {
                window.zoom_window();
            } else {
                window.start_window_move();
            }
        })
    }
}

/// Prevents clicks on interactive widgets inside a drag header from starting a
/// window move.
pub(crate) fn no_drag(el: gpui_kit::Div) -> gpui_kit::Div {
    #[cfg(target_os = "windows")]
    {
        el.occlude()
    }
    #[cfg(target_os = "linux")]
    {
        el.occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    }
}

pub(crate) fn frame(
    content: gpui_kit::AnyElement,
    window: &Window,
    cx: &gpui_kit::App,
    ink: gpui_kit::Hsla,
) -> gpui_kit::AnyElement {
    #[cfg(target_os = "windows")]
    let font = {
        static FONT: std::sync::OnceLock<Option<&str>> = std::sync::OnceLock::new();
        *FONT.get_or_init(|| {
            let fonts = cx.text_system().all_font_names();
            ["Segoe Fluent Icons", "Segoe MDL2 Assets"]
                .into_iter()
                .find(|candidate| fonts.iter().any(|name| name == candidate))
        })
    };
    #[cfg(not(target_os = "windows"))]
    let font: Option<&str> = None;

    let hover_bg = if ink.l > 0.5 {
        ink.opacity(0.14)
    } else {
        cx.theme().colors.fill
    };
    let maximized = window.is_maximized();
    let control = |id: &'static str, glyph: &'static str, fallback: &'static str, area| {
        let base = div()
            .id(id)
            .w(px(44.))
            .h(px(34.))
            .flex()
            .items_center()
            .justify_center()
            .text_color(ink.opacity(0.85))
            .text_size(px(if font.is_some() { 10. } else { 15. }))
            .font_family(font.unwrap_or(ui::typography::family::UI))
            .cursor_pointer()
            .hover(move |style| {
                if area == WindowControlArea::Close {
                    style
                        .bg(gpui_kit::rgb(0xc42b1c))
                        .text_color(gpui_kit::rgb(0xffffff))
                } else {
                    style.bg(hover_bg).text_color(ink)
                }
            })
            .child(if font.is_some() { glyph } else { fallback });
        #[cfg(target_os = "windows")]
        {
            base.window_control_area(area)
        }
        #[cfg(target_os = "linux")]
        {
            base.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, _| match area {
                    WindowControlArea::Min => window.minimize_window(),
                    WindowControlArea::Max => window.zoom_window(),
                    WindowControlArea::Close => window.remove_window(),
                    _ => {}
                })
        }
    };

    let mut root = div().size_full().relative().child(content);

    // On Linux without server decorations, provide thin invisible edge/corner
    // handles so the user can resize the window naturally.
    #[cfg(target_os = "linux")]
    if !maximized {
        let edge = 5.;
        let corner = 10.;
        let handle = |id: &'static str, resize: ResizeEdge| {
            div()
                .id(id)
                .absolute()
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    window.start_window_resize(resize);
                })
        };
        root = root
            .child(
                handle("resize-n", ResizeEdge::Top)
                    .top_0()
                    .left(px(corner))
                    .right(px(corner))
                    .h(px(edge))
                    .cursor_ns_resize(),
            )
            .child(
                handle("resize-s", ResizeEdge::Bottom)
                    .bottom_0()
                    .left(px(corner))
                    .right(px(corner))
                    .h(px(edge))
                    .cursor_ns_resize(),
            )
            .child(
                handle("resize-w", ResizeEdge::Left)
                    .left_0()
                    .top(px(corner))
                    .bottom(px(corner))
                    .w(px(edge))
                    .cursor_ew_resize(),
            )
            .child(
                handle("resize-e", ResizeEdge::Right)
                    .right_0()
                    .top(px(corner))
                    .bottom(px(corner))
                    .w(px(edge))
                    .cursor_ew_resize(),
            )
            .child(
                handle("resize-nw", ResizeEdge::TopLeft)
                    .top_0()
                    .left_0()
                    .size(px(corner))
                    .cursor_nwse_resize(),
            )
            .child(
                handle("resize-ne", ResizeEdge::TopRight)
                    .top_0()
                    .right_0()
                    .size(px(corner))
                    .cursor_nesw_resize(),
            )
            .child(
                handle("resize-sw", ResizeEdge::BottomLeft)
                    .bottom_0()
                    .left_0()
                    .size(px(corner))
                    .cursor_nesw_resize(),
            )
            .child(
                handle("resize-se", ResizeEdge::BottomRight)
                    .bottom_0()
                    .right_0()
                    .size(px(corner))
                    .cursor_nwse_resize(),
            );
    }

    root.child(
        div()
            .absolute()
            .top_0()
            .right_0()
            .flex()
            .occlude()
            .child(control(
                "window-minimize",
                "\u{e921}",
                "−",
                WindowControlArea::Min,
            ))
            .child(control(
                "window-maximize",
                if maximized { "\u{e923}" } else { "\u{e922}" },
                if maximized { "❐" } else { "□" },
                WindowControlArea::Max,
            ))
            .child(control(
                "window-close",
                "\u{e8bb}",
                "×",
                WindowControlArea::Close,
            )),
    )
    .into_any_element()
}
