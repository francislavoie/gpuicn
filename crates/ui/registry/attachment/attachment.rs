//! Nova file and image attachment cards with upload progress, retry and remove,
//! and an optional action of the application's own, such as Download.

use std::rc::Rc;

use gpui_icons::{LucideIcon, lucide};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, Entity, FontWeight, ImageSource,
    InteractiveElement as _, IntoElement, ObjectFit, ParentElement, Pixels, RenderOnce,
    SharedString, StatefulInteractiveElement as _, Styled, Window, canvas, div,
    prelude::FluentBuilder as _, px, relative,
};

use super::button::{Button, ButtonSize, ButtonVariant};
use super::theme::{
    UiText, UiTheme, apply_style,
    locale::{self, DirectionalStyled as _},
    primitives::{clipped_image, disabled},
};
use super::tooltip::{AnchoredTooltip as _, text_tooltip};

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
type SecondaryHandler = Rc<dyn Fn(&gpui_kit::MouseUpEvent, &mut Window, &mut App) + 'static>;

/// Where an attachment is in its upload.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AttachmentStatus {
    #[default]
    /// Uploaded, or a received file.
    Ready,
    /// Uploading, with progress from 0.0 to 1.0.
    Uploading(f32),
    /// The upload failed; a Retry button shows when `on_retry` is set.
    Failed,
}

/// A file card, or an image thumbnail when `image` is set.
#[derive(IntoElement)]
pub struct Attachment {
    style: gpui_kit::StyleRefinement,
    id: ElementId,
    name: SharedString,
    meta: Option<SharedString>,
    icon: LucideIcon,
    image: Option<ImageSource>,
    thumbnail: Option<ImageSource>,
    dimensions: Option<(f32, f32)>,
    max_size: Option<(Pixels, Pixels)>,
    status: AttachmentStatus,
    on_click: Option<Handler>,
    on_remove: Option<Handler>,
    on_retry: Option<Handler>,
    on_secondary: Option<SecondaryHandler>,
    action: Option<Action>,
}

/// A button of the application's own on the card: its icon, its label
/// (the tooltip and the accessible name) and what it does.
struct Action {
    icon: LucideIcon,
    label: SharedString,
    handler: Handler,
}

impl Attachment {
    /// Creates an attachment with a stable caller-owned ID and its file name.
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            style: gpui_kit::StyleRefinement::default(),
            id: id.into(),
            name: name.into(),
            meta: None,
            icon: LucideIcon::File,
            image: None,
            thumbnail: None,
            dimensions: None,
            max_size: None,
            status: AttachmentStatus::Ready,
            on_click: None,
            on_remove: None,
            on_retry: None,
            on_secondary: None,
            action: None,
        }
    }
    /// Sets the secondary line, such as "PDF · 2.4 MB".
    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = Some(meta.into());
        self
    }
    /// Sets the file-type icon. Defaults to `File`.
    pub fn icon(mut self, icon: LucideIcon) -> Self {
        self.icon = icon;
        self
    }
    /// Shows an image thumbnail instead of a file card.
    pub fn image(mut self, source: impl Into<ImageSource>) -> Self {
        self.image = Some(source.into());
        self
    }
    /// Keeps the file card and shows `source` small in place of the
    /// file-type icon, as a file list shows an image beside its name.
    pub fn thumbnail(mut self, source: impl Into<ImageSource>) -> Self {
        self.thumbnail = Some(source.into());
        self
    }
    /// Sizes the image thumbnail from the file's pixel size, such as the
    /// width and height in the server's file metadata. The box keeps the
    /// image's aspect ratio, scaled down to fit `max_size`, and holds that size
    /// while the image loads so a transcript does not jump. Without it, the
    /// thumbnail is a 64px square.
    pub fn dimensions(mut self, width: u32, height: u32) -> Self {
        self.dimensions = (width > 0 && height > 0).then_some((width as f32, height as f32));
        self
    }
    /// Caps a thumbnail sized by `dimensions`. Defaults to 360 × 240 at the
    /// default spacing scale.
    pub fn max_size(mut self, width: impl Into<Pixels>, height: impl Into<Pixels>) -> Self {
        self.max_size = Some((width.into(), height.into()));
        self
    }
    /// Sets the upload state.
    pub fn status(mut self, status: AttachmentStatus) -> Self {
        self.status = status;
        self
    }
    /// Opens or previews the attachment on click or Enter.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
    /// Adds a remove button, announced as "Remove" plus the file name.
    pub fn on_remove(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_remove = Some(Rc::new(handler));
        self
    }
    /// Runs on a right-click, such as to open a context menu at the
    /// pointer. It runs on release, as a click does, and the press goes no
    /// further, so a row's own menu under the attachment stays closed.
    pub fn on_secondary_click(
        mut self,
        handler: impl Fn(&gpui_kit::MouseUpEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_secondary = Some(Rc::new(handler));
        self
    }
    /// Adds a small button of the application's own inside the card, at its
    /// end: vertically centred on a file card, in the top corner of an
    /// image. `label` is its tooltip and accessible name. Use it for what a
    /// click on the card doesn't do, such as Download on a card whose click
    /// opens a preview. Its click is its own: the card's `on_click` doesn't
    /// run.
    pub fn action(
        mut self,
        icon: LucideIcon,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some(Action {
            icon,
            label: label.into(),
            handler: Rc::new(handler),
        });
        self
    }
    /// Adds a Retry button while the upload has failed.
    pub fn on_retry(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_retry = Some(Rc::new(handler));
        self
    }
}

/// The thumbnail box for an image of `width` × `height` pixels: its aspect
/// ratio, scaled down (never up) to fit the cap.
fn fit_within(width: f32, height: f32, max: (Pixels, Pixels)) -> (Pixels, Pixels) {
    let scale = (f32::from(max.0) / width)
        .min(f32::from(max.1) / height)
        .min(1.);
    (px((width * scale).round()), px((height * scale).round()))
}

impl Styled for Attachment {
    fn style(&mut self) -> &mut gpui_kit::StyleRefinement {
        &mut self.style
    }
}

fn icon_button(
    id: ElementId,
    icon: LucideIcon,
    label: SharedString,
    handler: Handler,
    theme: &UiTheme,
) -> Button {
    Button::new(id)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::IconXs)
        .aria_label(label)
        .on_click(move |event, window, cx| handler(event, window, cx))
        .child(
            lucide(icon)
                .size(theme.space(3.5))
                .text_color(theme.colors.muted_foreground),
        )
}

/// The action's icon at rest, its fill on hover and keyboard focus, and its
/// icon on that fill. The icon at rest is a step stronger than the card's
/// secondary text; the fill is the primary color, so the state shows at 3:1
/// or more against the card.
fn action_colors(theme: &UiTheme) -> (gpui_kit::Rgba, gpui_kit::Rgba, gpui_kit::Rgba) {
    let colors = theme.colors;
    let rest = theme.opaque(colors.card.blend(colors.foreground.opacity(0.8)));
    (
        rest,
        theme.opaque(colors.primary),
        colors.primary_foreground,
    )
}

impl RenderOnce for Attachment {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let colors = theme.colors;
        let dir = theme.direction;
        let failed = self.status == AttachmentStatus::Failed;
        let progress = match self.status {
            AttachmentStatus::Uploading(progress) => Some(progress.clamp(0., 1.)),
            _ => None,
        };
        let status_text: Option<SharedString> = match self.status {
            AttachmentStatus::Uploading(progress) => Some(locale::text(
                cx,
                UiText::Uploading((progress.clamp(0., 1.) * 100.).round() as u32),
            )),
            AttachmentStatus::Failed => Some(locale::text(cx, UiText::UploadFailed)),
            AttachmentStatus::Ready => None,
        };
        let description = status_text.clone().or(self.meta.clone());
        let accessible: SharedString = match &description {
            Some(description) => format!("{}, {}", self.name.clone(), description).into(),
            None => self.name.clone(),
        };
        let remove = self.on_remove.clone().map(|handler| {
            icon_button(
                (self.id.clone(), "remove").into(),
                LucideIcon::X,
                locale::text(cx, UiText::Remove(self.name.clone())),
                handler,
                &theme,
            )
        });
        let is_image = self.image.is_some();
        // The card's end, from its divider to its edge, on a file card; a
        // 32px square on an image. Its own fill on hover and keyboard focus,
        // apart from the card's: the primary color, which keeps 3:1 against
        // the card in light, dark and app themes.
        let action = self.action.as_ref().map(|action| {
            let (handler, label) = (action.handler.clone(), action.label.clone());
            let (rest, fill, on_fill) = action_colors(&theme);
            let ring = colors.ring;
            let radius = theme.radius.lg - px(1.);
            // The icon follows the button's hover through its group: an
            // svg takes no color from its parent.
            let group: SharedString = format!("{:?}.action", self.id).into();
            let icon_group = group.clone();
            let button = Button::new((self.id.clone(), "action"))
                .aria_label(label.clone())
                .on_click(move |event, window, cx| {
                    // The card's own click doesn't follow.
                    cx.stop_propagation();
                    handler(event, window, cx)
                })
                .style_with(move |base| {
                    base.group(group.clone())
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |style| style.bg(fill))
                        // From the keyboard, a ring in the ring color (3:1
                        // against the card) inside the end, around the icon.
                        .focus_visible(move |style| style.border_2().border_color(ring))
                })
                .child(
                    lucide(action.icon)
                        .size(theme.space(4.))
                        .text_color(rest)
                        .group_hover(icon_group, move |style| style.text_color(on_fill)),
                );
            let button = if is_image {
                button
                    .size_8()
                    .rounded_md()
                    .bg(colors.background.opacity(0.9))
            } else {
                button.h_full().w(theme.space(10.)).rounded_end(dir, radius)
            };
            div()
                .flex_shrink_0()
                .when(!is_image, |end| {
                    let end = end.h_full().border_color(colors.border);
                    if dir.is_rtl() {
                        end.border_r_1()
                    } else {
                        end.border_l_1()
                    }
                })
                .child(button)
                .anchored_tooltip(move |_, cx| text_tooltip(label.clone(), cx))
        });
        let retry = self.on_retry.clone().filter(|_| failed).map(|handler| {
            icon_button(
                (self.id.clone(), "retry").into(),
                LucideIcon::RotateCw,
                locale::text(cx, UiText::RetryUpload(self.name.clone())),
                handler,
                &theme,
            )
        });
        // GPUI clips children to a rectangle, not to the card's rounded
        // corners, so the bar stays clear of them and images carry the inner radius.
        let inner_radius = theme.radius.lg - px(1.);
        let progress_bar = progress.map(|progress| {
            let (inset, bottom, height) = if is_image {
                (theme.space(1.5), theme.space(1.5), px(3.))
            } else {
                (theme.radius.lg, px(0.), px(2.))
            };
            div()
                .absolute()
                .left(inset)
                .right(inset)
                .bottom(bottom)
                .h(height)
                .rounded_full()
                .overflow_hidden()
                .bg(colors.muted)
                .flex_row_in(dir)
                .child(
                    div()
                        .h_full()
                        .w(relative(progress))
                        .rounded_full()
                        .bg(colors.primary),
                )
        });

        // Whether the card's last paint cut the name off. Only then does the
        // card name the file in full on hover: a name that fits needs no
        // tooltip, and an image card shows no name.
        let cut = window.use_keyed_state((self.id.clone(), "name-cut"), cx, |_, _| false);
        let shows_name = self.image.is_none();
        let cut_off = shows_name && *cut.read(cx);
        let full_name = self.name.clone();

        let root = div()
            .id(self.id.clone())
            .aria_label(accessible)
            .relative()
            .flex_shrink_0()
            .overflow_hidden()
            .rounded(theme.radius.lg)
            .border_1()
            .border_color(if failed {
                colors.destructive.opacity(0.5)
            } else {
                colors.border
            })
            .bg(colors.card)
            .text_color(colors.card_foreground)
            .font_family(theme.fonts.body.clone())
            .when_some(self.on_click.clone(), |root, handler| {
                root.cursor_pointer()
                    .hover(|root| root.bg(colors.muted.opacity(0.5)))
                    .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                        super::theme::primitives::press::claim_now(cx)
                    })
                    .on_click(move |event, window, cx| handler(event, window, cx))
            })
            .when_some(self.on_secondary.clone(), |root, handler| {
                root.on_mouse_down(gpui_kit::MouseButton::Right, |_, window, _| {
                    // Focus would otherwise move to the card, away from a
                    // menu the handler opens.
                    window.prevent_default();
                })
                .on_mouse_up(
                    gpui_kit::MouseButton::Right,
                    move |event, window, cx| {
                        cx.stop_propagation();
                        handler(event, window, cx)
                    },
                )
            });

        let sized = self.dimensions.map(|(width, height)| {
            let max = self
                .max_size
                .unwrap_or((theme.space(90.), theme.space(60.)));
            fit_within(width, height, max)
        });
        let root: AnyElement = match self.image {
            Some(source) => root
                .map(|root| match sized {
                    // The muted fill shows until the bytes arrive.
                    // Narrower than its box in a narrow column, it keeps
                    // the aspect ratio instead of overflowing.
                    Some((width, height)) => root
                        .w(width)
                        .max_w_full()
                        .aspect_ratio(f32::from(width) / f32::from(height).max(1.))
                        .bg(colors.muted),
                    None => root.size(theme.space(16.)),
                })
                .child(disabled::dim(
                    clipped_image(
                        source,
                        inner_radius,
                        if sized.is_some() {
                            ObjectFit::Contain
                        } else {
                            ObjectFit::Cover
                        },
                        &theme,
                    )
                    .size_full(),
                    progress.is_some() || failed,
                ))
                .when(failed, |root| {
                    root.child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(inner_radius)
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(colors.background.opacity(0.6))
                            .children(retry.map(|retry| retry.bg(colors.background)))
                            .when(self.on_retry.is_none(), |overlay| {
                                overlay.child(
                                    lucide(LucideIcon::CircleAlert)
                                        .size(theme.space(5.))
                                        .text_color(colors.destructive),
                                )
                            }),
                    )
                })
                .when(remove.is_some() || action.is_some(), |root| {
                    root.child(
                        div()
                            .absolute()
                            .top(theme.space(1.))
                            .inset_end(dir, theme.space(1.))
                            .flex_row_in(dir)
                            .gap(theme.space(1.))
                            .children(action)
                            .children(remove.map(|remove| {
                                div()
                                    .rounded_md()
                                    .bg(colors.background.opacity(0.9))
                                    .child(remove)
                            })),
                    )
                })
                .children(progress_bar)
                .into_any_element(),
            None => root
                .w(theme.space(60.))
                .h(theme.space(14.))
                .flex_row_in(dir)
                .items_center()
                .gap(theme.space(3.))
                .padding_start(dir, theme.space(2.))
                // A card with an action ends in it, from its divider to its
                // edge.
                .padding_end(
                    dir,
                    if action.is_some() && retry.is_none() && remove.is_none() {
                        px(0.)
                    } else {
                        theme.space(1.5)
                    },
                )
                .child(
                    div()
                        .size(theme.space(10.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(theme.radius.md)
                        .bg(if failed {
                            colors.destructive.opacity(0.1)
                        } else {
                            colors.muted
                        })
                        .map(|tile| match self.thumbnail {
                            Some(source) if !failed => tile.child(
                                clipped_image(source, theme.radius.md, ObjectFit::Cover, &theme)
                                    .size_full(),
                            ),
                            _ => tile.child(lucide(self.icon).size(theme.space(5.)).text_color(
                                if failed {
                                    colors.destructive
                                } else {
                                    colors.muted_foreground
                                },
                            )),
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(theme.space(0.5))
                        .child(
                            div()
                                .text_size(theme.text(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(self.name.clone())
                                .child(name_measure(self.name.clone(), cut)),
                        )
                        .children(description.map(|description| {
                            div()
                                .text_size(theme.text(12.))
                                .text_color(if failed {
                                    colors.destructive
                                } else {
                                    colors.muted_foreground
                                })
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(description)
                        })),
                )
                .children(action)
                .children(retry)
                .children(remove)
                .children(progress_bar)
                .into_any_element(),
        };
        // Outside the card's clip, so the tooltip draws whole above it.
        let wrapper = div().flex_shrink_0().child(root).when(cut_off, |wrapper| {
            wrapper.anchored_tooltip(move |_, cx| text_tooltip(full_name.clone(), cx))
        });
        apply_style(wrapper, &self.style)
    }
}

/// Measures the name against the box it got: its whole line, shaped in the
/// box's own text style, is wider than the box when the ellipsis cut it off.
/// A change draws the card again, with or without its tooltip.
fn name_measure(name: SharedString, cut: Entity<bool>) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let run = window.text_style().to_run(name.len());
            let font_size = window.text_style().font_size.to_pixels(window.rem_size());
            let width = window
                .text_system()
                .shape_line(name.clone(), font_size, &[run], None)
                .width;
            let cut_off = width > bounds.size.width + px(0.5);
            if *cut.read(cx) != cut_off {
                cut.update(cx, |cut, _| *cut = cut_off);
                // A notify is dropped while drawing; this one lands once
                // the frame is done.
                let view = window.current_view();
                cx.defer(move |cx| cx.notify(view));
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// A horizontally scrolling row of attachments, such as a composer's upload tray.
pub fn attachment_group(
    id: impl Into<ElementId>,
    attachments: impl IntoIterator<Item = Attachment>,
    cx: &App,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let theme = UiTheme::read(cx);
    let mut attachments: Vec<_> = attachments.into_iter().collect();
    // A reversed row would overflow past the scroll origin, so right to
    // left reverses the children instead.
    if theme.direction.is_rtl() {
        attachments.reverse();
    }
    div()
        .id(id)
        .w_full()
        .flex()
        .items_end()
        .gap(theme.space(2.))
        .overflow_x_scroll()
        .children(attachments)
}

#[cfg(test)]
mod tests {
    use super::fit_within;
    use gpui_kit::px;

    #[test]
    fn thumbnails_keep_the_aspect_ratio_inside_the_cap() {
        let cap = (px(360.), px(240.));
        // A wide screenshot is limited by the width, a tall one by the height.
        assert_eq!(fit_within(1920., 1080., cap), (px(360.), px(203.)));
        assert_eq!(fit_within(1080., 1920., cap), (px(135.), px(240.)));
        // Small images keep their own size.
        assert_eq!(fit_within(120., 80., cap), (px(120.), px(80.)));
    }

    struct Column;

    impl gpui_kit::Render for Column {
        fn render(
            &mut self,
            _: &mut gpui_kit::Window,
            _: &mut gpui_kit::Context<Self>,
        ) -> impl gpui_kit::IntoElement {
            use gpui_kit::{InteractiveElement as _, ParentElement as _, Styled as _};
            gpui_kit::div()
                .flex()
                .flex_col()
                .items_start()
                .child(
                    gpui_kit::div().w(px(200.)).flex().flex_col().child(
                        gpui_kit::div().debug_selector(|| "picture".into()).child(
                            super::Attachment::new("banner", "banner.png")
                                .image("banner.png")
                                .dimensions(1600, 600)
                                .max_size(px(480.), px(350.)),
                        ),
                    ),
                )
                .child(
                    gpui_kit::div().debug_selector(|| "card".into()).child(
                        super::Attachment::new("listed", "listed.png")
                            .meta("PNG 8KB")
                            .thumbnail("listed.png"),
                    ),
                )
        }
    }

    #[gpui_kit::test]
    fn a_sized_image_shrinks_with_a_narrow_column(cx: &mut gpui_kit::TestAppContext) {
        cx.update(super::super::theme::init);
        let (_, cx) = cx.add_window_view(|_, _| Column);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        // 480 × 180 in its box; a 200 px column shrinks it to 200 × 75.
        let bounds = cx.debug_bounds("picture").unwrap();
        assert!(
            (f32::from(bounds.size.height) - 75.).abs() < 1.,
            "{bounds:?}"
        );
    }

    struct Names;

    impl gpui_kit::Render for Names {
        fn render(
            &mut self,
            _: &mut gpui_kit::Window,
            _: &mut gpui_kit::Context<Self>,
        ) -> impl gpui_kit::IntoElement {
            use gpui_kit::{InteractiveElement as _, ParentElement as _, Styled as _};
            gpui_kit::div()
                .flex()
                .items_start()
                .gap(px(8.))
                .child(
                    gpui_kit::div()
                        .debug_selector(|| "short".into())
                        .child(super::Attachment::new("short", "notes.pdf").meta("PDF 2MB")),
                )
                .child(
                    gpui_kit::div().debug_selector(|| "long".into()).child(
                        super::Attachment::new(
                            "long",
                            "Quarterly planning notes for the design review, final draft.pdf",
                        )
                        .meta("PDF 180KB"),
                    ),
                )
        }
    }

    /// A card that cuts its file name off names the file in full on hover,
    /// after the usual tooltip delay; one whose name fits shows nothing.
    #[gpui_kit::test]
    fn a_cut_off_name_shows_in_full_on_hover(cx: &mut gpui_kit::TestAppContext) {
        cx.update(super::super::theme::init);
        let (_, cx) = cx.add_window_view(|_, _| Names);
        // The first paint measures the names; the next one has the tooltip.
        for _ in 0..2 {
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
        let mut hover = |card: &'static str| {
            let at = cx.debug_bounds(card).unwrap().center();
            cx.simulate_mouse_move(at, None, gpui_kit::Modifiers::default());
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(550));
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.debug_bounds("tooltip-label").is_some()
        };
        assert!(!hover("short"), "a name that fits needs no tooltip");
        assert!(hover("long"), "a cut-off name shows in full");
    }

    #[gpui_kit::test]
    fn a_thumbnail_keeps_the_file_card(cx: &mut gpui_kit::TestAppContext) {
        cx.update(super::super::theme::init);
        let (_, cx) = cx.add_window_view(|_, _| Column);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        // The card's 240 × 56 box, not an image tile.
        let bounds = cx.debug_bounds("card").unwrap();
        assert_eq!(
            (f32::from(bounds.size.width), f32::from(bounds.size.height)),
            (240., 56.)
        );
    }

    /// A PDF card whose click opens a preview, with a Download action.
    struct Actions {
        log: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
    }

    impl gpui_kit::Render for Actions {
        fn render(
            &mut self,
            _: &mut gpui_kit::Window,
            _: &mut gpui_kit::Context<Self>,
        ) -> impl gpui_kit::IntoElement {
            use gpui_kit::{InteractiveElement as _, ParentElement as _, Styled as _};
            let (opened, saved) = (self.log.clone(), self.log.clone());
            let card = gpui_kit::div().debug_selector(|| "pdf".into()).child(
                super::Attachment::new("pdf", "notes.pdf")
                    .meta("PDF 2MB")
                    .on_click(move |_, _, _| opened.borrow_mut().push("open"))
                    .action(
                        gpui_icons::LucideIcon::Download,
                        "Download",
                        move |_, _, _| saved.borrow_mut().push("download"),
                    ),
            );
            gpui_kit::div().flex().items_start().child(card)
        }
    }

    /// The card's own action is a button inside it, at its end: a click on
    /// it runs the action alone, a click on the rest of the card opens it,
    /// the keyboard reaches the button, and hovering it names it.
    #[gpui_kit::test]
    fn an_action_on_the_card_runs_alone(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{Modifiers, test::TestQueryExt as _};
        cx.update(super::super::theme::init);
        let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let (_, cx) = cx.add_window_view({
            let log = log.clone();
            move |_, _| Actions { log }
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let card = cx.debug_bounds("pdf").unwrap();
        let button = cx.update(|window, _| window.find_by_label("Download").bounds());
        // The card's end, from its divider to its edge: a hit area of at
        // least 32px each way, vertically centred.
        assert!(card.contains(&button.origin) && card.contains(&button.bottom_right()));
        assert!(
            card.right() - button.right() <= px(1.),
            "{card:?} {button:?}"
        );
        assert!(
            button.size.width >= px(32.) && button.size.height >= px(32.),
            "{button:?}"
        );
        assert!((card.center().y - button.center().y).abs() < px(1.));

        cx.simulate_click(button.center(), Modifiers::none());
        assert_eq!(
            *log.borrow(),
            ["download"],
            "the action runs, the card doesn't open"
        );
        cx.simulate_click(
            card.origin + gpui_kit::point(px(30.), px(20.)),
            Modifiers::none(),
        );
        assert_eq!(
            *log.borrow(),
            ["download", "open"],
            "the card's body opens it"
        );

        // Hovering the button names it.
        cx.simulate_mouse_move(button.center(), None, Modifiers::none());
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(550));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("tooltip-label").is_some(),
            "its tooltip shows"
        );

        // Tab reaches it, and Enter runs it.
        cx.update(|window, cx| {
            window.activate_window();
            window.draw(cx).clear(cx);
        });
        cx.simulate_keystrokes("tab");
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let enter = gpui_kit::Keystroke::parse("enter").unwrap();
        cx.simulate_event(gpui_kit::KeyDownEvent {
            keystroke: enter.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_event(gpui_kit::KeyUpEvent { keystroke: enter });
        assert_eq!(*log.borrow(), ["download", "open", "download"]);
    }

    /// The action's icon reads at rest, and its hover and focus fill stands
    /// out from the card, at 3:1 or more, with its icon readable on it: in
    /// light, dark and a Mattermost-like theme with a blue primary.
    #[test]
    fn the_actions_colors_keep_their_contrast() {
        use super::super::button::contrast_ratio;
        use super::UiTheme;
        let mut mattermost = UiTheme::neutral_light();
        mattermost.colors.primary = gpui_kit::rgb(0x1c58d9);
        mattermost.colors.primary_foreground = gpui_kit::rgb(0xffffff);
        for theme in [
            UiTheme::neutral_light(),
            UiTheme::neutral_dark(),
            mattermost,
        ] {
            let card = theme.opaque(theme.colors.card);
            let (rest, fill, on_fill) = super::action_colors(&theme);
            assert!(contrast_ratio(rest, card) >= 3., "the icon at rest");
            assert!(contrast_ratio(fill, card) >= 3., "the hover fill");
            assert!(contrast_ratio(on_fill, fill) >= 3., "the icon on the fill");
        }
    }
}
