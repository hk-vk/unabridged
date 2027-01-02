//! Opening a dropdown menu from any of our controls (a chip, an icon button).

use gpui_kit::{
    AccessibleAction, Div, ElementId, FocusHandle, Hsla, InteractiveElement, Interactivity,
    IntoElement, MouseButton, ParentElement, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement, StyleRefinement, Styled, Window, base::actions::Confirm,
    component::menu::DropdownMenu, div, prelude::FluentBuilder as _,
};

use super::focus::{CONTROL_CONTEXT, apply_focus_ring, window_focus_ring};
use crate::metrics::radius;
use crate::px;

/// Wraps a control so `.dropdown_menu(…)` or [`gpui_kit::component::popover::Popover`]
/// can open a menu from it. Clicks, Enter, Space and VoiceOver Press on the
/// trigger open the menu, so give the wrapped control no click handler.
#[derive(IntoElement)]
pub struct MenuTrigger {
    id: ElementId,
    base: Stateful<Div>,
    selected: bool,
    open: bool,
    aria_label: Option<SharedString>,
    aria_description: Option<SharedString>,
    rounded: f32,
    ring_color: Option<Hsla>,
    focus_handle: Option<FocusHandle>,
}

impl MenuTrigger {
    /// A trigger around `control`.
    pub fn new(id: impl Into<ElementId>, control: impl IntoElement) -> Self {
        let id = id.into();
        Self {
            base: div().id(id.clone()).child(control),
            id,
            selected: false,
            open: false,
            aria_label: None,
            aria_description: None,
            rounded: radius::POPUP,
            ring_color: None,
            focus_handle: None,
        }
    }

    /// Sets the accessibility label announced by screen readers.
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    /// Sets supplementary accessibility help text.
    pub fn aria_description(mut self, description: impl Into<SharedString>) -> Self {
        self.aria_description = Some(description.into());
        self
    }

    /// Sets the corner radius of the focus ring around the trigger.
    pub fn rounded(mut self, radius: f32) -> Self {
        self.rounded = radius;
        self
    }

    /// Overrides the keyboard focus ring colour (e.g. on dark book fields).
    pub fn focus_ring_color(mut self, color: Hsla) -> Self {
        self.ring_color = Some(color);
        self
    }

    /// Uses a caller-owned focus handle, to put focus on the trigger from elsewhere.
    pub fn focus_handle(mut self, handle: FocusHandle) -> Self {
        self.focus_handle = Some(handle);
        self
    }
}

impl Styled for MenuTrigger {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for MenuTrigger {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl gpui_kit::base::Selectable for MenuTrigger {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }

    fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    fn is_open(&self) -> bool {
        self.open
    }
}

impl RenderOnce for MenuTrigger {
    fn render(self, window: &mut Window, cx: &mut gpui_kit::App) -> impl IntoElement {
        let ring = self.ring_color.unwrap_or_else(|| window_focus_ring(cx));
        let focus_handle = self.focus_handle.unwrap_or_else(|| {
            window
                .use_keyed_state(
                    SharedString::from(format!("menu-trigger-focus-{:?}", self.id)),
                    cx,
                    |_, cx| cx.focus_handle(),
                )
                .read(cx)
                .clone()
        });
        let a11y_focus = focus_handle.clone();
        self.base
            .rounded(px(self.rounded))
            .cursor_pointer()
            .role(Role::Button)
            .when_some(self.aria_label, |el, label| el.aria_label(label))
            .when_some(self.aria_description, |el, desc| el.aria_description(desc))
            .aria_expanded(self.open)
            .track_focus(&focus_handle.tab_index(0).tab_stop(true))
            .key_context(CONTROL_CONTEXT)
            .focus_visible(move |style| apply_focus_ring(style, ring, None))
            // Keep pointer clicks from stealing focus onto the trigger, so
            // global Space playback stays active after closing the popover.
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                window.prevent_default();
            })
            // Advertise Action::Click to AccessKit so VoiceOver VO+Space opens
            // the enclosing Popover via its Confirm binding.
            .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                a11y_focus.focus(window, cx);
                window.dispatch_action(Box::new(Confirm { secondary: false }), cx);
            })
    }
}

impl DropdownMenu for MenuTrigger {}
