use crate::*;
#[cfg(target_os = "linux")]
use gpui_kit::MouseButton;
use gpui_kit::WindowControlArea;

/// Sets the X11 `_NET_WM_ICON` property on Linux so taskbars, docks, and
/// Alt+Tab show the Unabridged icon even when launched outside a desktop file.
#[cfg(target_os = "linux")]
pub(crate) fn set_window_icon(window: &Window, light: bool) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::sync::OnceLock;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{self, ConnectionExt as _};
    use x11rb::wrapper::ConnectionExt as _;

    fn icon_data(light: bool) -> &'static [u32] {
        static DARK: OnceLock<Vec<u32>> = OnceLock::new();
        static LIGHT: OnceLock<Vec<u32>> = OnceLock::new();
        let slot = if light { &LIGHT } else { &DARK };
        slot.get_or_init(|| {
            let bytes: &[u8] = if light {
                include_bytes!("../../../docs/media/icon-light.png")
            } else {
                include_bytes!("../../../docs/media/icon-dark.png")
            };
            let Ok(img) = image::load_from_memory(bytes) else {
                return Vec::new();
            };
            let mut out = Vec::with_capacity(2 + 64 * 64 + 2 + 128 * 128);
            for side in [64u32, 128u32] {
                let rgba = img
                    .resize_exact(side, side, image::imageops::FilterType::Lanczos3)
                    .to_rgba8();
                out.push(side);
                out.push(side);
                for [r, g, b, a] in rgba.pixels().map(|p| p.0) {
                    out.push(
                        (u32::from(a) << 24)
                            | (u32::from(r) << 16)
                            | (u32::from(g) << 8)
                            | u32::from(b),
                    );
                }
            }
            out
        })
    }

    let data = icon_data(light);
    if data.is_empty() {
        return;
    }
    if let Ok(handle) = HasWindowHandle::window_handle(window) {
        let xid = match handle.as_raw() {
            RawWindowHandle::Xcb(xcb) => Some(xcb.window.get()),
            RawWindowHandle::Xlib(xlib) => u32::try_from(xlib.window).ok(),
            _ => None,
        };
        if let Some(xid) = xid
            && let Ok((conn, _)) = x11rb::connect(None)
            && let Some(atom) = conn
                .intern_atom(false, b"_NET_WM_ICON")
                .ok()
                .and_then(|cookie| cookie.reply().ok())
                .map(|reply| reply.atom)
        {
            let _ = conn.change_property32(
                xproto::PropMode::REPLACE,
                xid,
                atom,
                xproto::AtomEnum::CARDINAL,
                data,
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
    let (font_family, icon_size, use_glyph) = {
        static FONT: std::sync::OnceLock<Option<&str>> = std::sync::OnceLock::new();
        let font = *FONT.get_or_init(|| {
            let fonts = cx.text_system().all_font_names();
            ["Segoe Fluent Icons", "Segoe MDL2 Assets"]
                .into_iter()
                .find(|candidate| fonts.iter().any(|name| name == candidate))
        });
        (
            font.unwrap_or(ui::typography::family::UI),
            if font.is_some() { 10. } else { 15. },
            font.is_some(),
        )
    };
    #[cfg(not(target_os = "windows"))]
    let (font_family, icon_size, use_glyph) = (ui::typography::family::UI, 15., false);

    #[cfg(target_os = "linux")]
    if !matches!(window.window_decorations(), gpui_kit::Decorations::Client { .. }) {
        return content;
    }

    let radii = gpui_kit::component::window_corner_radii(window, cx);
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
            .when(area == WindowControlArea::Close, |el| {
                el.rounded_tr(radii.top_right)
            })
            .flex()
            .items_center()
            .justify_center()
            .text_color(ink.opacity(0.85))
            .text_size(px(icon_size))
            .font_family(font_family)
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
            .child(if use_glyph { glyph } else { fallback });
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

    div()
        .size_full()
        .relative()
        .overflow_hidden()
        .rounded_tl(radii.top_left)
        .rounded_tr(radii.top_right)
        .rounded_bl(radii.bottom_left)
        .rounded_br(radii.bottom_right)
        .child(content)
        .child(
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
