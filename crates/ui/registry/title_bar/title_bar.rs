//! Nova custom window title bar with platform window controls.
//!
//! Behavior follows GPUI Kit 0.8.1's `TitleBar`: the bar drags the window,
//! double-clicks zoom it, macOS keeps its traffic lights, and Windows and
//! client-decorated Linux windows get minimize, maximize and close controls.

use std::rc::Rc;

use gpui_icons::{LucideIcon, lucide};
use gpui_kit::{
    AnyElement, App, ClickEvent, Decorations, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement, Pixels, Point, RenderOnce, SharedString, StatefulInteractiveElement as _,
    Styled, TitlebarOptions, Window, WindowControlArea, WindowOptions, div,
    prelude::FluentBuilder as _, px,
};

use super::theme::{UiTheme, apply_style, primitives::press};

type CloseHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Title bar height, matching GPUI Kit so the traffic lights stay centered.
pub const TITLE_BAR_HEIGHT: gpui_kit::Pixels = px(34.);

/// Window options for a window that draws a `TitleBar`. Spread your own options
/// over these: `WindowOptions { ..title_bar_window_options() }`.
pub fn title_bar_window_options() -> WindowOptions {
    gpui_kit::component::TitleBar::window_options()
}

/// macOS titlebar options that place the traffic lights inside a `TitleBar`.
pub fn title_bar_options() -> TitlebarOptions {
    gpui_kit::component::TitleBar::title_bar_options()
}

/// A draggable title bar that hosts application content, such as a search
/// field or workspace switcher, beside the platform window controls.
#[derive(IntoElement)]
pub struct TitleBar {
    style: gpui_kit::StyleRefinement,
    children: Vec<AnyElement>,
    on_close: Option<CloseHandler>,
    page: bool,
}

impl TitleBar {
    /// Creates an empty title bar.
    pub fn new() -> Self {
        Self {
            style: gpui_kit::StyleRefinement::default(),
            children: Vec::new(),
            on_close: None,
            page: false,
        }
    }

    /// Draws the bar in the page's muted colors and not the sidebar's: for
    /// a window with no sidebar under the bar, such as a settings window,
    /// where a theme's dark sidebar color would sit alone above a light page.
    pub fn page(mut self, value: bool) -> Self {
        self.page = value;
        self
    }

    /// Runs instead of closing the window when the close control is clicked on
    /// Linux, for example to hide to the tray. Windows and macOS close natively.
    pub fn on_close(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }
}

impl Default for TitleBar {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for TitleBar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Styled for TitleBar {
    fn style(&mut self) -> &mut gpui_kit::StyleRefinement {
        &mut self.style
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Control {
    Minimize,
    Maximize,
    Restore,
    Close,
}

impl Control {
    fn icon(self) -> LucideIcon {
        match self {
            Self::Minimize => LucideIcon::Minus,
            Self::Maximize => LucideIcon::Square,
            Self::Restore => LucideIcon::Copy,
            Self::Close => LucideIcon::X,
        }
    }
    fn text(self) -> super::theme::UiText {
        use super::theme::UiText;
        match self {
            Self::Minimize => UiText::Minimize,
            Self::Maximize => UiText::Maximize,
            Self::Restore => UiText::Restore,
            Self::Close => UiText::Close,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Minimize => "Minimize",
            Self::Maximize => "Maximize",
            Self::Restore => "Restore",
            Self::Close => "Close",
        }
    }
    fn area(self) -> WindowControlArea {
        match self {
            Self::Minimize => WindowControlArea::Min,
            Self::Maximize | Self::Restore => WindowControlArea::Max,
            Self::Close => WindowControlArea::Close,
        }
    }
}

fn control(
    kind: Control,
    on_close: Option<CloseHandler>,
    on_sidebar: bool,
    theme: &UiTheme,
    cx: &App,
) -> impl IntoElement {
    let colors = theme.colors;
    // On the title bar the controls sit on the sidebar's color, which a
    // theme may make dark beside a light page.
    let rest = if on_sidebar {
        colors.sidebar_muted_foreground()
    } else {
        colors.muted_foreground
    };
    let (hover_bg, hover_fg) = if kind == Control::Close {
        (colors.destructive, colors.destructive_foreground)
    } else if on_sidebar {
        (colors.sidebar_accent, colors.sidebar_accent_foreground)
    } else {
        (colors.accent, colors.accent_foreground)
    };
    div()
        .id(SharedString::from(kind.label()))
        .aria_label(super::theme::locale::text(cx, kind.text()))
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .w(px(46.))
        .h_full()
        .text_color(rest)
        .hover(move |style| style.bg(hover_bg).text_color(hover_fg))
        .when(cfg!(target_os = "windows"), |this| {
            this.window_control_area(kind.area())
        })
        .when(cfg!(target_os = "linux"), |this| {
            this.on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                match kind {
                    Control::Minimize => window.minimize_window(),
                    Control::Maximize | Control::Restore => window.zoom_window(),
                    Control::Close => match &on_close {
                        Some(handler) => handler(event, window, cx),
                        None => window.remove_window(),
                    },
                }
            })
        })
        .child(
            lucide(kind.icon())
                .size(if kind == Control::Close {
                    theme.space(4.)
                } else {
                    theme.space(3.5)
                })
                .text_color(rest),
        )
}

/// How far the pointer travels from a press before the press drags the
/// window, so a click that wobbles a pixel stays a click.
pub const WINDOW_DRAG_THRESHOLD: Pixels = px(4.);

#[derive(Default)]
struct DragState {
    /// Where a press that may drag the window went down, until it drags the
    /// window or ends.
    pressed_at: Option<Point<Pixels>>,
    /// The last press was a control's inside the area.
    control: bool,
}

/// Who the press being dispatched belongs to. The controls' listeners run
/// before the area's.
#[derive(Clone, Copy, PartialEq)]
enum Press {
    /// The area's own empty space.
    Empty,
    /// A control that only clicks: it claimed the press ([`press::claim`]),
    /// as gpuicn's buttons and links do. It keeps a press that stays within
    /// [`WINDOW_DRAG_THRESHOLD`]; past that the press drags the window.
    Click,
    /// A control that may drag with the press: it claimed it for that
    /// ([`press::claim_drag`]), or it moved focus without claiming it, as text
    /// fields, sliders and resize handles do. Its press never drags the window.
    Own,
}

fn press_owner(window: &Window, cx: &App) -> Press {
    if press::drag_claimed(cx) {
        Press::Own
    } else if press::claimed(cx) {
        Press::Click
    } else if window.default_prevented() {
        Press::Own
    } else {
        Press::Empty
    }
}

/// Whether this window draws its own minimize, maximize and close controls:
/// Windows, and Linux under client-side decorations. macOS keeps its traffic
/// lights, a server-decorated Linux window gets the window manager's, and the
/// web, iOS and Android have none.
pub fn draws_window_controls(window: &Window) -> bool {
    let client_decorated = matches!(window.window_decorations(), Decorations::Client { .. });
    let is_linux = cfg!(target_os = "linux");
    let is_mobile = cfg!(any(target_os = "ios", target_os = "android"));
    !cfg!(target_os = "macos")
        && !cfg!(target_family = "wasm")
        && !is_mobile
        && (!is_linux || client_decorated)
}

/// The left inset that keeps content clear of the macOS traffic lights, 80px
/// outside full screen; zero elsewhere.
pub fn traffic_light_inset(window: &Window) -> gpui_kit::Pixels {
    if cfg!(target_os = "macos") && !window.is_fullscreen() {
        px(80.)
    } else {
        px(0.)
    }
}

/// Makes `element` drag the window as a title bar does, for an app without a
/// `TitleBar` whose pane headers or sidebar top are the window's top edge:
/// dragging it moves the window once the pointer has gone
/// [`WINDOW_DRAG_THRESHOLD`], a double-click zooms it (macOS follows the
/// user's titlebar double-click preference), and on client-decorated Linux a
/// right-click opens the window menu.
///
/// A button inside keeps a click that wobbles less than the threshold and
/// its double-clicks; dragging it further moves the window, as a toolbar
/// button does on macOS. A control that drags with the press (a text field,
/// slider, resize handle, an `on_drag` source, or anything that claims the
/// press with [`press::claim_drag`]) never moves the window. Does nothing on
/// the web. `id` keys the drag state, so give each area in a window its own.
pub fn window_drag_area<E>(
    id: impl Into<gpui_kit::ElementId>,
    element: E,
    window: &mut Window,
    cx: &mut App,
) -> E
where
    E: gpui_kit::StatefulInteractiveElement + gpui_kit::base::InteractiveElementExt + IntoElement,
{
    if cfg!(target_family = "wasm") {
        return element;
    }
    let state = window.use_keyed_state(id, cx, |_, _| DragState::default());
    let client_decorated = matches!(window.window_decorations(), Decorations::Client { .. });
    let zoom = state.clone();
    element
        // A claim lasts until the next press, which may land on this area's
        // empty space.
        .capture_any_mouse_down(|_, _, cx| press::reset(cx))
        .on_double_click(move |_, window, cx| {
            if zoom.read(cx).control {
                return;
            }
            if cfg!(target_os = "macos") {
                window.titlebar_double_click();
            } else if cfg!(target_os = "linux") {
                window.zoom_window();
            }
        })
        .when(cfg!(target_os = "linux") && client_decorated, |el| {
            el.on_mouse_down(MouseButton::Right, |event, window, cx| {
                if press_owner(window, cx) == Press::Empty {
                    window.show_window_menu(event.position)
                }
            })
        })
        .on_mouse_down_out(window.listener_for(&state, |state, _, _, _| {
            state.pressed_at = None;
        }))
        .on_mouse_down(
            MouseButton::Left,
            window.listener_for(
                &state,
                |state, event: &gpui_kit::MouseDownEvent, window, cx| {
                    let owner = press_owner(window, cx);
                    state.control = owner != Press::Empty;
                    state.pressed_at = (owner != Press::Own).then_some(event.position);
                },
            ),
        )
        .on_mouse_up(
            MouseButton::Left,
            window.listener_for(&state, |state, _, _, _| state.pressed_at = None),
        )
        .on_mouse_move(window.listener_for(
            &state,
            |state, event: &gpui_kit::MouseMoveEvent, window, cx| {
                let Some(pressed_at) = state.pressed_at else {
                    return;
                };
                // The release can land outside the area, where its mouse up
                // never reaches it. An `on_drag` source inside has its drag.
                if !event.dragging() || cx.has_active_drag() {
                    state.pressed_at = None;
                } else if (event.position - pressed_at).magnitude()
                    > f64::from(f32::from(WINDOW_DRAG_THRESHOLD))
                {
                    // The platform's move takes the pointer and its release,
                    // so a button pressed here never sees its click.
                    state.pressed_at = None;
                    window.start_window_move();
                }
            },
        ))
        .window_control_area(WindowControlArea::Drag)
}

/// The minimize, maximize (or restore) and close controls a `TitleBar` draws,
/// on their own, for the end of a pane header in a window without a title
/// bar. Renders nothing where [`draws_window_controls`] is false.
#[derive(IntoElement)]
pub struct WindowControls {
    style: gpui_kit::StyleRefinement,
    on_close: Option<CloseHandler>,
    on_sidebar: bool,
}

impl WindowControls {
    /// Creates the controls for the current window.
    pub fn new() -> Self {
        Self {
            style: gpui_kit::StyleRefinement::default(),
            on_close: None,
            on_sidebar: false,
        }
    }

    /// Runs instead of closing the window when close is clicked on Linux, as
    /// [`TitleBar::on_close`] does.
    pub fn on_close(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }
}

impl Default for WindowControls {
    fn default() -> Self {
        Self::new()
    }
}

impl Styled for WindowControls {
    fn style(&mut self) -> &mut gpui_kit::StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for WindowControls {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let supported = window.window_controls();
        let maximized = window.is_maximized();
        let row =
            div()
                .flex()
                .h_full()
                .flex_shrink_0()
                .when(draws_window_controls(window), |row| {
                    // On Windows GPUI asks the title bar's drag area before
                    // the controls' own areas, so without this the whole bar
                    // answers "caption" and a click on maximize does nothing.
                    row.when(cfg!(target_os = "windows"), |row| row.occlude())
                        .when(supported.minimize, |row| {
                            row.child(control(
                                Control::Minimize,
                                None,
                                self.on_sidebar,
                                &theme,
                                cx,
                            ))
                        })
                        .when(supported.maximize, |row| {
                            row.child(control(
                                if maximized {
                                    Control::Restore
                                } else {
                                    Control::Maximize
                                },
                                None,
                                self.on_sidebar,
                                &theme,
                                cx,
                            ))
                        })
                        .child(control(
                            Control::Close,
                            self.on_close.clone(),
                            self.on_sidebar,
                            &theme,
                            cx,
                        ))
                });
        apply_style(row, &self.style)
    }
}

impl RenderOnce for TitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let is_web = cfg!(target_family = "wasm");
        let left_inset = traffic_light_inset(window).max(theme.space(3.));
        let bar = div()
            .id("title-bar")
            .flex_shrink_0()
            .w_full()
            .h(TITLE_BAR_HEIGHT)
            .flex()
            .items_center()
            .pl(left_inset)
            .border_b_1()
            .map(|bar| {
                if self.page {
                    bar.border_color(theme.colors.border)
                        .bg(theme.colors.muted)
                        .text_color(theme.colors.foreground)
                } else {
                    bar.border_color(theme.colors.sidebar_border)
                        .bg(theme.colors.sidebar)
                        .text_color(theme.colors.sidebar_foreground)
                }
            })
            .font_family(theme.fonts.body.clone())
            .text_size(theme.text(13.));
        let bar = window_drag_area("title-bar.drag", bar, window, cx);
        let mut controls = WindowControls::new();
        controls.on_close = self.on_close.clone();
        controls.on_sidebar = !self.page;
        let bar = bar
            .child(
                div()
                    .id("title-bar-content")
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(theme.space(2.))
                    .when(!is_web, |content| {
                        content.window_control_area(WindowControlArea::Drag)
                    })
                    .children(self.children),
            )
            .child(controls);
        apply_style(bar, &self.style)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{
        Context, FocusHandle, Modifiers, Render, TestAppContext, VisualTestContext, point,
    };
    use std::{cell::Cell, rc::Rc};

    /// A header that drags the window: a button at 0 to 30px, a handle that
    /// claims its presses for a drag of its own at 100 to 130px, a focusable
    /// field at 150 to 190px, and empty space from 190px on.
    struct Header {
        clicks: Rc<Cell<usize>>,
        field: FocusHandle,
    }

    impl Render for Header {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.clicks.clone();
            let header = div()
                .id("header")
                .absolute()
                .top_0()
                .left_0()
                .w(px(400.))
                .h(px(40.));
            let at = |left: f32| {
                div()
                    .absolute()
                    .top_0()
                    .left(px(left))
                    .w(px(30.))
                    .h(px(30.))
            };
            window_drag_area("header.drag", header, window, cx)
                .child(
                    super::super::button::Button::new("more")
                        .w(px(30.))
                        .h(px(30.))
                        .aria_label("More")
                        .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
                )
                .child(press::claim_drag(at(100.).id("handle")))
                .child(at(150.).w(px(40.)).id("field").track_focus(&self.field))
        }
    }

    fn header(cx: &mut TestAppContext) -> (Rc<Cell<usize>>, &mut VisualTestContext) {
        cx.update(super::super::theme::init);
        let clicks = Rc::new(Cell::new(0));
        let (_, visual) = cx.add_window_view({
            let clicks = clicks.clone();
            move |_, cx| Header {
                clicks,
                field: cx.focus_handle(),
            }
        });
        visual.update(|window, cx| window.draw(cx).clear(cx));
        (clicks, visual)
    }

    fn press(visual: &mut VisualTestContext, at: Point<Pixels>, count: usize) {
        visual.simulate_event(gpui_kit::MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count: count,
            first_mouse: false,
        });
    }

    fn release(visual: &mut VisualTestContext, at: Point<Pixels>, count: usize) {
        visual.simulate_event(gpui_kit::MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count: count,
        });
    }

    fn drag_to(visual: &mut VisualTestContext, at: Point<Pixels>) {
        visual.simulate_mouse_move(at, Some(MouseButton::Left), Modifiers::default());
    }

    // The test window panics on `start_window_move` and `zoom`, so each test
    // below fails if the press reaches the window instead of the button.

    #[gpui_kit::test]
    fn a_press_that_wobbles_on_a_button_stays_a_click(cx: &mut TestAppContext) {
        let (clicks, visual) = header(cx);
        let at = point(px(15.), px(15.));
        press(visual, at, 1);
        drag_to(visual, point(px(16.), px(15.)));
        drag_to(visual, point(px(17.), px(17.)));
        release(visual, point(px(17.), px(17.)), 1);
        assert_eq!(clicks.get(), 1);
    }

    // Past the threshold the platform's move takes the pointer, release
    // included, so the button's click never comes.
    #[gpui_kit::test]
    #[should_panic(expected = "not implemented")]
    fn dragging_a_button_past_the_threshold_moves_the_window(cx: &mut TestAppContext) {
        let (clicks, visual) = header(cx);
        press(visual, point(px(15.), px(15.)), 1);
        drag_to(visual, point(px(17.), px(17.)));
        assert_eq!(clicks.get(), 0);
        drag_to(visual, point(px(25.), px(15.)));
    }

    #[gpui_kit::test]
    fn a_control_with_a_drag_of_its_own_never_moves_the_window(cx: &mut TestAppContext) {
        let (_, visual) = header(cx);
        // A handle that claims its presses for its drag, then a field that
        // takes focus on a press (and may select text by dragging).
        for from in [point(px(115.), px(15.)), point(px(170.), px(15.))] {
            press(visual, from, 1);
            drag_to(visual, from + point(px(2.), px(0.)));
            drag_to(visual, from + point(px(60.), px(5.)));
            release(visual, from + point(px(60.), px(5.)), 1);
        }
    }

    #[gpui_kit::test]
    fn a_double_click_on_a_button_is_the_buttons_alone(cx: &mut TestAppContext) {
        let (clicks, visual) = header(cx);
        let at = point(px(15.), px(15.));
        for count in 1..=2 {
            press(visual, at, count);
            release(visual, at, count);
        }
        assert_eq!(clicks.get(), 2);
    }

    #[gpui_kit::test]
    fn a_wobble_on_empty_space_does_not_drag(cx: &mut TestAppContext) {
        let (_, visual) = header(cx);
        press(visual, point(px(200.), px(20.)), 1);
        drag_to(visual, point(px(202.), px(21.)));
        release(visual, point(px(202.), px(21.)), 1);
        // The button is up, so a later move over the area drags nothing.
        visual.simulate_mouse_move(point(px(300.), px(20.)), None, Modifiers::default());
    }

    #[gpui_kit::test]
    #[should_panic(expected = "not implemented")]
    fn dragging_empty_space_moves_the_window(cx: &mut TestAppContext) {
        let (_, visual) = header(cx);
        press(visual, point(px(200.), px(20.)), 1);
        drag_to(visual, point(px(210.), px(20.)));
    }
}
