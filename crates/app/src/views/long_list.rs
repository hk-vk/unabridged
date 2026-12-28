//! Long lists of books, which only build the rows near the screen.
use crate::*;
use gpui_kit::{AnyElement, AvailableSpace, FocusHandle, point, size};
use std::ops::Range;
use std::rc::Rc;

/// Rows of one height, `gap` apart.
#[derive(Clone, Copy)]
pub(super) struct Rows {
    pub(super) count: usize,
    pub(super) height: gpui_kit::Pixels,
    pub(super) gap: gpui_kit::Pixels,
}

impl Rows {
    fn total(self) -> gpui_kit::Pixels {
        (self.height + self.gap) * self.count as f32 - self.gap * self.count.min(1) as f32
    }

    /// The rows between `top` and `bottom`, measured from the first row's top.
    fn between(self, top: gpui_kit::Pixels, bottom: gpui_kit::Pixels) -> Range<usize> {
        let each = self.height + self.gap;
        let end = ((bottom / each).ceil().max(0.) as usize).min(self.count);
        let start = ((top / each).floor().max(0.) as usize).min(end);
        start..end
    }
}

impl Shell {
    /// Draws `rows`, building those on screen and half a window around them. The
    /// first and last rows are always there for Tab to arrive at, and so are the
    /// row with the focus and its neighbours, for Tab to leave by. A screen reader
    /// gets every row, since it reads what is built. `handles` has `columns` books
    /// a row.
    pub(super) fn long_list(
        &self,
        id: &'static str,
        rows: Rows,
        columns: usize,
        handles: Rc<[FocusHandle]>,
        cx: &mut Context<Self>,
        build: impl Fn(&Self, &backend::Library, usize, &mut Context<Self>) -> AnyElement + 'static,
    ) -> AnyElement {
        let shell = cx.entity();
        let id = (id, self.page as usize);
        gpui_kit::canvas(
            move |bounds, window, cx| {
                // The row whose title or button had the focus in the last frame.
                let had_focus = window.use_keyed_state(id, cx, |_, _| None::<usize>);
                let view = window.content_mask().bounds;
                let spare = view.size.height / 2.;
                let near = if window.is_a11y_active() {
                    0..rows.count
                } else {
                    rows.between(
                        view.top() - spare - bounds.top(),
                        view.bottom() + spare - bounds.top(),
                    )
                };
                // The arrow keys can move it to a row that isn't built yet.
                let focused = handles
                    .iter()
                    .position(|handle| handle.is_focused(window))
                    .map(|index| index / columns)
                    .or(*had_focus.read(cx));
                let beside = focused.map_or(0..0, |row| {
                    row.saturating_sub(1).min(rows.count)..(row + 2).min(rows.count)
                });
                let ends = [0, rows.count.saturating_sub(1)];
                let mut shown: Vec<usize> = near.chain(beside).chain(ends).collect();
                shown.retain(|row| *row < rows.count);
                // Tab follows the order they are drawn in.
                shown.sort_unstable();
                shown.dedup();
                let space = size(
                    AvailableSpace::Definite(bounds.size.width),
                    AvailableSpace::Definite(rows.height),
                );
                let mut built = Vec::with_capacity(shown.len());
                let mut has_focus = None;
                for row in shown {
                    let element = shell.update(cx, |shell, cx| {
                        let Account::Ready(library) = &shell.account else {
                            return None;
                        };
                        Some(build(shell, library, row, cx))
                    });
                    let Some(element) = element else { break };
                    let mut element = div()
                        .w(bounds.size.width)
                        .flex()
                        .flex_col()
                        .child(element)
                        .into_any_element();
                    let top = (rows.height + rows.gap) * row as f32;
                    let origin = bounds.origin + point(px(0.), top);
                    if element
                        .prepaint_as_root(origin, space, window, cx)
                        .is_some()
                    {
                        has_focus = Some(row);
                    }
                    built.push(element);
                }
                had_focus.update(cx, |row, _| *row = has_focus);
                built
            },
            |_, built, window, cx| {
                for mut row in built {
                    row.paint(window, cx);
                }
            },
        )
        .w_full()
        .flex_none()
        .h(rows.total())
        .into_any_element()
    }
}

/// Where each of `items` is in the library, to find it again when its row is built.
pub(super) fn places(
    library: &backend::Library,
    items: &[&audible::models::LibraryItem],
) -> Vec<usize> {
    items
        .iter()
        .filter_map(|item| library.items.element_offset(item))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_rows_in_view_count_as_near() {
        let rows = Rows {
            count: 10,
            height: px(90.),
            gap: px(10.),
        };
        assert_eq!(rows.total(), px(990.));
        assert_eq!(rows.between(px(-50.), px(150.)), 0..2);
        assert_eq!(rows.between(px(250.), px(450.)), 2..5);
        assert_eq!(rows.between(px(950.), px(2000.)), 9..10);
        // Scrolled well past either end.
        assert!(rows.between(px(-500.), px(-100.)).is_empty());
        assert!(rows.between(px(5000.), px(6000.)).is_empty());
        let none = Rows { count: 0, ..rows };
        assert_eq!(none.total(), px(0.));
        assert!(none.between(px(0.), px(500.)).is_empty());
    }
}
