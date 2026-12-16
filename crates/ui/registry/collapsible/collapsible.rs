//! Nova presentation for GPUI Kit's controlled collapsible region.
use super::theme::{UiTheme, primitives::text};
use gpui_kit::base::Button;
pub use gpui_kit::base::Collapsible;
use gpui_kit::{
    App, Div, ElementId, InteractiveElement as _, StatefulInteractiveElement as _, Styled, Window,
    div, px,
};

/// Creates a controlled region that reveals and removes its content with theme motion.
pub fn collapsible(
    id: impl Into<ElementId>,
    open: bool,
    window: &mut Window,
    cx: &mut App,
) -> Collapsible {
    let id = id.into();
    let presence = super::theme::presence(id.clone(), open, window, cx);
    let visible = presence.should_render() && (open || presence.progress > 0.);
    let mut region = Collapsible::new().open(visible);
    if visible {
        region = region.reveal(id, presence.progress);
    }
    region
        .flex()
        .flex_col()
        .font_family(UiTheme::read(cx).fonts.body.clone())
}
/// Creates an accessible trigger. Update the caller's open state in its click handler.
pub fn collapsible_trigger(id: impl Into<ElementId>, open: bool, cx: &App) -> Button {
    let theme = UiTheme::read(cx);
    let colors = theme.colors;
    Button::new(id)
        .aria_expanded(open)
        .px(theme.space(2.5))
        // 3px around a 20px line keeps the 26px row GPUI Kit's 14px line
        // box gave, without clipping a truncated label's descenders.
        .py(px(3.))
        .rounded(theme.radius.lg)
        .border_1()
        .border_color(colors.background.opacity(0.))
        .text_size(theme.text(14.))
        .line_height(text::line_height(theme, theme.text(14.)))
        .text_color(colors.foreground)
        .cursor_pointer()
        .hover(move |s| s.bg(colors.muted))
        .focus_visible(move |s| s.border_color(colors.ring))
}
/// Creates the disclosure content's text treatment.
pub fn collapsible_content(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    div()
        .w_full()
        .pt(theme.space(2.))
        .overflow_hidden()
        .font_family(theme.fonts.body.clone())
        .text_size(theme.text(14.))
        .text_color(theme.colors.foreground)
}

/// The default height above which [`ShowMore`] collapses its content, as in
/// Mattermost's long posts.
pub const SHOW_MORE_HEIGHT: gpui_kit::Pixels = gpui_kit::px(600.);

/// Whether the content is expanded, and whether it is taller than the limit.
#[derive(Default)]
struct ShowMoreState {
    expanded: bool,
    overflows: bool,
}

/// What each [`ShowMore`] knew when it last showed, by id, for content that
/// leaves the screen and comes back, such as a message in a channel opened
/// again: whether it overflowed, so it collapses in its first frame, and
/// whether the reader expanded it, so it comes back expanded.
#[derive(Default)]
struct ShowMoreMeasures {
    overflows: std::collections::HashMap<ElementId, bool>,
    expanded: std::collections::HashSet<ElementId>,
}

impl gpui_kit::Global for ShowMoreMeasures {}

/// How many ids [`ShowMoreMeasures`] keeps of each before it starts over.
const SHOW_MORE_REMEMBERED: usize = 4096;

impl ShowMoreMeasures {
    fn get(id: &ElementId, cx: &App) -> Option<bool> {
        cx.try_global::<Self>()?.overflows.get(id).copied()
    }

    fn remember(id: &ElementId, overflows: bool, cx: &mut App) {
        if Self::get(id, cx) == Some(overflows) {
            return;
        }
        let measures = &mut cx.default_global::<Self>().overflows;
        if measures.len() >= SHOW_MORE_REMEMBERED {
            measures.clear();
        }
        measures.insert(id.clone(), overflows);
    }

    fn expanded(id: &ElementId, cx: &App) -> bool {
        cx.try_global::<Self>()
            .is_some_and(|memory| memory.expanded.contains(id))
    }

    fn set_expanded(id: &ElementId, expanded: bool, cx: &mut App) {
        let ids = &mut cx.default_global::<Self>().expanded;
        if !expanded {
            ids.remove(id);
            return;
        }
        if ids.len() >= SHOW_MORE_REMEMBERED {
            ids.clear();
        }
        ids.insert(id.clone());
    }
}

type ToggleHandler = std::rc::Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// Long content clipped to a height with a fade and a "Show more" link,
/// such as a pasted log in a chat message. Content that fits shows as is.
///
/// It remembers by id whether the reader expanded it, also when the content
/// leaves the screen and comes back, for as long as the app runs; pass
/// `expanded` and `on_toggle` to keep that state elsewhere.
///
/// Whether the content overflows is known once it has laid out. Until then
/// it uses what it measured the last time content with the same id showed,
/// or else [`ShowMore::estimated_height`], so content that comes back or
/// that the app can size roughly is collapsed from its first frame.
#[derive(gpui_kit::IntoElement)]
pub struct ShowMore {
    id: ElementId,
    content: gpui_kit::AnyElement,
    max_height: gpui_kit::Pixels,
    estimated_height: Option<gpui_kit::Pixels>,
    expanded: Option<bool>,
    on_toggle: Option<ToggleHandler>,
    fade: Option<gpui_kit::Hsla>,
    divider: bool,
}

impl ShowMore {
    /// Wraps `content`. Keep `id` stable for the content and unique in the
    /// app: what it measures is remembered by `id`.
    pub fn new(id: impl Into<ElementId>, content: impl gpui_kit::IntoElement) -> Self {
        Self {
            id: id.into(),
            content: content.into_any_element(),
            max_height: SHOW_MORE_HEIGHT,
            estimated_height: None,
            expanded: None,
            on_toggle: None,
            fade: None,
            divider: false,
        }
    }
    /// The height above which the content collapses; 600 px by default.
    pub fn max_height(mut self, height: gpui_kit::Pixels) -> Self {
        self.max_height = height;
        self
    }
    /// A rough height for the content, for example from its line count, that
    /// decides whether it starts collapsed before it has been measured. The
    /// measured height replaces it once the content lays out.
    pub fn estimated_height(mut self, height: gpui_kit::Pixels) -> Self {
        self.estimated_height = Some(height);
        self
    }
    /// Controls whether the content is expanded.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }
    /// Runs with the new expanded state when Show more or Show less is
    /// pressed.
    pub fn on_toggle(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(std::rc::Rc::new(handler));
        self
    }
    /// The color the clipped content fades into: the surface behind it,
    /// the theme background by default.
    pub fn fade_color(mut self, color: impl Into<gpui_kit::Hsla>) -> Self {
        self.fade = Some(color.into());
        self
    }
    /// Shows Show more and Show less as Mattermost does: an outlined
    /// button centred on a rule across the content's width. The whole row,
    /// at least 32 px tall, takes the click. The default is a small link
    /// under the content.
    pub fn divider_button(mut self) -> Self {
        self.divider = true;
        self
    }
}

/// The least height of a [`ShowMore::divider_button`] row, which takes the
/// click across the content's width.
const DIVIDER_ROW_HEIGHT: gpui_kit::Pixels = gpui_kit::px(32.);

impl gpui_kit::RenderOnce for ShowMore {
    fn render(self, window: &mut Window, cx: &mut App) -> impl gpui_kit::IntoElement {
        use gpui_icons::{LucideIcon, lucide};
        use gpui_kit::base::ElementExt as _;
        use gpui_kit::{IntoElement as _, ParentElement as _, prelude::FluentBuilder as _};

        use super::theme::{UiText, locale};

        let theme = UiTheme::read(cx).clone();
        let limit = self.max_height;
        let (id, estimate) = (self.id.clone(), self.estimated_height);
        let state = window.use_keyed_state((self.id.clone(), "show-more"), cx, move |_, cx| {
            ShowMoreState {
                expanded: ShowMoreMeasures::expanded(&id, cx),
                overflows: ShowMoreMeasures::get(&id, cx)
                    .or_else(|| estimate.map(|height| height > limit))
                    .unwrap_or(false),
            }
        });
        let (stored, overflows) = {
            let state = state.read(cx);
            (state.expanded, state.overflows)
        };
        let expanded = self.expanded.unwrap_or(stored);
        let fade = self.fade.unwrap_or_else(|| theme.colors.background.into());
        let (measured, measured_id) = (state.clone(), self.id.clone());
        let clip = div()
            .relative()
            .when(!expanded, |clip| clip.max_h(limit).overflow_hidden())
            .child(
                div()
                    .on_prepaint(move |bounds, _, cx| {
                        // The content's natural height, measured inside the
                        // clip, decides whether there is more to show.
                        let overflows = bounds.size.height > limit + gpui_kit::px(0.5);
                        ShowMoreMeasures::remember(&measured_id, overflows, cx);
                        if measured.read(cx).overflows != overflows {
                            measured.update(cx, |state, cx| {
                                state.overflows = overflows;
                                cx.notify();
                            });
                        }
                    })
                    .child(self.content),
            )
            .when(overflows && !expanded, |clip| {
                clip.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(theme.space(16.))
                        .bg(gpui_kit::linear_gradient(
                            180.,
                            gpui_kit::linear_color_stop(fade.opacity(0.), 0.),
                            gpui_kit::linear_color_stop(fade, 1.),
                        )),
                )
            });
        let label = locale::text(
            cx,
            if expanded {
                UiText::ShowLess
            } else {
                UiText::ShowMore
            },
        );
        let toggle_state = state.clone();
        let on_toggle = self.on_toggle;
        let colors = theme.colors;
        let focus_theme = theme.clone();
        let toggle_id = self.id.clone();
        let chevron = lucide(if expanded {
            LucideIcon::ChevronUp
        } else {
            LucideIcon::ChevronDown
        })
        .size(theme.space(3.5))
        .text_color(colors.link());
        let button = super::theme::primitives::press::claim(gpui_kit::base::Button::new((
            self.id.clone(),
            "toggle",
        )))
        .aria_label(label.clone())
        .aria_expanded(expanded)
        .cursor_pointer()
        .focus_visible(move |style| super::theme::primitives::focus::ring(style, &focus_theme))
        .on_click(move |_, window, cx| {
            let next = !expanded;
            ShowMoreMeasures::set_expanded(&toggle_id, next, cx);
            toggle_state.update(cx, |state, cx| {
                state.expanded = next;
                cx.notify();
            });
            if let Some(handler) = &on_toggle {
                handler(&next, window, cx);
            }
        });
        let text_style = |element: gpui_kit::Div| {
            element
                .flex()
                .items_center()
                .gap(theme.space(1.))
                .text_size(theme.text(13.))
                .line_height(text::line_height(&theme, theme.text(13.)))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(colors.link())
        };
        let toggle = if self.divider {
            // A rule each side of an outlined button; the whole row clicks.
            let rule = || div().flex_1().h(gpui_kit::px(1.)).bg(colors.border);
            button
                .group(SHOW_MORE_GROUP)
                .w_full()
                .min_h(DIVIDER_ROW_HEIGHT)
                .flex()
                .items_center()
                .gap(theme.space(3.))
                .py(theme.space(1.))
                .rounded(theme.radius.sm)
                .child(rule())
                .child(
                    text_style(div())
                        .px(theme.space(2.5))
                        .py(theme.space(1.))
                        .rounded(theme.radius.sm)
                        .border_1()
                        .border_color(colors.border)
                        .bg(colors.background)
                        .group_hover(SHOW_MORE_GROUP, move |style| style.bg(colors.muted))
                        .child(chevron)
                        .child(label),
                )
                .child(rule())
                .into_any_element()
        } else {
            div()
                .flex()
                .child(
                    button
                        .flex()
                        .items_center()
                        .gap(theme.space(1.))
                        .rounded(theme.radius.sm)
                        .text_size(theme.text(13.))
                        .line_height(text::line_height(&theme, theme.text(13.)))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(colors.link())
                        .hover(|style| style.underline())
                        .child(chevron)
                        .child(label),
                )
                .into_any_element()
        };
        div()
            .id(self.id.clone())
            .flex()
            .flex_col()
            .child(clip)
            .when(overflows, |column| {
                column.child(div().pt(theme.space(1.)).child(toggle))
            })
    }
}

/// The group a [`ShowMore::divider_button`] row's button hovers with.
const SHOW_MORE_GROUP: &str = "show-more-toggle";

#[cfg(test)]
mod show_more_tests {
    use super::ShowMore;
    use gpui_kit::{
        Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _,
        TestAppContext, VisualTestContext, Window, div, prelude::FluentBuilder as _, px,
        test::TestQueryExt as _,
    };

    struct Post(f32);

    impl Render for Post {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().flex().flex_col().items_start().child(
                div().w(px(400.)).debug_selector(|| "post".into()).child(
                    ShowMore::new("post", div().h(px(self.0)).w_full()).max_height(px(200.)),
                ),
            )
        }
    }

    /// Holds the post in a cached view, as an app that caches its panes
    /// does: the post renders again only when its own state notifies.
    struct Pane(gpui_kit::Entity<Post>);

    impl Render for Pane {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let style = gpui_kit::StyleRefinement::default().size_full();
            div()
                .size_full()
                .child(gpui_kit::AnyView::from(self.0.clone()).cached(style))
        }
    }

    fn post(height: f32, cx: &mut TestAppContext) -> &mut VisualTestContext {
        use gpui_kit::AppContext as _;
        cx.update(super::super::theme::init);
        let (_, cx) = cx.add_window_view(move |_, cx| Pane(cx.new(|_| Post(height))));
        // The first frame measures, the second shows the toggle.
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx
    }

    #[gpui_kit::test]
    fn long_content_collapses_until_show_more(cx: &mut TestAppContext) {
        let cx = post(900., cx);
        let collapsed = cx.debug_bounds("post").unwrap().size.height;
        assert!(
            collapsed < px(300.),
            "clipped near 200 px, got {collapsed:?}"
        );
        let button = cx.update(|window, _| window.find_by_label("Show more"));
        cx.simulate_click(button.bounds().center(), gpui_kit::Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("post").unwrap().size.height > px(900.));
        cx.update(|window, _| {
            window.find_by_label("Show less");
        });
    }

    /// A post that comes and goes, as a message does when its channel is
    /// left and opened again. It records its height in every frame it
    /// shows in: the test window draws again by itself whenever something
    /// asks it to, so only these heights tell what each frame showed.
    struct Revisited {
        shown: bool,
        height: f32,
        estimate: Option<f32>,
        frames: std::rc::Rc<std::cell::RefCell<Vec<gpui_kit::Pixels>>>,
    }

    impl Render for Revisited {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            use gpui_kit::base::ElementExt as _;
            let (height, estimate, frames) = (self.height, self.estimate, self.frames.clone());
            div()
                .flex()
                .flex_col()
                .items_start()
                .when(self.shown, |root| {
                    root.child(
                        div()
                            .w(px(400.))
                            .on_prepaint(move |bounds, _, _| {
                                frames.borrow_mut().push(bounds.size.height)
                            })
                            .child({
                                let more = ShowMore::new("post", div().h(px(height)).w_full())
                                    .max_height(px(200.));
                                match estimate {
                                    Some(estimate) => more.estimated_height(px(estimate)),
                                    None => more,
                                }
                            }),
                    )
                })
        }
    }

    type Frames = std::rc::Rc<std::cell::RefCell<Vec<gpui_kit::Pixels>>>;

    fn revisited(
        shown: bool,
        height: f32,
        estimate: Option<f32>,
        cx: &mut TestAppContext,
    ) -> (gpui_kit::Entity<Revisited>, Frames, &mut VisualTestContext) {
        cx.update(super::super::theme::init);
        let frames = Frames::default();
        let recorded = frames.clone();
        let (view, cx) = cx.add_window_view(move |_, _| Revisited {
            shown,
            height,
            estimate,
            frames: recorded,
        });
        cx.run_until_parked();
        (view, frames, cx)
    }

    fn toggles(cx: &mut VisualTestContext) -> usize {
        cx.update(|window, _| window.find_all_by_label("Show more").len())
    }

    fn show(view: &gpui_kit::Entity<Revisited>, shown: bool, cx: &mut VisualTestContext) {
        view.update(cx, |view, cx| {
            view.shown = shown;
            cx.notify();
        });
        cx.run_until_parked();
    }

    /// Every frame drew the post at the height it settled at.
    fn steady(frames: &Frames) -> gpui_kit::Pixels {
        let frames = frames.borrow();
        let last = *frames.last().expect("the post drew");
        assert!(
            frames.iter().all(|height| *height == last),
            "the post changed height between frames: {frames:?}"
        );
        last
    }

    #[gpui_kit::test]
    fn content_seen_before_collapses_in_its_first_frame(cx: &mut TestAppContext) {
        let (view, frames, cx) = revisited(true, 900., None, cx);
        assert_eq!(toggles(cx), 1);
        show(&view, false, cx);
        assert_eq!(toggles(cx), 0);
        // Back on screen, it is collapsed with its toggle from its first
        // frame on.
        frames.borrow_mut().clear();
        show(&view, true, cx);
        assert_eq!(toggles(cx), 1);
        assert!(steady(&frames) < px(300.));
    }

    #[gpui_kit::test]
    fn an_estimate_collapses_content_never_measured(cx: &mut TestAppContext) {
        let (_, frames, cx) = revisited(true, 900., Some(800.), cx);
        assert_eq!(toggles(cx), 1);
        let height = steady(&frames);
        assert!(height < px(300.), "clipped near 200 px, got {height:?}");
    }

    #[gpui_kit::test]
    fn the_measured_height_overrules_too_tall_an_estimate(cx: &mut TestAppContext) {
        let (_, _, cx) = revisited(true, 120., Some(800.), cx);
        assert_eq!(toggles(cx), 0);
    }

    #[gpui_kit::test]
    fn the_measured_height_overrules_too_short_an_estimate(cx: &mut TestAppContext) {
        let (_, _, cx) = revisited(true, 900., Some(100.), cx);
        assert_eq!(toggles(cx), 1);
    }

    fn click(label: &str, cx: &mut VisualTestContext) {
        let button = cx.update(|window, _| window.find_by_label(label));
        cx.simulate_click(button.bounds().center(), gpui_kit::Modifiers::default());
        cx.run_until_parked();
    }

    /// The reader's Show more holds when the content leaves the screen and
    /// comes back, as a long message does when its channel is opened again:
    /// expanded from its first frame back, and collapsed again once they
    /// pressed Show less.
    #[gpui_kit::test]
    fn the_readers_choice_holds_when_the_content_comes_back(cx: &mut TestAppContext) {
        let (view, frames, cx) = revisited(true, 900., None, cx);
        click("Show more", cx);
        show(&view, false, cx);
        frames.borrow_mut().clear();
        show(&view, true, cx);
        assert!(
            cx.update(|window, _| !window.find_all_by_label("Show less").is_empty()),
            "it came back collapsed"
        );
        assert!(steady(&frames) > px(900.), "expanded from its first frame");

        click("Show less", cx);
        show(&view, false, cx);
        frames.borrow_mut().clear();
        show(&view, true, cx);
        assert_eq!(toggles(cx), 1);
        assert!(steady(&frames) < px(300.), "collapsed from its first frame");
    }

    /// A post with the Mattermost-style toggle, in a 400 px column.
    struct Divided(bool);

    impl Render for Divided {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let more = ShowMore::new("post", div().h(px(900.)).w_full()).max_height(px(200.));
            div()
                .w(px(400.))
                .child(if self.0 { more.divider_button() } else { more })
        }
    }

    fn toggle_bounds(divider: bool, cx: &mut TestAppContext) -> gpui_kit::Bounds<gpui_kit::Pixels> {
        cx.update(super::super::theme::init);
        let (_, cx) = cx.add_window_view(move |_, _| Divided(divider));
        cx.run_until_parked();
        cx.update(|window, _| window.find_by_label("Show more").bounds())
    }

    /// `divider_button` makes the whole row under the content the toggle,
    /// across the column and at least 32 px tall; without it the toggle is
    /// the small link it was.
    #[gpui_kit::test]
    fn the_divider_button_takes_the_whole_row(cx: &mut TestAppContext) {
        let bounds = toggle_bounds(true, cx);
        assert_eq!(bounds.size.width, px(400.));
        assert!(bounds.size.height >= px(32.), "{bounds:?}");
    }

    #[gpui_kit::test]
    fn the_default_toggle_stays_a_link(cx: &mut TestAppContext) {
        let bounds = toggle_bounds(false, cx);
        assert!(bounds.size.width < px(200.), "{bounds:?}");
        assert!(bounds.size.height < px(32.), "{bounds:?}");
    }

    #[gpui_kit::test]
    fn short_content_has_no_toggle(cx: &mut TestAppContext) {
        let cx = post(120., cx);
        cx.update(|window, _| {
            assert!(window.find_all_by_label("Show more").is_empty());
        });
    }
}
