//! Controlled two-pane layouts. Nest groups for more than two panes.
//!
//! Sizes belong to the application; this component only measures, constrains and
//! emits resize intents. Panes keep their minimum size in small windows and the
//! group becomes scrollable. Pass retained child entities for expensive content.

use super::theme::UiTheme;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::{
    AccessibleAction, AnyElement, App, Bounds, DispatchPhase, ElementId, FocusHandle,
    InteractiveElement as _, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, Orientation,
    ParentElement as _, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled, Window, accesskit::ActionData, canvas, div, prelude::FluentBuilder as _, px,
};
use std::{rc::Rc, sync::Arc};

/// The handle's share of the layout: the 1px line between the panes, as
/// shadcn's `ResizableHandle` takes.
const HANDLE: f32 = 1.;
/// How wide the handle is to the pointer, centered on the line and over the
/// panes' edges.
const HIT: f32 = 8.;
type ResizeHandler = Rc<dyn Fn(&Pixels, &mut Window, &mut App)>;

/// Limits for a pane along the resize axis, in logical pixels.
#[derive(Clone, Copy, Debug)]
pub struct PaneLimits {
    min: f32,
    max: f32,
}
impl PaneLimits {
    /// Creates finite, nonnegative limits. Invalid programmer-supplied limits panic.
    pub fn new(min: Pixels, max: Pixels) -> Self {
        let (min, max) = (f32::from(min), f32::from(max));
        assert!(min.is_finite() && max.is_finite() && min >= 0. && max >= min);
        Self { min, max }
    }
}
impl Default for PaneLimits {
    fn default() -> Self {
        Self {
            min: 80.,
            max: f32::MAX / 4.,
        }
    }
}

struct State {
    bounds: Bounds<Pixels>,
    measured: bool,
    focus: FocusHandle,
    drag: Option<(f32, f32)>,
}

/// A controlled split with two children and a keyboard-accessible resize handle.
#[derive(IntoElement)]
pub struct Resizable {
    style: gpui_kit::StyleRefinement,
    id: ElementId,
    label: SharedString,
    axis: Orientation,
    size: f32,
    first_limits: PaneLimits,
    second_limits: PaneLimits,
    first: AnyElement,
    second: AnyElement,
    on_resize: ResizeHandler,
}
impl Resizable {
    /// Creates a horizontal (left/right) split. `label` names the resize handle
    /// for assistive technology; `size` is the first pane's controlled size.
    /// Store the size from [`Resizable::on_resize`] and pass it back here.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, size: Pixels) -> Self {
        Self {
            style: gpui_kit::StyleRefinement::default(),
            id: id.into(),
            label: label.into(),
            axis: Orientation::Horizontal,
            size: f32::from(size),
            first_limits: PaneLimits::default(),
            second_limits: PaneLimits::default(),
            first: gpui_kit::Empty.into_any_element(),
            second: gpui_kit::Empty.into_any_element(),
            on_resize: Rc::new(|_, _, _| {}),
        }
    }
    /// Sets the left (or top) pane.
    pub fn first(mut self, first: impl IntoElement) -> Self {
        self.first = first.into_any_element();
        self
    }
    /// Sets the right (or bottom) pane.
    pub fn second(mut self, second: impl IntoElement) -> Self {
        self.second = second.into_any_element();
        self
    }
    /// Receives the first pane's new size after pointer or keyboard resizing.
    pub fn on_resize(
        mut self,
        on_resize: impl Fn(&Pixels, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_resize = Rc::new(on_resize);
        self
    }
    /// Uses a top/bottom split. Arrow Up/Down resize its horizontal separator.
    pub fn vertical(mut self) -> Self {
        self.axis = Orientation::Vertical;
        self
    }
    /// Sets minimum/maximum sizes for the first pane.
    pub fn first_limits(mut self, limits: PaneLimits) -> Self {
        self.first_limits = limits;
        self
    }
    /// Sets minimum/maximum sizes for the second pane.
    pub fn second_limits(mut self, limits: PaneLimits) -> Self {
        self.second_limits = limits;
        self
    }
}

// When minima do not fit, scroll the group rather than shrinking either pane to zero.
fn geometry(
    extent: f32,
    preferred: f32,
    first: PaneLimits,
    second: PaneLimits,
) -> (f32, f32, f32, f32) {
    let available = (extent - HANDLE)
        .max(first.min + second.min)
        .min(first.max + second.max);
    let low = first.min.max(available - second.max);
    let high = first.max.min(available - second.min).max(low);
    let size = if preferred.is_finite() {
        preferred.clamp(low, high)
    } else {
        low
    };
    (size, available - size, low, high)
}
fn coordinate(axis: Orientation, point: gpui_kit::Point<Pixels>) -> f32 {
    f32::from(if axis == Orientation::Horizontal {
        point.x
    } else {
        point.y
    })
}
fn extent(axis: Orientation, bounds: Bounds<Pixels>) -> f32 {
    f32::from(if axis == Orientation::Horizontal {
        bounds.size.width
    } else {
        bounds.size.height
    })
}

impl RenderOnce for Resizable {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let axis = self.axis;
        let key = ElementId::NamedChild(Arc::new(self.id.clone()), "resize-state".into());
        let state = window.use_keyed_state(key, cx, |_, cx| State {
            bounds: Bounds::default(),
            measured: false,
            focus: cx.focus_handle(),
            drag: None,
        });
        let theme = UiTheme::read(cx).clone();
        let first_limits = self.first_limits;
        let second_limits = self.second_limits;
        let preferred = self.size;
        // The group measures its extent while painting, so in the frame it
        // first shows it has none, and after a resize the old one. The first
        // pane takes the asked size within what is known, and the second
        // the rest of the space the group really has, so neither is drawn
        // at a size it gives up a frame later.
        // A collapsed group can have a measured extent of zero.
        let measured = state.read(cx).measured;
        let (first_size, _, low, high) = if measured {
            geometry(
                extent(axis, state.read(cx).bounds),
                preferred,
                first_limits,
                second_limits,
            )
        } else {
            let first = if preferred.is_finite() {
                preferred.clamp(first_limits.min, first_limits.max)
            } else {
                first_limits.min
            };
            (first, second_limits.min, first, first)
        };
        // Past this the group scrolls rather than squeeze the second pane.
        let least = px(first_size + HANDLE + second_limits.min);
        let focus = state.read(cx).focus.clone();
        let movable = high > low;
        let down_state = state.clone();
        let key_state = state.clone();
        let measure_state = state.clone();
        let move_state = state.clone();
        let resize = self.on_resize.clone();
        let keyboard_resize = self.on_resize.clone();
        let accessibility_resize = self.on_resize;
        let horizontal = axis == Orientation::Horizontal;
        let handle_id = ElementId::NamedChild(Arc::new(self.id.clone()), "handle".into());
        let handle = div()
            .id(handle_id)
            .test_support()
            .debug_selector(|| "resizable-handle".into())
            .role(Role::Splitter)
            .aria_label(self.label)
            .aria_orientation(if horizontal {
                Orientation::Vertical
            } else {
                Orientation::Horizontal
            })
            .aria_numeric_value(first_size as f64)
            .aria_min_numeric_value(low as f64)
            .aria_max_numeric_value(high as f64)
            .aria_numeric_value_step(8.)
            .track_focus(&focus.tab_stop(movable).tab_index(0))
            .absolute()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .when(horizontal, |el| {
                el.top_0()
                    .left(px(-(HIT - HANDLE) / 2.))
                    .w(px(HIT))
                    .h_full()
                    .cursor_col_resize()
            })
            .when(!horizontal, |el| {
                el.left_0()
                    .top(px(-(HIT - HANDLE) / 2.))
                    .h(px(HIT))
                    .w_full()
                    .cursor_row_resize()
            })
            .when(!movable, |el| el.cursor_default())
            .hover(|style| style.bg(theme.colors.sidebar_accent))
            .focus_visible(|style| {
                style
                    .bg(theme.colors.sidebar_accent)
                    .border_1()
                    .border_color(theme.colors.ring)
            })
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                if !movable {
                    return;
                }
                down_state.update(cx, |state, cx| {
                    state.focus.focus(window, cx);
                    state.drag = Some((coordinate(axis, event.position), first_size));
                });
                cx.stop_propagation();
            })
            .on_key_down(move |event, window, cx| {
                let step = if event.keystroke.modifiers.shift {
                    32.
                } else {
                    8.
                };
                let key = event.keystroke.key.as_str();
                if key == "escape" {
                    let dragging = key_state.update(cx, |state, _| state.drag.take().is_some());
                    if dragging {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                    return;
                }
                let next = match key {
                    "left" if horizontal => first_size - step,
                    "right" if horizontal => first_size + step,
                    "up" if !horizontal => first_size - step,
                    "down" if !horizontal => first_size + step,
                    "home" => low,
                    "end" => high,
                    _ => return,
                }
                .clamp(low, high);
                if movable && next != first_size {
                    keyboard_resize(&px(next), window, cx);
                }
                cx.stop_propagation();
            })
            .child(
                div()
                    .bg(theme.colors.border)
                    .rounded(theme.radius.md)
                    .when(horizontal, |el| el.w(theme.space(1.)).h(theme.space(6.)))
                    .when(!horizontal, |el| el.h(theme.space(1.)).w(theme.space(6.))),
            );
        // Escape cancels a drag as the `Dismiss` action, so it wins over an
        // app's own Escape shortcut; with no drag it goes on to the app.
        let escape_state = state.clone();
        let mut handle = super::theme::primitives::dismiss::on_escape(handle, move |_, cx| {
            escape_state.update(cx, |state, _| state.drag.take().is_some())
        });
        for action in [
            AccessibleAction::Increment,
            AccessibleAction::Decrement,
            AccessibleAction::SetValue,
        ] {
            let resize = accessibility_resize.clone();
            handle = handle.on_a11y_action(action, move |data, window, cx| {
                let value = match (action, data) {
                    (AccessibleAction::Increment, _) => first_size + 8.,
                    (AccessibleAction::Decrement, _) => first_size - 8.,
                    (AccessibleAction::SetValue, Some(ActionData::NumericValue(value)))
                        if value.is_finite() =>
                    {
                        *value as f32
                    }
                    _ => return,
                }
                .clamp(low, high);
                if movable && value != first_size {
                    resize(&px(value), window, cx);
                }
            });
        }
        let panes = div()
            .flex()
            .flex_shrink_0()
            .when(horizontal, |el| el.w_full().min_w(least).h_full())
            .when(!horizontal, |el| {
                el.flex_col().h_full().min_h(least).w_full()
            })
            .child(
                div()
                    .flex_shrink_0()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .when(horizontal, |el| el.w(px(first_size)).h_full())
                    .when(!horizontal, |el| el.h(px(first_size)).w_full())
                    .child(self.first),
            )
            // The line takes the handle's place in the layout. The handle
            // paints after both panes, so its hit area stays on top of their
            // edges.
            .child(
                div()
                    .relative()
                    .flex_shrink_0()
                    .bg(theme.colors.border)
                    .when(horizontal, |el| el.w(px(HANDLE)).h_full())
                    .when(!horizontal, |el| el.h(px(HANDLE)).w_full())
                    .child(gpui_kit::deferred(handle)),
            )
            .child(
                // The rest of the space, but no more than the pane's limit:
                // past it the group leaves the space empty.
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .when(horizontal, |el| el.h_full().max_w(px(second_limits.max)))
                    .when(!horizontal, |el| el.w_full().max_h(px(second_limits.max)))
                    .child(self.second),
            );
        div()
            .id(self.id)
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_scroll()
            .child(
                canvas(
                    move |bounds, _, cx| {
                        // Draw again only when what the measured extent
                        // gives differs from what was just laid out: the
                        // first pane's size, or the limits the handle moves
                        // within, which before the first measure are the
                        // asked size alone and leave the handle still.
                        let (first, _, measured_low, measured_high) =
                            geometry(extent(axis, bounds), preferred, first_limits, second_limits);
                        measure_state.update(cx, |state, cx| {
                            state.bounds = bounds;
                            state.measured = true;
                            if (first, measured_low, measured_high) != (first_size, low, high) {
                                cx.notify();
                            }
                        });
                    },
                    move |_, _, window, _| {
                        // Capture-phase listeners keep a drag alive over expensive or occluding children.
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Capture {
                                return;
                            }
                            let Some((start, size)) = move_state.read(cx).drag else {
                                return;
                            };
                            if event.pressed_button != Some(MouseButton::Left) {
                                move_state.update(cx, |state, _| state.drag = None);
                                return;
                            }
                            let (_, _, low, high) = geometry(
                                extent(axis, move_state.read(cx).bounds),
                                size,
                                first_limits,
                                second_limits,
                            );
                            let next =
                                (size + coordinate(axis, event.position) - start).clamp(low, high);
                            resize(&px(next), window, cx);
                            cx.stop_propagation();
                        });
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture && event.button == MouseButton::Left
                            {
                                state.update(cx, |state, _| state.drag = None);
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(panes)
            .map(|base| super::theme::apply_style(base, &self.style))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sizes_obey_both_panes_and_small_windows_remain_scrollable() {
        let a = PaneLimits::new(px(160.), px(400.));
        let b = PaneLimits::new(px(240.), px(800.));
        let least = 160. + 240. + HANDLE;
        for width in [0., 200., least, 700., 2000.] {
            for desired in [-100., 200., 10000., f32::NAN] {
                let (first, second, low, high) = geometry(width, desired, a, b);
                assert!((160. ..=400.).contains(&first));
                assert!((240. ..=800.).contains(&second));
                assert!(first >= low && first <= high);
                if width < least {
                    assert_eq!(first + second + HANDLE, least);
                }
            }
        }
    }
}

#[cfg(test)]
mod interaction_tests {
    use super::*;
    use gpui_kit::{
        AppContext as _, Context, Modifiers, Render, TestAppContext, VisualTestContext, point,
    };
    struct View {
        size: Pixels,
        escaped: bool,
    }
    impl Render for View {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(700.))
                .h(px(300.))
                .on_key_down(cx.listener(|this, event: &gpui_kit::KeyDownEvent, _, _| {
                    if event.keystroke.key == "escape" {
                        this.escaped = true;
                    }
                }))
                .child(
                    Resizable::new("test.split", "Resize test", self.size)
                        .first(div())
                        .second(div())
                        .on_resize(cx.listener(|this, value: &Pixels, _, cx| {
                            this.size = *value;
                            cx.notify();
                        }))
                        .first_limits(PaneLimits::new(px(160.), px(400.)))
                        .second_limits(PaneLimits::new(px(240.), px(800.))),
                )
        }
    }
    /// Notes each pane's width, frame by frame.
    struct Recorded {
        width: Pixels,
        widths: Rc<std::cell::RefCell<Vec<(Pixels, Pixels)>>>,
    }
    impl Render for Recorded {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (first, second) = (self.widths.clone(), self.widths.clone());
            let pane = |note: Rc<std::cell::RefCell<Vec<(Pixels, Pixels)>>>, second: bool| {
                canvas(
                    move |bounds, _, _| {
                        let mut widths = note.borrow_mut();
                        if second {
                            if let Some(last) = widths.last_mut() {
                                last.1 = bounds.size.width;
                            }
                        } else {
                            widths.push((bounds.size.width, px(0.)));
                        }
                    },
                    |_, _, _, _| {},
                )
                .size_full()
            };
            div().w(self.width).h(px(300.)).child(
                Resizable::new("test.split", "Resize test", px(200.))
                    .first(pane(first, false))
                    .second(pane(second, true))
                    .first_limits(PaneLimits::new(px(160.), px(400.)))
                    .second_limits(PaneLimits::new(px(240.), px(800.))),
            )
        }
    }

    /// Every frame splits the group as asked: the one it first shows in,
    /// before it has measured itself, and the one after the window grows,
    /// before it has measured itself again.
    #[test]
    fn every_frame_splits_at_the_asked_size() {
        let dispatcher = gpui_kit::TestDispatcher::new(0);
        let mut cx = TestAppContext::build(dispatcher.clone(), None);
        cx.update(|cx| UiTheme::set(cx, UiTheme::neutral_light()));
        let widths = Rc::new(std::cell::RefCell::new(Vec::new()));
        let recorded = widths.clone();
        let window = cx.add_window(move |_, _| Recorded {
            width: px(700.),
            widths: recorded,
        });
        let draw = |cx: &mut TestAppContext| {
            cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
        };
        for _ in 0..2 {
            draw(&mut cx);
        }
        assert!(!widths.borrow().is_empty());
        assert!(
            widths
                .borrow()
                .iter()
                .all(|w| *w == (px(200.), px(700. - 200. - HANDLE))),
            "pane widths, frame by frame: {:?}",
            widths.borrow()
        );
        widths.borrow_mut().clear();
        window
            .update(&mut cx, |view, _, cx| {
                view.width = px(900.);
                cx.notify();
            })
            .unwrap();
        draw(&mut cx);
        assert!(!widths.borrow().is_empty());
        assert!(
            widths
                .borrow()
                .iter()
                .all(|w| *w == (px(200.), px(900. - 200. - HANDLE))),
            "pane widths after the resize, frame by frame: {:?}",
            widths.borrow()
        );
    }

    /// Counts the frames the group draws in, and the handle's limits in
    /// the last one, as its keyboard End reaches them.
    struct Limits {
        width: Pixels,
        frames: Rc<std::cell::Cell<usize>>,
    }
    impl Render for Limits {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let frames = self.frames.clone();
            div().w(self.width).h(px(300.)).child(
                Resizable::new("test.split", "Resize test", px(200.))
                    .first(
                        canvas(move |_, _, _| frames.set(frames.get() + 1), |_, _, _, _| {})
                            .size_full(),
                    )
                    .second(div())
                    .first_limits(PaneLimits::new(px(160.), px(400.)))
                    .second_limits(PaneLimits::new(px(240.), px(800.))),
            )
        }
    }

    /// The first frame knows only the asked size, so its handle moves within
    /// nothing. Once the group has measured itself it draws again with the
    /// real limits, though the first pane keeps its width, rather than
    /// leaving the handle still until something else draws.
    #[test]
    fn the_group_draws_again_once_it_knows_its_limits() {
        for width in [px(700.), px(0.)] {
            let dispatcher = gpui_kit::TestDispatcher::new(0);
            let mut cx = TestAppContext::build(dispatcher.clone(), None);
            cx.update(|cx| UiTheme::set(cx, UiTheme::neutral_light()));
            let frames = Rc::new(std::cell::Cell::new(0));
            let counted = frames.clone();
            let _window = cx.add_window(move |_, _| Limits {
                frames: counted,
                width,
            });
            // The window's first frame, and whatever it asks to draw.
            cx.run_until_parked();
            assert_eq!(frames.get(), 2, "the measured limits drew a second frame");
            // And no more: the second frame laid out what it measured.
            cx.run_until_parked();
            assert_eq!(frames.get(), 2);
        }
    }

    /// A group in a container collapsed to nothing, noting its first
    /// pane's width in every frame.
    struct Collapsed {
        widths: Rc<std::cell::RefCell<Vec<Pixels>>>,
    }
    impl Render for Collapsed {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let widths = self.widths.clone();
            // The window sizes its root element itself: the collapsed
            // container sits inside it.
            div().size_full().child(
                div().w(px(0.)).h(px(300.)).child(
                    Resizable::new("test.split", "Resize test", px(200.))
                        .first(
                            canvas(
                                move |bounds, _, _| widths.borrow_mut().push(bounds.size.width),
                                |_, _, _, _| {},
                            )
                            .size_full(),
                        )
                        .second(div())
                        .first_limits(PaneLimits::new(px(80.), px(400.))),
                ),
            )
        }
    }

    /// A group measured at zero width is measured: it lays out what it
    /// measured, the first pane at its 80px minimum, and keeps it. Taking
    /// zero for "not measured yet", it laid the pane out at the asked 200px
    /// every frame while the measure clamped it to 80px, and so asked for
    /// another frame every frame.
    #[test]
    fn a_collapsed_group_settles() {
        let dispatcher = gpui_kit::TestDispatcher::new(0);
        let mut cx = TestAppContext::build(dispatcher.clone(), None);
        cx.update(|cx| UiTheme::set(cx, UiTheme::neutral_light()));
        let widths = Rc::new(std::cell::RefCell::new(Vec::new()));
        let noted = widths.clone();
        let window = cx.add_window(move |_, _| Collapsed { widths: noted });
        cx.run_until_parked();
        let mut visual = VisualTestContext::from_window(window.into(), &cx);
        for _ in 0..3 {
            visual.update(|window, cx| window.draw(cx).clear(cx));
        }
        let widths = widths.borrow();
        // The first frame knows only the asked size; every later one has
        // what the group measured.
        assert_eq!(widths.first(), Some(&px(200.)));
        assert!(
            widths[1..].iter().all(|width| *width == px(80.)),
            "the first pane's width, frame by frame: {widths:?}"
        );
    }

    /// With the measured limits, the keyboard moves the handle across them.
    #[test]
    fn the_handle_moves_within_the_measured_limits() {
        let dispatcher = gpui_kit::TestDispatcher::new(0);
        let mut cx = TestAppContext::build(dispatcher.clone(), None);
        cx.update(|cx| UiTheme::set(cx, UiTheme::neutral_light()));
        let window = cx.add_window(|_, _| View {
            size: px(200.),
            escaped: false,
        });
        cx.run_until_parked();
        let mut visual = VisualTestContext::from_window(window.into(), &cx);
        let handle = visual.debug_bounds("resizable-handle").unwrap();
        visual.simulate_click(handle.center(), Modifiers::default());
        visual.simulate_keystrokes("end");
        assert_eq!(
            cx.read_window(&window, |view, cx| view.read(cx).size)
                .unwrap(),
            px(400.),
            "End moves to the first pane's measured maximum"
        );
    }

    /// Splits a `width` × `height` group with a 400px first pane, noting
    /// each pane's rendered bounds.
    struct Wide {
        vertical: bool,
        bounds: Rc<std::cell::RefCell<[Bounds<Pixels>; 2]>>,
    }
    impl Render for Wide {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let pane = |slot: usize, bounds: Rc<std::cell::RefCell<[Bounds<Pixels>; 2]>>| {
                canvas(
                    move |pane, _, _| bounds.borrow_mut()[slot] = pane,
                    |_, _, _, _| {},
                )
                .size_full()
            };
            let group = Resizable::new("test.split", "Resize test", px(400.))
                .first(pane(0, self.bounds.clone()))
                .second(pane(1, self.bounds.clone()))
                .first_limits(PaneLimits::new(px(160.), px(400.)))
                .second_limits(PaneLimits::new(px(240.), px(800.)));
            let group = if self.vertical {
                group.vertical()
            } else {
                group
            };
            div().size(px(2000.)).child(group)
        }
    }

    /// In a group with more room than both panes' maximums, the second
    /// pane stops at its maximum, across and down, in the first frame and
    /// after.
    #[test]
    fn the_second_pane_never_passes_its_maximum() {
        for vertical in [false, true] {
            let dispatcher = gpui_kit::TestDispatcher::new(0);
            let mut cx = TestAppContext::build(dispatcher.clone(), None);
            cx.update(|cx| UiTheme::set(cx, UiTheme::neutral_light()));
            let bounds = Rc::new(std::cell::RefCell::new([Bounds::default(); 2]));
            let noted = bounds.clone();
            let window = cx.add_window(move |_, _| Wide {
                vertical,
                bounds: noted,
            });
            let along = |bounds: Bounds<Pixels>| {
                if vertical {
                    bounds.size.height
                } else {
                    bounds.size.width
                }
            };
            for frame in 0..2 {
                cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
                    .unwrap();
                let [first, second] = *bounds.borrow();
                assert_eq!(along(first), px(400.), "vertical {vertical}, frame {frame}");
                assert_eq!(
                    along(second),
                    px(800.),
                    "vertical {vertical}, frame {frame}"
                );
            }
        }
    }

    #[test]
    fn the_handle_is_a_line_with_a_wider_hit_area_over_the_panes() {
        let dispatcher = gpui_kit::TestDispatcher::new(0);
        let mut cx = TestAppContext::build(dispatcher.clone(), None);
        cx.update(|cx| UiTheme::set(cx, UiTheme::neutral_light()));
        let window = cx.add_window(|_, _| View {
            size: px(200.),
            escaped: false,
        });
        for _ in 0..2 {
            cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
        }
        let mut visual = VisualTestContext::from_window(window.into(), &cx);
        // The line is the 1px from 200 to 201; the hit area spreads 3.5px
        // over each pane's edge.
        let hit = visual.debug_bounds("resizable-handle").unwrap();
        assert_eq!(hit.size.width, px(HIT));
        assert_eq!(hit.left(), px(200. - (HIT - HANDLE) / 2.));
        // A press over the second pane's edge still drags the divider.
        let from = point(px(203.), hit.center().y);
        visual.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        visual.simulate_mouse_move(
            point(from.x + px(40.), from.y),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        visual.simulate_mouse_up(
            point(from.x + px(40.), from.y),
            MouseButton::Left,
            Modifiers::default(),
        );
        assert_eq!(
            cx.read_window(&window, |view, cx| view.read(cx).size)
                .unwrap(),
            px(240.)
        );
    }

    #[test]
    fn pointer_and_keyboard_share_bounds_and_release_ends_drag() {
        // Declared first so it is dropped after `cx`: GPUI Kit 0.8 deadlocks when
        // an app is dropped after its test scheduler.
        let dispatcher = gpui_kit::TestDispatcher::new(0);
        let mut cx = TestAppContext::build(dispatcher.clone(), None);
        cx.update(|cx| UiTheme::set(cx, UiTheme::neutral_light()));
        let window = cx.add_window(|_, _| View {
            size: px(200.),
            escaped: false,
        });
        for _ in 0..2 {
            cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
        }
        let mut visual = VisualTestContext::from_window(window.into(), &cx);
        let handle = visual.debug_bounds("resizable-handle").unwrap().center();
        visual.simulate_mouse_down(handle, MouseButton::Left, Modifiers::default());
        visual.simulate_mouse_move(
            point(handle.x + px(80.), handle.y),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        visual.simulate_mouse_up(
            point(handle.x + px(80.), handle.y),
            MouseButton::Left,
            Modifiers::default(),
        );
        assert_eq!(
            cx.read_window(&window, |view, cx| view.read(cx).size)
                .unwrap(),
            px(280.)
        );
        visual.simulate_mouse_move(point(px(600.), handle.y), None, Modifiers::default());
        assert_eq!(
            cx.read_window(&window, |view, cx| view.read(cx).size)
                .unwrap(),
            px(280.)
        );
        let handle = visual.debug_bounds("resizable-handle").unwrap().center();
        visual.simulate_mouse_down(handle, MouseButton::Left, Modifiers::default());
        visual.simulate_keystrokes("escape");
        assert!(
            !cx.read_window(&window, |view, cx| view.read(cx).escaped)
                .unwrap()
        );
        visual.simulate_mouse_move(
            point(px(600.), handle.y),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        assert_eq!(
            cx.read_window(&window, |view, cx| view.read(cx).size)
                .unwrap(),
            px(280.)
        );
        visual.simulate_mouse_up(handle, MouseButton::Left, Modifiers::default());
        visual.simulate_keystrokes("escape");
        assert!(
            cx.read_window(&window, |view, cx| view.read(cx).escaped)
                .unwrap()
        );
        visual.simulate_keystrokes("right");
        assert_eq!(
            cx.read_window(&window, |view, cx| view.read(cx).size)
                .unwrap(),
            px(288.)
        );
        visual.simulate_keystrokes("home");
        assert_eq!(
            cx.read_window(&window, |view, cx| view.read(cx).size)
                .unwrap(),
            px(160.)
        );
        visual.simulate_keystrokes("end");
        assert_eq!(
            cx.read_window(&window, |view, cx| view.read(cx).size)
                .unwrap(),
            px(400.)
        );
    }
}

impl gpui_kit::Styled for Resizable {
    fn style(&mut self) -> &mut gpui_kit::StyleRefinement {
        &mut self.style
    }
}
