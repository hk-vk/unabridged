//! Application zoom: every length the app passes to [`px`] scales together.

use std::cell::Cell;

/// Smallest factor zooming out can reach.
pub const MIN: f32 = 0.7;
/// Largest factor zooming in can reach.
pub const MAX: f32 = 1.5;
/// Factor changed by one step.
pub const STEP: f32 = 0.1;

thread_local! {
    // Layout only ever happens on the main thread. Keeping the factor there
    // also lets tests zoom side by side without moving each other's layout.
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
}

/// Snaps a zoom factor to a step inside [`MIN`]..=[`MAX`].
pub fn snapped(value: f32) -> f32 {
    if !value.is_finite() {
        return 1.0;
    }
    let stepped = (value.clamp(MIN, MAX) * 10.0).round() / 10.0;
    stepped.clamp(MIN, MAX)
}

/// The current zoom factor, 1.0 at the design size.
pub fn scale() -> f32 {
    SCALE.get()
}

/// Sets the zoom factor and returns the snapped value stored.
pub fn set_scale(value: f32) -> f32 {
    let value = snapped(value);
    SCALE.set(value);
    value
}

/// One step larger, stopping at [`MAX`].
pub fn zoom_in() -> f32 {
    set_scale(scale() + STEP)
}

/// One step smaller, stopping at [`MIN`].
pub fn zoom_out() -> f32 {
    set_scale(scale() - STEP)
}

/// Back to the design size.
pub fn reset() -> f32 {
    set_scale(1.0)
}

/// Logical pixels at the current zoom. Every `px` in the app and design
/// system resolves through this, so changing the zoom scales the whole UI.
pub fn px(value: f32) -> gpui_kit::Pixels {
    gpui_kit::px(value * scale())
}

/// Converts a layout length back to design pixels, undoing the current zoom.
/// Use this before comparing a window measurement with a design-space breakpoint.
pub fn design(value: gpui_kit::Pixels) -> f32 {
    f32::from(value) / scale()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factors_snap_to_steps_inside_the_range() {
        assert_eq!(snapped(1.03), 1.0);
        assert_eq!(snapped(1.07), 1.1);
        assert_eq!(snapped(9.0), MAX);
        assert_eq!(snapped(0.1), MIN);
        assert_eq!(snapped(f32::NAN), 1.0);
    }

    #[test]
    fn a_window_measurement_converts_back_to_design_pixels() {
        assert!((design(px(1000.)) - 1000.).abs() < 0.01);
    }
}
