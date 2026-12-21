//! Nova rows for team-chat transcripts: messages, reactions and dividers.
//!
//! The layout follows left-aligned team chat (Slack, Mattermost): a 32px avatar
//! gutter, a name and time header, and body content. Consecutive messages from
//! one sender collapse into continuation rows.

use super::tooltip::AnchoredTooltip as _;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui_icons::{LucideIcon, lucide};
use gpui_kit::{
    AnyElement, AnyView, App, Axis, Bounds, ClickEvent, CursorStyle, Element, ElementId, EntityId,
    FontWeight, GlobalElementId, Hitbox, HitboxBehavior, ImageSource, InspectorElementId,
    InteractiveElement as _, IntoElement, LayoutId, MouseButton, MouseDownEvent, ParentElement,
    Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled, Subscription,
    Window, div, prelude::FluentBuilder as _, px, relative,
};

use gpui_kit::base::{
    ElementExt as _, TextSelection, TextSelectionHandle, TextSelectionRegistration,
};

use super::button::{Button, ButtonSize, ButtonVariant};
use super::theme::{
    UiText, UiTheme, apply_style,
    locale::{self, DirectionalStyled as _},
    primitives::{focus, hover_reveal_in_group, press, surface, text},
};
use super::tooltip::text_tooltip;

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
type AuthorHandler = Rc<dyn Fn(&ClickEvent, Bounds<Pixels>, &mut Window, &mut App) + 'static>;
type ReactionHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App) + 'static>;
type ReactionTooltip = Rc<dyn Fn(&Reaction, &mut Window, &mut App) -> AnyView + 'static>;

/// How a message row is emphasized.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MessageHighlight {
    #[default]
    /// No emphasis.
    None,
    /// Mentions the reader: a tinted row and a primary bar in the gutter.
    Mention,
    /// Selected for keyboard actions; also keeps the action bar visible.
    Selected,
    /// The target of a permalink the reader followed: an amber tint and bar.
    Permalink,
}

/// How much room a row takes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MessageDensity {
    #[default]
    /// Avatar gutter, a header line with the name and time, then the body.
    Standard,
    /// One line per post, as Mattermost's compact display: the time always
    /// sits in the gutter, the name starts the body line, and rows are tighter.
    Compact,
}

/// Delivery state of the reader's own message.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MessageStatus {
    #[default]
    /// Delivered.
    Sent,
    /// Still sending; shown at reduced opacity.
    Pending,
    /// Failed to send; shows Retry and Delete when handlers are set.
    Failed,
}

/// One reaction chip: an emoji (or short text), its count and whether the reader reacted.
#[derive(Clone)]
pub struct Reaction {
    /// The emoji or short code shown in the chip; also the value toggled.
    pub emoji: SharedString,
    /// How many people reacted.
    pub count: usize,
    /// Whether the reader is one of them.
    pub reacted: bool,
    /// The accessible name, such as "Arya and 2 others reacted with :tada:".
    pub label: Option<SharedString>,
    /// A custom emoji image shown instead of `emoji`, supplied by the application.
    pub image: Option<ImageSource>,
    /// Text shown in a tooltip on hover, such as who reacted.
    pub tooltip: Option<SharedString>,
}

impl Reaction {
    /// Creates a reaction chip.
    pub fn new(emoji: impl Into<SharedString>, count: usize, reacted: bool) -> Self {
        Self {
            emoji: emoji.into(),
            count,
            reacted,
            label: None,
            image: None,
            tooltip: None,
        }
    }
    /// Sets the accessible name, for example who reacted.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
    /// Shows a custom emoji image, such as a decoded image from the application's
    /// media cache. `emoji` stays the toggled value and the fallback name.
    pub fn image(mut self, image: impl Into<ImageSource>) -> Self {
        self.image = Some(image.into());
        self
    }
    /// Shows text in a tooltip on hover, for example "Arya, Sam and 3 others".
    /// `Message::reaction_tooltip` replaces it with a custom view.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }
}

type BuildActions = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;

/// A row's hover action bar, built up front or only when shown.
enum Actions {
    Built(AnyElement),
    Lazy(BuildActions),
}

/// A row's pointer state. It lives in the row's frame-scoped element state,
/// as `use_keyed_state` would keep it but without an entity per row: keyed
/// by the row's element path, and dropped the first frame the row isn't
/// drawn, so a row that leaves the list, or a channel switched away from by
/// keyboard, comes back unhovered and with no press under way.
#[derive(Default)]
struct RowState {
    /// Whether the pointer is on the row or on its action bar, which floats
    /// partly outside the row; the bar shows while either is hovered.
    row_hovered: Cell<bool>,
    bar_hovered: Cell<bool>,
    /// The press that may become the row's click.
    press: RefCell<Option<MouseDownEvent>>,
}

impl RowState {
    fn hovered(&self) -> bool {
        self.row_hovered.get() || self.bar_hovered.get()
    }
}

/// A transcript row with avatar, header, body, reactions and a hover action bar.
#[derive(IntoElement)]
pub struct Message {
    style: gpui_kit::StyleRefinement,
    id: ElementId,
    avatar: Option<AnyElement>,
    author: Option<SharedString>,
    author_element: Option<AnyElement>,
    author_hover: Option<BuildActions>,
    on_author_click: Option<AuthorHandler>,
    timestamp: Option<SharedString>,
    timestamp_tooltip: Option<SharedString>,
    gutter_time: Option<SharedString>,
    on_gutter_click: Option<Handler>,
    on_click: Option<Handler>,
    header: Vec<AnyElement>,
    children: Vec<AnyElement>,
    footer: Vec<AnyElement>,
    reactions: Vec<Reaction>,
    on_reaction: Option<ReactionHandler>,
    reaction_tooltip: Option<ReactionTooltip>,
    on_add_reaction: Option<Handler>,
    actions: Option<Actions>,
    actions_inset: bool,
    description: Option<SharedString>,
    continuation: bool,
    density: MessageDensity,
    highlight: MessageHighlight,
    status: MessageStatus,
    on_retry: Option<Handler>,
    on_delete: Option<Handler>,
    copy_prefix: Option<SharedString>,
    copy_source: Option<SharedString>,
}

impl Message {
    /// Creates a message row with a stable caller-owned ID, such as the post ID.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            style: gpui_kit::StyleRefinement::default(),
            id: id.into(),
            avatar: None,
            author: None,
            author_element: None,
            author_hover: None,
            on_author_click: None,
            timestamp: None,
            timestamp_tooltip: None,
            gutter_time: None,
            on_gutter_click: None,
            on_click: None,
            header: Vec::new(),
            children: Vec::new(),
            footer: Vec::new(),
            reactions: Vec::new(),
            on_reaction: None,
            reaction_tooltip: None,
            on_add_reaction: None,
            actions: None,
            actions_inset: false,
            description: None,
            continuation: false,
            density: MessageDensity::Standard,
            highlight: MessageHighlight::None,
            status: MessageStatus::Sent,
            on_retry: None,
            on_delete: None,
            copy_prefix: None,
            copy_source: None,
        }
    }
    /// Chooses the standard or compact row layout.
    pub fn density(mut self, density: MessageDensity) -> Self {
        self.density = density;
        self
    }
    /// Sets the sender's avatar, usually an `Avatar`.
    pub fn avatar(mut self, avatar: impl IntoElement) -> Self {
        self.avatar = Some(avatar.into_any_element());
        self
    }
    /// Sets the sender's display name.
    pub fn author(mut self, author: impl Into<SharedString>) -> Self {
        self.author = Some(author.into());
        self
    }
    /// Makes the name a link-styled button that the reader can click, or
    /// reach with Tab and press with Enter or Space, such as to open the
    /// sender's profile card. The handler gets the click and the name's
    /// bounds in window coordinates, to anchor a popover.
    pub fn on_author_click(
        mut self,
        handler: impl Fn(&ClickEvent, Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_author_click = Some(Rc::new(handler));
        self
    }
    /// Draws this element in place of the name, such as the app's own popover
    /// trigger around the name, the way `avatar` takes any element. It
    /// inherits the name's weight, size and color, and replaces both `author`
    /// and `on_author_click`.
    pub fn author_element(mut self, element: impl IntoElement) -> Self {
        self.author_element = Some(element.into_any_element());
        self
    }
    /// Builds an element shown after the name only while the row is hovered
    /// or selected, such as Mattermost's "Update your status" on your own
    /// posts. Unlike a `group_hover` style it takes no room while hidden, so
    /// the time keeps its place beside the name.
    pub fn author_hover_with(
        mut self,
        build: impl FnOnce(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.author_hover = Some(Box::new(build));
        self
    }
    /// Sets the time shown beside the name, such as "10:42 AM".
    pub fn timestamp(mut self, timestamp: impl Into<SharedString>) -> Self {
        self.timestamp = Some(timestamp.into());
        self
    }
    /// Shows the full date and time in a tooltip when the reader hovers the
    /// time, such as "Tuesday, 3 November 2026 at 16:40". It also serves the
    /// `gutter_time` of continuation and compact rows.
    pub fn timestamp_tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.timestamp_tooltip = Some(text.into());
        self
    }
    /// Runs when the reader clicks the gutter column (the avatar on the first
    /// row of a run, the empty gutter or hover time on continuation rows), for
    /// selecting the row with the pointer while clicks on the body stay free
    /// for text selection and links.
    pub fn on_gutter_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_gutter_click = Some(Rc::new(handler));
        self
    }
    /// Runs when the reader clicks the row itself, for opening the message's
    /// thread as Mattermost does. It does not run for a click that made a
    /// text selection (a drag, a double or triple click), nor for one on
    /// something in the row that handles its own clicks: a link, a button,
    /// a reaction, the name or the gutter. Content the caller adds that is
    /// clickable should call `cx.stop_propagation()` in its handler so the
    /// row does not also open.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
    /// Adds an element after the time in the header, such as a "Bot" tag.
    pub fn header_child(mut self, child: impl IntoElement) -> Self {
        self.header.push(child.into_any_element());
        self
    }
    /// Collapses the row under the previous message from the same sender. The
    /// avatar and header are hidden and `gutter_time` shows on hover instead.
    pub fn continuation(mut self, continuation: bool) -> Self {
        self.continuation = continuation;
        self
    }
    /// Sets the short time shown in the gutter of a hovered continuation row.
    pub fn gutter_time(mut self, time: impl Into<SharedString>) -> Self {
        self.gutter_time = Some(time.into());
        self
    }
    /// Emphasizes the row as a mention of the reader or as keyboard-selected.
    pub fn highlight(mut self, highlight: MessageHighlight) -> Self {
        self.highlight = highlight;
        self
    }
    /// Sets the delivery state of the reader's own message.
    pub fn status(mut self, status: MessageStatus) -> Self {
        self.status = status;
        self
    }
    /// Shows a Retry action on a failed message.
    pub fn on_retry(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_retry = Some(Rc::new(handler));
        self
    }
    /// Shows a Delete action on a failed message.
    pub fn on_delete(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_delete = Some(Rc::new(handler));
        self
    }
    /// Sets the text written before this message's selected text when a
    /// copy spans several messages, such as `"Ada [12:24]: "`, so the copy
    /// reads one line per message. A selection inside one message copies
    /// as before, with no prefix. Wrap the window in `selection_root`.
    pub fn copy_prefix(mut self, prefix: impl Into<SharedString>) -> Self {
        self.copy_prefix = Some(prefix.into());
        self
    }
    /// Names this message's source, such as its Markdown as written, for a
    /// copy that takes in the whole message: from its name or time (or the
    /// top of a row without them) to its end. [`set_copy_sources`] turns
    /// `key` back into the source; without one, or for a selection of part
    /// of the message, the copy is the rendered text. Needs `copy_prefix`.
    pub fn copy_source(mut self, key: impl Into<SharedString>) -> Self {
        self.copy_source = Some(key.into());
        self
    }
    /// Sets the reaction chips shown under the body.
    pub fn reactions(mut self, reactions: impl IntoIterator<Item = Reaction>) -> Self {
        self.reactions = reactions.into_iter().collect();
        self
    }
    /// Runs with a chip's emoji when the reader toggles that reaction.
    pub fn on_reaction(
        mut self,
        handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_reaction = Some(Rc::new(handler));
        self
    }
    /// Builds the tooltip shown when a reaction chip is hovered, for example a
    /// list of who reacted with avatars. Without it, a chip with
    /// `Reaction::tooltip` text shows that text.
    pub fn reaction_tooltip(
        mut self,
        builder: impl Fn(&Reaction, &mut Window, &mut App) -> AnyView + 'static,
    ) -> Self {
        self.reaction_tooltip = Some(Rc::new(builder));
        self
    }
    /// Sets the description assistive technology reads for the row, such as
    /// "Arya, 10:42 AM, 2 reactions, edited".
    pub fn aria_description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }
    /// Adds an "Add reaction" button after the chips, for opening an emoji picker.
    pub fn on_add_reaction(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_add_reaction = Some(Rc::new(handler));
        self
    }
    /// Adds a line under the reactions, such as a thread's reply summary,
    /// which Mattermost shows below a post's reactions.
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer.push(footer.into_any_element());
        self
    }
    /// Sets the floating action bar shown while the row is hovered or selected,
    /// usually `message_actions` holding `message_action` buttons.
    ///
    /// Prefer [`Message::actions_with`] in long transcripts: this one asks the
    /// caller to build the bar for every row, though only the hovered or
    /// selected row shows it.
    pub fn actions(mut self, actions: impl IntoElement) -> Self {
        self.actions = Some(Actions::Built(actions.into_any_element()));
        self
    }
    /// Like [`Message::actions`], but builds the bar only while the row is
    /// hovered or selected, so rows the pointer is not on cost nothing for it.
    pub fn actions_with(
        mut self,
        actions: impl FnOnce(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.actions = Some(Actions::Lazy(Box::new(actions)));
        self
    }
    /// Keeps the action bar inside the row's top edge instead of over the
    /// row above, for a row under something the bar must not cover, such
    /// as a divider's label or the edge of a code block.
    pub fn actions_inset(mut self, inset: bool) -> Self {
        self.actions_inset = inset;
        self
    }
}

impl ParentElement for Message {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Styled for Message {
    fn style(&mut self) -> &mut gpui_kit::StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Message {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let colors = theme.colors;
        let dir = theme.direction;
        let view_id = window.current_view();
        let row_state =
            window.with_global_id((self.id.clone(), "row-state").into(), |id, window| {
                window.with_element_state(id, |state: Option<Rc<RowState>>, _| {
                    let state = state.unwrap_or_default();
                    (state.clone(), state)
                })
            });
        let selected = self.highlight == MessageHighlight::Selected;
        // While the list scrolls, the row under the pointer shows none of
        // its hover: highlight, action bar, author extras or gutter time.
        let paused = super::theme::primitives::row_hover_paused(window, cx);
        let compact = self.density == MessageDensity::Compact;
        let group = (!paused
            && !compact
            && self.continuation
            && (self.gutter_time.is_some() || self.timestamp.is_some()))
        .then(|| SharedString::from(format!("message-{}", self.id)));
        // Only the hovered or selected row lays out its action bar; a hidden
        // bar in every row cost each frame its layout, hitboxes and paint.
        let track_hover = self.actions.is_some() || self.author_hover.is_some();
        let show_actions = selected || !paused && track_hover && row_state.hovered();
        let author_hover = self
            .author_hover
            .filter(|_| show_actions && !self.continuation)
            .map(|build| build(window, cx));
        let actions = match self.actions {
            Some(Actions::Built(actions)) if show_actions => Some(actions),
            Some(Actions::Lazy(build)) if show_actions => Some(build(window, cx)),
            _ => None,
        };
        let gutter = if compact {
            theme.space(11.)
        } else {
            theme.space(8.)
        };

        // The name and time take part in a text selection as one unit each,
        // highlighted and copied with the text around them.
        let header_part = |part: &'static str, text: &SharedString, element: AnyElement| {
            selection_unit(
                (self.id.clone(), part),
                header_copy_text(
                    self.copy_prefix.as_deref(),
                    self.copy_source.as_deref(),
                    text,
                ),
                element,
            )
        };
        let gutter_content = if compact {
            // Compact rows always show the time, so the gutter has a fixed
            // width and the body lines up from row to row.
            div().w(gutter).flex_shrink_0().pt(px(2.)).children(
                self.gutter_time
                    .clone()
                    .or(self.timestamp.clone())
                    .map(|time| {
                        let label = time_tooltip(
                            text::xs(div(), &theme).id((self.id.clone(), "gutter-time")),
                            self.timestamp_tooltip.clone(),
                        )
                        .line_height(theme.text(20.))
                        .text_color(colors.muted_foreground)
                        .whitespace_nowrap()
                        .child(time.clone());
                        header_part("gutter-time-text", &time, label.into_any_element())
                    }),
            )
        } else if self.continuation {
            // The hover time floats in the gutter so showing it never changes
            // the row's height.
            div()
                .w(gutter)
                .flex_shrink_0()
                .relative()
                .children(group.clone().and_then(|group| {
                    self.gutter_time
                        .clone()
                        .or(self.timestamp.clone())
                        .map(|time| {
                            hover_reveal_in_group(
                                time_tooltip(
                                    text::xs(div(), &theme).id((self.id.clone(), "gutter-time")),
                                    self.timestamp_tooltip.clone(),
                                )
                                .absolute()
                                .top(px(2.))
                                .inset_end(dir, px(0.))
                                .line_height(theme.text(20.))
                                .text_color(colors.muted_foreground)
                                .whitespace_nowrap()
                                .child(time),
                                group,
                                false,
                            )
                        })
                }))
        } else {
            div()
                .w(gutter)
                .flex_shrink_0()
                .pt(px(2.))
                .children(self.avatar)
        };
        let gutter_content = gutter_content.id((self.id.clone(), "gutter")).when_some(
            self.on_gutter_click.clone(),
            |gutter, handler| {
                gutter.cursor_pointer().on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    handler(event, window, cx)
                })
            },
        );

        // The name, as plain text, a link-styled button or the caller's element.
        let shows_author = !self.continuation;
        // Clipping would cut off the hover underline of a clickable name.
        let clip = self.author_element.is_none() && self.on_author_click.is_none();
        let mut author = shows_author
            .then(|| match (self.author_element, self.author.clone()) {
                (Some(element), _) => Some(element),
                (None, Some(name)) => Some(match self.on_author_click.clone() {
                    Some(handler) => author_button(&self.id, name, handler, &theme),
                    None => name.into_any_element(),
                }),
                (None, None) => None,
            })
            .flatten();

        let mut header_children = self.header;
        let header = (!self.continuation && !compact).then(|| {
            // GPUI reports no text baselines, so `items_baseline` lines the
            // boxes up by their tops and a smaller time or marker sits high.
            // Centred, text of any size lines up to within a pixel, and
            // icons beside it centre on it as Mattermost's do.
            div()
                .flex_row_in(dir)
                .items_center()
                .gap(theme.space(2.))
                .min_w_0()
                .children(author.take().map(|author| {
                    let name = div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(theme.text(14.))
                        .text_color(colors.foreground)
                        .min_w_0()
                        .when(clip, |name| name.overflow_hidden())
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(author)
                        .into_any_element();
                    match &self.author {
                        Some(text) => header_part("author-text", text, name),
                        None => name,
                    }
                }))
                .children(author_hover)
                .children(self.timestamp.clone().map(|time| {
                    let label = time_tooltip(
                        div().id((self.id.clone(), "timestamp")),
                        self.timestamp_tooltip.clone(),
                    )
                    .flex_shrink_0()
                    .text_size(theme.text(12.))
                    .text_color(colors.muted_foreground)
                    .child(time.clone());
                    header_part("timestamp-text", &time, label.into_any_element())
                }))
                .children(std::mem::take(&mut header_children))
        });

        let failed = (self.status == MessageStatus::Failed).then(|| {
            let link = |id: &'static str, label: SharedString, handler: Handler| {
                Button::new((self.id.clone(), id))
                    .variant(ButtonVariant::Link)
                    .size(ButtonSize::Xs)
                    .h(theme.space(5.))
                    .px_0()
                    .label(label)
                    .on_click(move |event, window, cx| handler(event, window, cx))
            };
            div()
                .flex_row_in(dir)
                .items_center()
                .gap(theme.space(2.))
                .text_size(theme.text(12.))
                .text_color(colors.destructive)
                .child(
                    lucide(LucideIcon::CircleAlert)
                        .size(theme.space(3.5))
                        .text_color(colors.destructive),
                )
                .child(locale::text(cx, UiText::MessageFailed))
                .when_some(self.on_retry.clone(), |row, handler| {
                    row.child(link("retry", locale::text(cx, UiText::Retry), handler))
                })
                .when_some(self.on_delete.clone(), |row, handler| {
                    row.child(link("delete", locale::text(cx, UiText::Delete), handler))
                })
        });

        let reactions = (!self.reactions.is_empty() || self.on_add_reaction.is_some()).then(|| {
            let on_reaction = self.on_reaction.clone();
            let tooltip = self.reaction_tooltip.clone();
            div()
                .flex_row_in(dir)
                .flex_wrap()
                .gap(theme.space(1.))
                .pt(theme.space(1.))
                .children(self.reactions.iter().map(|reaction| {
                    reaction_chip(
                        &self.id,
                        reaction,
                        on_reaction.clone(),
                        tooltip.clone(),
                        &theme,
                    )
                }))
                // Like Mattermost's, the add button joins the chips while the
                // row is hovered or selected, so rows the pointer is not on
                // lay out only their chips. A row without a hover bar has no
                // hover tracking, so it keeps the button showing.
                .when_some(
                    self.on_add_reaction
                        .clone()
                        .filter(|_| show_actions || !track_hover),
                    |row, handler| {
                        row.child(
                            div().debug_selector(|| "add-reaction".into()).child(
                                Button::new((self.id.clone(), "add-reaction"))
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::IconXs)
                                    .rounded_full()
                                    .aria_label(locale::text(cx, UiText::AddReaction))
                                    .on_click(move |event, window, cx| handler(event, window, cx))
                                    .child(
                                        lucide(LucideIcon::FaceSlightlySmilingPlus)
                                            .size(theme.space(3.5))
                                            .text_color(colors.muted_foreground),
                                    ),
                            ),
                        )
                    },
                )
        });

        // Compact rows start the body line with the name; continuation rows
        // keep only the time in the gutter.
        let inline_author = (compact && !self.continuation)
            .then(|| author.take())
            .flatten()
            .map(|author| {
                let name = div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.foreground)
                    .whitespace_nowrap()
                    .child(author)
                    .into_any_element();
                match &self.author {
                    Some(text) => header_part("author-text", text, name),
                    None => name,
                }
            });
        let inline_header =
            (compact && !self.continuation && !header_children.is_empty()).then(|| {
                div()
                    .flex_row_in(dir)
                    .items_center()
                    .gap(theme.space(1.))
                    .children(header_children)
            });
        let body = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(theme.space(0.5))
            .children(header)
            .child(
                div()
                    // Wide content (an image, a table) shrinks with the
                    // column instead of widening the row past it.
                    .min_w_0()
                    .text_size(theme.text(14.))
                    .line_height(relative(1.45))
                    .text_color(colors.foreground)
                    .when(compact, |content| {
                        content
                            .flex_row_in(dir)
                            .flex_wrap()
                            .items_baseline()
                            .gap(theme.space(1.5))
                    })
                    .children(inline_author)
                    .children(inline_header)
                    .children(self.children),
            )
            .children(failed)
            .children(reactions)
            .children(self.footer);

        let permalink = colors.warning;
        let copy_prefix = self.copy_prefix.clone();
        let copy_source = self.copy_source.clone();
        let marker_id = self.id.clone();
        let root = div()
            .id(self.id.clone())
            .when_some(group, |row, group| row.group(group))
            .role(Role::ListItem)
            .relative()
            .w_full()
            .flex_row_in(dir)
            .text_start(dir)
            .gap(theme.space(2.))
            .px(theme.space(4.))
            .py(theme.space(if compact { 0.25 } else { 0.5 }))
            .when(!self.continuation && !compact, |row| {
                row.pt(theme.space(2.))
            })
            .border_start_2(dir)
            .border_color(colors.primary.opacity(0.))
            .when(!selected && !paused, |row| {
                row.hover(move |style| style.bg(colors.muted.opacity(0.5)))
            })
            .when(self.highlight == MessageHighlight::Mention, |row| {
                row.bg(colors.mention_highlight().opacity(0.06))
                    .border_color(colors.mention_highlight())
            })
            .when(selected, |row| row.bg(colors.muted))
            .when(self.highlight == MessageHighlight::Permalink, |row| {
                row.bg(permalink.opacity(0.14)).border_color(permalink)
            })
            .when_some(self.description, |row, description| {
                row.aria_description(description)
            })
            .when(self.status == MessageStatus::Pending, |row| {
                row.opacity(0.6)
            })
            .when_some(copy_prefix.clone(), |row, prefix| {
                row.child(copy_marker(
                    &marker_id,
                    'S',
                    &keyed(&prefix, copy_source.as_deref()),
                    false,
                    &theme,
                ))
            })
            .child(gutter_content)
            .child(body)
            // A press on blank space in the row (beside a short line, in a
            // code block's padding, between blocks) starts a selection from
            // the nearest text, as in a browser. A press that does not drag
            // selects nothing, so the row's click still opens it.
            .when_some(self.on_click, |row, handler| {
                // A press on a control in the row (a button, a link card, a
                // reaction, "Show more") is that control's: it claims the
                // press, and the row leaves the click to it.
                //
                // The row tracks its own press rather than take `on_click`:
                // GPUI reports an element with a click under way unhovered
                // once the pointer moves, so a press on the action bar's
                // `...` that moved a pixel hid the bar it was on.
                let state = row_state.clone();
                row.capture_any_mouse_down(|_, _, cx| press::reset(cx))
                    .on_mouse_down(MouseButton::Left, {
                        let state = state.clone();
                        move |event, _, _| *state.press.borrow_mut() = Some(event.clone())
                    })
                    // A press that ends outside the row, or a later press
                    // outside it, is not the start of the row's click: a
                    // release inside near where it began must not open it.
                    .on_mouse_up_out(MouseButton::Left, {
                        let state = state.clone();
                        move |_, _, _| *state.press.borrow_mut() = None
                    })
                    .on_mouse_down_out({
                        let state = state.clone();
                        move |_, _, _| *state.press.borrow_mut() = None
                    })
                    .on_mouse_up(MouseButton::Left, move |event, window, cx| {
                        let Some(down) = state.press.borrow_mut().take() else {
                            return;
                        };
                        let click = ClickEvent::Mouse(gpui_kit::MouseClickEvent {
                            down,
                            up: event.clone(),
                        });
                        if is_plain_click(&click)
                            && !press::claimed(cx)
                            && !TextSelection::has_selection(window, cx)
                        {
                            handler(&click, window, cx)
                        }
                    })
            })
            .when(track_hover, |row| {
                let state = row_state.clone();
                row.on_hover(move |hovered, window, cx| {
                    let paused = super::theme::primitives::row_hover_paused(window, cx);
                    // A paused row shows no hover; the list draws again when
                    // the pause ends.
                    if state.row_hovered.replace(*hovered) != *hovered && !paused {
                        cx.notify(view_id);
                    }
                })
            })
            .when_some(actions, |row, actions| {
                let bar_state = row_state.clone();
                row.child(
                    div()
                        .id((self.id.clone(), "actions"))
                        .absolute()
                        .top(if self.actions_inset {
                            theme.space(1.)
                        } else {
                            -theme.space(3.)
                        })
                        .inset_end(dir, theme.space(4.))
                        // A click between the bar's buttons is not a click
                        // on the row.
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .when(track_hover, |bar| {
                            bar.on_hover(move |hovered, _, cx| {
                                if bar_state.bar_hovered.replace(*hovered) != *hovered {
                                    cx.notify(view_id);
                                }
                            })
                        })
                        .child(actions),
                )
            })
            .when_some(copy_prefix, |row, prefix| {
                let mark = keyed(&prefix, copy_source.as_deref());
                row.child(copy_marker(&marker_id, 'E', &mark, true, &theme))
            });
        apply_style(root, &self.style)
    }
}

/// Whether `event` is a single click that stayed in place: a drag that
/// selects text, or the double or triple click that selects a word or a
/// line, is not a click on the row.
fn is_plain_click(event: &ClickEvent) -> bool {
    match event {
        ClickEvent::Mouse(click) => {
            click.down.click_count == 1
                && (click.up.position - click.down.position).magnitude() < CLICK_SLOP
        }
        ClickEvent::Touch(tap) => tap.tap_count == 1 && !tap.long_press,
        ClickEvent::Keyboard(_) => true,
    }
}

/// How far the pointer may move between press and release for a click.
const CLICK_SLOP: f64 = 4.;

/// The tooltip of a reaction chip: the emoji large on top, `text` (who
/// reacted, such as "Ana and Ben reacted with :tada:") under it, and an
/// optional muted `hint` such as "(click to add)". The default tooltip of a
/// chip with [`Reaction::tooltip`]; a [`Message::reaction_tooltip`] builder
/// can return it with a hint.
pub fn reaction_tooltip(
    reaction: &Reaction,
    text: SharedString,
    hint: Option<SharedString>,
    cx: &mut App,
) -> AnyView {
    emoji_tooltip(
        reaction.emoji.clone(),
        reaction.image.clone(),
        text,
        hint,
        cx,
    )
}

/// A tooltip in the reaction chip's style for anything an emoji stands
/// for, such as a person's custom status: the emoji large on top (`image`
/// for a custom emoji, else the `emoji` text), `text` under it and an
/// optional muted `hint`.
pub fn emoji_tooltip(
    emoji: SharedString,
    image: Option<ImageSource>,
    text: SharedString,
    hint: Option<SharedString>,
    cx: &mut App,
) -> AnyView {
    use gpui_kit::AppContext as _;
    let tip = ReactionTip {
        emoji,
        image,
        text,
        hint,
    };
    cx.new(|_| tip).into()
}

struct ReactionTip {
    emoji: SharedString,
    image: Option<ImageSource>,
    text: SharedString,
    hint: Option<SharedString>,
}

impl gpui_kit::Render for ReactionTip {
    fn render(&mut self, _: &mut Window, cx: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx);
        let big = theme.space(12.);
        let emoji = match self.image.clone() {
            Some(image) => super::theme::primitives::image(image)
                .size(big)
                .into_any_element(),
            None => div()
                .text_size(theme.text(36.))
                .line_height(big)
                .child(self.emoji.clone())
                .into_any_element(),
        };
        surface::tooltip(gpui_kit::base::Tooltip::new("reaction-tooltip"), theme).child(
            div()
                .max_w(theme.space(64.))
                .flex()
                .flex_col()
                .items_center()
                .gap(theme.space(1.))
                .py(theme.space(1.))
                .text_center()
                .child(emoji)
                .child(
                    div()
                        .debug_selector(|| "reaction-tooltip-text".into())
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.text.clone()),
                )
                .children(self.hint.clone().map(|hint| {
                    div()
                        .debug_selector(|| "reaction-tooltip-hint".into())
                        .opacity(0.7)
                        .child(hint)
                })),
        )
    }
}

// Characters every interface font has. For one the font lacks, such as a
// private-use character, the text system tries each installed font in turn,
// and as the marker's text differs from row to row it would do that again
// for every row that scrolls into view.
const MARK_OPEN: char = '\u{A4}';
const MARK_CLOSE: char = '\u{A6}';
/// Between a marker's prefix and its token.
const MARK_TOKEN: char = ':';

/// A secret this process puts in every copy-group marker it draws, so
/// that text a message carries can never pass for a marker: `price
/// ¤S41¦tag`, or the same with a token from another reader's copy, stays as
/// written when copied. It never leaves the process, as a copy takes the
/// markers out. It comes from the standard library's randomly keyed hasher,
/// mixed with the time of first use and an allocation's address, which also
/// vary where the hasher's keys do not (the web).
fn copy_token() -> &'static str {
    static TOKEN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TOKEN.get_or_init(|| {
        use std::hash::{BuildHasher, Hash, Hasher};
        let nanos = web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let place = Box::new(0u8);
        let seed = (nanos, (&raw const *place).addr());
        let word = |salt: u8| {
            let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
            seed.hash(&mut hasher);
            salt.hash(&mut hasher);
            hasher.finish()
        };
        format!("{:016x}{:016x}", word(0), word(1))
    })
}

/// A marker's text: its kind, its prefix in hex, and this process's token.
#[cfg(test)]
fn marker_text(kind: char, prefix: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let token = copy_token();
    let mut out = String::with_capacity(
        MARK_OPEN.len_utf8()
            + 1
            + prefix.len() * 2
            + MARK_TOKEN.len_utf8()
            + token.len()
            + MARK_CLOSE.len_utf8(),
    );
    out.push(MARK_OPEN);
    out.push(kind);
    for byte in prefix.bytes() {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out.push(MARK_TOKEN);
    out.push_str(token);
    out.push(MARK_CLOSE);
    out
}

/// A marker's text from its fields already in hex, `:` between them.
fn marker_hex_text(kind: char, mark: &str) -> String {
    let token = copy_token();
    let mut out = String::with_capacity(
        MARK_OPEN.len_utf8()
            + 1
            + mark.len()
            + MARK_TOKEN.len_utf8()
            + token.len()
            + MARK_CLOSE.len_utf8(),
    );
    out.push(MARK_OPEN);
    out.push(kind);
    out.push_str(mark);
    out.push(MARK_TOKEN);
    out.push_str(token);
    out.push(MARK_CLOSE);
    out
}

/// An invisible selectable marker at the top (`end` false) or bottom of a
/// copy group. A selection that reaches past it takes its text, which
/// [`apply_copy_prefixes`] turns back into the group's prefix. It is a
/// Markdown view so it joins the selection in paint order, like the bodies.
fn copy_marker(id: &ElementId, kind: char, mark: &str, end: bool, theme: &UiTheme) -> AnyElement {
    let text = marker_hex_text(kind, mark);
    div()
        .absolute()
        .left_0()
        .map(|marker| {
            if end {
                marker.bottom_0()
            } else {
                marker.top_0()
            }
        })
        .whitespace_nowrap()
        .text_size(theme.text(1.))
        .line_height(theme.text(1.))
        .text_color(theme.colors.background.opacity(0.))
        .child(
            gpui_kit::component::text::TextView::markdown(
                (id.clone(), if end { "copy-end" } else { "copy-start" }),
                text,
            )
            .selectable(true),
        )
        .into_any_element()
}

/// Wraps `content` as one copy group with `prefix`, like
/// [`Message::copy_prefix`] for a region that is not a `Message`.
pub fn selection_group(
    id: impl Into<ElementId>,
    prefix: impl Into<SharedString>,
    content: impl IntoElement,
    cx: &App,
) -> gpui_kit::Div {
    let theme = UiTheme::read(cx);
    let id = id.into();
    let prefix = prefix.into();
    div()
        .relative()
        .child(copy_marker(&id, 'S', &hex(&prefix), false, theme))
        .child(content)
        .child(copy_marker(&id, 'E', &hex(&prefix), true, theme))
}

/// The markers that make a region, such as a quoted message, copy as a
/// Markdown quote: `> ` before each of its lines, under a `> {header}`
/// line when the selection takes in its start. Place them, absolute, in a
/// `relative` parent around the region.
#[doc(hidden)]
pub fn quote_markers(id: &ElementId, header: &str, theme: &UiTheme) -> (AnyElement, AnyElement) {
    (
        copy_marker(id, 'Q', &hex(header), false, theme),
        copy_marker(id, 'q', "", true, theme),
    )
}

fn hex(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

/// A marker's payload: `prefix`, and the group's source key when it has one.
fn keyed(prefix: &str, key: Option<&str>) -> String {
    match key {
        Some(key) => format!("{}:{}", hex(prefix), hex(key)),
        None => hex(prefix),
    }
}

/// What a copy of a whole message takes in place of its rendered text.
pub struct CopySource {
    /// The text to copy, such as the message's Markdown as written.
    pub source: String,
    /// The message's text as it reads, near enough to tell a selection that
    /// ends at its last word: only its letters and digits are compared.
    pub text: String,
}

/// Turns a [`Message::copy_source`] key back into what a copy of the whole
/// message takes, or `None` to copy its rendered text.
type CopySourceFn = dyn Fn(&str, &App) -> Option<CopySource>;

struct CopySources(Rc<CopySourceFn>);

impl gpui_kit::Global for CopySources {}

/// Sets how [`Message::copy_source`] keys turn into what a copy of a whole
/// message takes, such as the message's Markdown as written.
pub fn set_copy_sources(
    cx: &mut App,
    sources: impl Fn(&str, &App) -> Option<CopySource> + 'static,
) {
    cx.set_global(CopySources(Rc::new(sources)));
}

/// The text a copy of the window's selection takes: [`apply_copy_prefixes`]
/// with the sources set by [`set_copy_sources`].
pub fn selection_copy_text(window: &mut Window, cx: &mut App) -> String {
    let text = TextSelection::selected_text(window, cx);
    let sources = cx
        .try_global::<CopySources>()
        .map(|sources| sources.0.clone());
    apply_copy_prefixes_with(&text, |key| {
        sources.as_ref().and_then(|source| source(key, cx))
    })
}

/// Whether a selection's text crosses a copy group's edge.
#[doc(hidden)]
pub fn has_copy_groups(text: &str) -> bool {
    next_marker(text).is_some()
}

/// A copy-group marker found in a selection's text.
enum Marker {
    /// A group starts, with its prefix and its [`Message::copy_source`] key
    /// (empty without one).
    Start(String, String),
    /// A name or time: its group's prefix, its own text and its group's key.
    Header(String, String, String),
    /// A group ends, with its prefix. Its source key, also in the marker,
    /// came with its start.
    End(String),
    /// A quoted region starts, with its header.
    QuoteStart(String),
    /// A quoted region ends.
    QuoteEnd,
}

/// The first copy-group marker in `text`: where it is, and what it says.
/// Only a marker this process drew, ending with its token, counts; any other
/// text, well formed or not, is the reader's own.
fn next_marker(text: &str) -> Option<(std::ops::Range<usize>, Marker)> {
    let token = copy_token();
    let mut from = 0;
    while let Some(found) = text[from..].find(MARK_OPEN) {
        let open = from + found;
        let after = &text[open + MARK_OPEN.len_utf8()..];
        let kind = after.chars().next();
        let payload: &str = after
            .get(1..)
            .map(|rest| {
                let len = rest
                    .find(|c: char| !matches!(c, '0'..='9' | 'a'..='f' | ':'))
                    .unwrap_or(rest.len());
                &rest[..len]
            })
            .unwrap_or_default();
        let closed = after
            .get(1 + payload.len()..)
            .is_some_and(|rest| rest.starts_with(MARK_CLOSE));
        // The fields before the token, for a marker this process drew.
        let fields = payload
            .strip_suffix(token)
            .and_then(|rest| rest.strip_suffix(MARK_TOKEN));
        if closed && let Some(marker) = fields.and_then(|fields| parse_marker(kind, fields)) {
            let end = open + MARK_OPEN.len_utf8() + 1 + payload.len() + MARK_CLOSE.len_utf8();
            return Some((open..end, marker));
        }
        from = open + MARK_OPEN.len_utf8();
    }
    None
}

/// The marker of `kind` with `payload` (hex fields split by `:`), when it
/// is well formed.
fn parse_marker(kind: Option<char>, payload: &str) -> Option<Marker> {
    let decode = |hex: &str| -> Option<String> {
        if !hex.len().is_multiple_of(2) {
            return None;
        }
        let bytes: Vec<u8> = (0..hex.len() / 2)
            .filter_map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok())
            .collect();
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    let fields: Vec<&str> = payload.split(':').collect();
    match (kind?, fields.as_slice()) {
        ('S', [prefix]) => Some(Marker::Start(decode(prefix)?, String::new())),
        ('S', [prefix, key]) => Some(Marker::Start(decode(prefix)?, decode(key)?)),
        ('H', [prefix, part]) => Some(Marker::Header(
            decode(prefix)?,
            decode(part)?,
            String::new(),
        )),
        ('H', [prefix, part, key]) => {
            Some(Marker::Header(decode(prefix)?, decode(part)?, decode(key)?))
        }
        ('E', [prefix]) | ('E', [prefix, _]) => decode(prefix).map(Marker::End),
        ('Q', [header]) => decode(header).map(Marker::QuoteStart),
        ('q', [""]) => Some(Marker::QuoteEnd),
        _ => None,
    }
}

/// Turns the copy-group markers in a selection's text into prefixes. A
/// group whose start is in the selection (its name or time, or the top of a
/// row without them) becomes one line that starts with its prefix; text the
/// selection took up from the middle of a group, and text outside groups,
/// keeps no prefix. A selection of a name or time alone copies its text.
/// A quoted region copies as a Markdown quote.
/// `copy_selection` calls this, so apps only need it for their own copy.
pub fn apply_copy_prefixes(text: &str) -> String {
    apply_copy_prefixes_with(text, |_| None)
}

/// [`apply_copy_prefixes`], where a whole message with a
/// [`Message::copy_source`] key copies as `source(key)` when that is set. A
/// selection takes in a whole message when it runs from its name or time
/// (or the top of a row without them) past its end, or to its last word.
pub fn apply_copy_prefixes_with(text: &str, source: impl Fn(&str) -> Option<CopySource>) -> String {
    if !has_copy_groups(text) {
        return text.to_string();
    }
    let mut copy = Copy::default();
    // The names and times taken in, for a selection of nothing else.
    let mut header: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some((range, marker)) = next_marker(rest) {
        copy.buffer.push_str(&rest[..range.start]);
        rest = &rest[range.end..];
        match marker {
            // A group starts: what came before belongs to the group already open.
            Marker::Start(prefix, key) => copy.start_group(prefix, key),
            // A name or time: it starts its group, as its start marker does,
            // and stands in for its text.
            Marker::Header(prefix, part, key) => {
                header.push(part);
                if copy.group.as_ref().map(|group| &group.prefix) != Some(&prefix) {
                    copy.start_group(prefix, key);
                }
            }
            // A group ends: what came before is its text, prefixed only when
            // the selection took in the group's start, and replaced by its
            // source when it took in all of it.
            Marker::End(prefix) => {
                copy.flush();
                if let Some(group) = copy.group.take().filter(|group| group.prefix == prefix) {
                    copy.take_source(group, true, &source);
                }
                copy.pending = None;
            }
            // A quoted region starts, under its header.
            Marker::QuoteStart(quote_header) => {
                copy.flush();
                if let Some(prefix) = copy.pending.take() {
                    copy.lines.push(prefix.trim_end().to_string());
                }
                copy.lines.push(format!("> {quote_header}"));
                copy.quote = true;
            }
            // A quoted region ends; one the selection entered from its middle
            // is quoted all the same.
            Marker::QuoteEnd => {
                copy.quote = true;
                copy.flush();
                copy.quote = false;
            }
        }
    }
    copy.buffer.push_str(rest);
    copy.flush();
    // A selection that ends inside a message it started at takes it whole
    // when it reached its last word.
    if let Some(group) = copy.group.take() {
        copy.take_source(group, false, &source);
    }
    if copy.lines.is_empty() {
        return header.join(" ");
    }
    copy.lines.join("\n")
}

/// The copy [`apply_copy_prefixes_with`] builds, line by line.
#[derive(Default)]
struct Copy {
    lines: Vec<String>,
    /// Text since the last marker.
    buffer: String,
    /// The prefix of the group whose start the selection took in, until its
    /// first text takes it.
    pending: Option<String>,
    /// That group.
    group: Option<Group>,
    /// Inside a quoted region.
    quote: bool,
}

/// A group whose start a selection took in.
struct Group {
    prefix: String,
    /// Its [`Message::copy_source`] key, empty without one.
    key: String,
    /// The line of the copy it starts on.
    first_line: usize,
    /// The text selected in it so far.
    text: String,
}

impl Copy {
    fn start_group(&mut self, prefix: String, key: String) {
        self.flush();
        self.pending = Some(prefix.clone());
        self.group = Some(Group {
            prefix,
            key,
            first_line: self.lines.len(),
            text: String::new(),
        });
    }

    /// Replaces `group`'s lines with its source when the selection took it
    /// in whole: past its end (`ended`), or up to its last word.
    fn take_source(
        &mut self,
        group: Group,
        ended: bool,
        source: &impl Fn(&str) -> Option<CopySource>,
    ) {
        if group.key.is_empty() {
            return;
        }
        let Some(copy) = source(&group.key) else {
            return;
        };
        if !ended && !reaches_the_end(&group.text, &copy.text) {
            return;
        }
        self.lines.truncate(group.first_line);
        self.lines
            .push(join_copy_prefix(&group.prefix, copy.source.trim()));
    }

    fn flush(&mut self) {
        let buffer = std::mem::take(&mut self.buffer);
        if let Some(group) = &mut self.group {
            group.text.push_str(&buffer);
        }
        let text = buffer.trim();
        if text.is_empty() {
            return;
        }
        if self.quote {
            self.lines.extend(
                text.lines()
                    .map(|line| format!("> {line}").trim_end().to_string()),
            );
        } else {
            self.lines
                .push(format!("{}{text}", self.pending.take().unwrap_or_default()));
        }
    }
}

/// Whether `selected`, a message's text from its start, is all of `text`,
/// its whole text as it reads: whether the selection ends where the
/// message ends, not just on the same words. Its letters and digits must
/// match, and so must its last character, so a selection that stops short
/// of a closing emoji or mark (`done` of `done ✅`) is not the whole message.
/// Formatting renders spaces and marks differently, so the rest is not
/// compared; when the two differ otherwise, the copy keeps the rendered text.
fn reaches_the_end(selected: &str, text: &str) -> bool {
    let letters = |text: &str| -> Vec<char> {
        text.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let last = |text: &str| text.trim_end().chars().next_back();
    let (selected_letters, text_letters) = (letters(selected), letters(text));
    !text_letters.is_empty() && selected_letters == text_letters && last(selected) == last(text)
}

/// `text` after a copy's `prefix`, such as `"Ada [12:24]: "`, on the line
/// below it when `text` starts with a Markdown block (a code fence, list,
/// quote, table or heading) that only reads as one at the start of a line.
pub fn join_copy_prefix(prefix: &str, text: &str) -> String {
    let first = text.lines().next().unwrap_or_default().trim_start();
    let ordered = first.split_once(['.', ')']).is_some_and(|(number, rest)| {
        !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()) && rest.starts_with(' ')
    });
    let block = ["```", "~~~", "- ", "* ", "+ ", "> ", "|", "#"]
        .iter()
        .any(|start| first.starts_with(start))
        || ordered;
    if block && !prefix.is_empty() {
        format!("{}\n{text}", prefix.trim_end())
    } else {
        format!("{prefix}{text}")
    }
}

/// What a name or time copies: its group's marker holding `text`, when the
/// row is a copy group, so the copy reads one line per message.
fn header_copy_text(prefix: Option<&str>, key: Option<&str>, text: &str) -> SharedString {
    let Some(prefix) = prefix else {
        return text.to_string().into();
    };
    let hex = |text: &str| -> String { text.bytes().map(|byte| format!("{byte:02x}")).collect() };
    let key = key.map(|key| format!(":{}", hex(key))).unwrap_or_default();
    marker_hex_text('H', &format!("{}:{}{key}", hex(prefix), hex(text))).into()
}

/// `child`, taking part in the window's text selection as one unit: a
/// selection that reaches it highlights all of it and copies `copy`. Over
/// it the pointer is the text cursor, unless `child` sets its own.
fn selection_unit(
    id: impl Into<ElementId>,
    copy: impl Into<SharedString>,
    child: AnyElement,
) -> AnyElement {
    SelectionUnit {
        id: id.into(),
        copy: copy.into(),
        child,
    }
    .into_any_element()
}

struct SelectionUnit {
    id: ElementId,
    copy: SharedString,
    child: AnyElement,
}

/// What a [`SelectionUnit`] keeps between frames.
struct UnitState {
    handle: TextSelectionHandle,
    copy: SharedString,
    /// The view that last painted the unit, drawn again when its selection
    /// changes; a cached view would otherwise replay the old highlight.
    view: Rc<std::cell::Cell<Option<EntityId>>>,
    _changed: Subscription,
}

impl Element for SelectionUnit {
    type RequestLayoutState = (TextSelectionHandle, Rc<std::cell::Cell<Option<EntityId>>>);
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let copy = self.copy.clone();
        let state = window.with_element_state(
            global_id.expect("a selection unit has an id"),
            |state: Option<UnitState>, _| {
                let state = state.unwrap_or_else(|| {
                    let handle = TextSelectionHandle::new(copy.to_string(), cx);
                    let view = Rc::new(std::cell::Cell::new(None));
                    let changed = handle.subscribe(
                        {
                            let view = view.clone();
                            move |_, cx| {
                                if let Some(view) = view.get() {
                                    cx.notify(view);
                                }
                            }
                        },
                        cx,
                    );
                    UnitState {
                        handle,
                        copy: copy.clone(),
                        view,
                        _changed: changed,
                    }
                });
                if state.copy != copy {
                    state.handle.set_fallback_copy_text(copy.to_string(), cx);
                }
                let state = UnitState { copy, ..state };
                ((state.handle.clone(), state.view.clone()), state)
            },
        );
        (self.child.request_layout(window, cx), state)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        // Under the child's own hitboxes, so a control in it keeps its press.
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        self.child.prepaint(window, cx);
        hitbox
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (handle, view): &mut Self::RequestLayoutState,
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        view.set(Some(window.current_view()));
        // Registered as it paints, so it takes its place in reading order
        // among the Markdown views around it.
        let registration = TextSelectionRegistration::new(hitbox.clone(), bounds)
            .in_paint_order()
            .with_text_bounds(vec![bounds])
            .with_rendered_element(handle, window, cx);
        handle.register(registration, window, cx);
        if handle.snapshot(cx).is_some() {
            let color = gpui_kit::base::Theme::global(cx).tokens.colors.selection;
            window.paint_quad(gpui_kit::fill(bounds, color));
        }
        window.set_cursor_style(CursorStyle::IBeam, hitbox);
        self.child.paint(window, cx);
    }
}

/// Adds the full-date tooltip to a time label when one is set.
fn time_tooltip(
    label: gpui_kit::Stateful<gpui_kit::Div>,
    tooltip: Option<SharedString>,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    label.when_some(tooltip, |label, text| {
        label.anchored_tooltip(move |_, cx| text_tooltip(text.clone(), cx))
    })
}

fn reaction_chip(
    message: &ElementId,
    reaction: &Reaction,
    on_reaction: Option<ReactionHandler>,
    tooltip: Option<ReactionTooltip>,
    theme: &UiTheme,
) -> impl IntoElement {
    let colors = theme.colors;
    let emoji = reaction.emoji.clone();
    let label = reaction
        .label
        .clone()
        .unwrap_or_else(|| format!("{} {}", reaction.emoji, reaction.count).into());
    let glyph = match reaction.image.clone() {
        Some(image) => super::theme::primitives::image(image)
            .size(theme.space(4.))
            .flex_shrink_0()
            .into_any_element(),
        None => div()
            .text_size(theme.text(14.))
            .child(reaction.emoji.clone())
            .into_any_element(),
    };
    // Named inside the wrapper below, which the emoji names: no id string
    // is formatted per chip per frame.
    let chip = Button::new("chip")
        .variant(ButtonVariant::Outline)
        .size(ButtonSize::Xs)
        .h(theme.space(6.))
        .px(theme.space(2.))
        .gap(theme.space(1.5))
        .rounded_full()
        .when(reaction.reacted, |chip| {
            chip.bg(colors.primary.opacity(0.1))
                .border_color(colors.primary.opacity(0.5))
        })
        .aria_label(label)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            if let Some(handler) = &on_reaction {
                handler(&emoji, window, cx);
            }
        })
        .child(glyph)
        .child(
            div()
                .text_size(theme.text(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if reaction.reacted {
                    colors.link()
                } else {
                    colors.muted_foreground
                })
                .child(reaction.count.to_string()),
        );
    let tooltip: Option<ReactionTooltip> = match (tooltip, reaction.tooltip.clone()) {
        (Some(builder), _) => Some(builder),
        (None, Some(text)) => Some(Rc::new(
            move |reaction: &Reaction, _: &mut Window, cx: &mut App| {
                reaction_tooltip(reaction, text.clone(), None, cx)
            },
        )),
        (None, None) => None,
    };
    let reaction = reaction.clone();
    div()
        .id((message.clone(), reaction.emoji.clone()))
        .when_some(tooltip, move |wrapper, builder| {
            wrapper.anchored_tooltip(move |window, cx| builder(&reaction, window, cx))
        })
        .child(chip)
}

/// The sender's name as a link-styled button that reports its own bounds.
fn author_button(
    id: &ElementId,
    name: SharedString,
    handler: AuthorHandler,
    theme: &UiTheme,
) -> AnyElement {
    let bounds = Rc::new(std::cell::Cell::new(Bounds::default()));
    let measured = bounds.clone();
    let theme = theme.clone();
    Button::new((id.clone(), "author"))
        .aria_label(name.clone())
        .style_with(move |base| {
            let focus_theme = theme.clone();
            base.role(Role::Link)
                .rounded(theme.radius.sm)
                .justify_start()
                .cursor_pointer()
                .hover(|style| style.underline())
                .focus_visible(move |style| focus::ring(style, &focus_theme))
        })
        .on_click(move |event, window, cx| {
            cx.stop_propagation();
            handler(event, bounds.get(), window, cx)
        })
        .child(name)
        .on_prepaint(move |bounds, _, _| measured.set(bounds))
        .into_any_element()
}

/// The floating bar that holds a message's hover actions.
pub fn message_actions(cx: &App) -> gpui_kit::Div {
    let theme = UiTheme::read(cx);
    div()
        .flex_row_in(theme.direction)
        .items_center()
        .gap(theme.space(0.5))
        .p(theme.space(0.5))
        .rounded(theme.radius.lg)
        .border_1()
        .border_color(theme.colors.border)
        .bg(theme.colors.background)
        .shadow(theme.shadows.sm.to_vec())
}

/// An icon button for `message_actions`, named for assistive technology.
pub fn message_action(
    id: impl Into<ElementId>,
    icon: LucideIcon,
    label: impl Into<SharedString>,
    cx: &App,
) -> Button {
    let theme = UiTheme::read(cx);
    Button::new(id)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::IconSm)
        .aria_label(label)
        .child(
            lucide(icon)
                .size(theme.space(4.))
                .text_color(theme.colors.muted_foreground),
        )
}

/// A one-click reaction for `message_actions`, such as a recent emoji next
/// to the picker button: `emoji` as its glyph, or `image` for a custom
/// emoji, named `label` for assistive technology.
pub fn message_emoji_action(
    id: impl Into<ElementId>,
    emoji: impl Into<SharedString>,
    image: Option<ImageSource>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Button {
    let theme = UiTheme::read(cx);
    let glyph = match image {
        Some(image) => super::theme::primitives::image(image)
            .size(theme.space(4.5))
            .into_any_element(),
        None => div()
            .text_size(theme.text(16.))
            .line_height(theme.space(5.))
            .child(emoji.into())
            .into_any_element(),
    };
    Button::new(id)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::IconSm)
        .aria_label(label)
        .child(glyph)
}

/// A centered date label between two rules, such as "Today" or "Monday, October 27".
pub fn day_divider(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &App,
) -> impl IntoElement {
    let theme = UiTheme::read(cx);
    let rule = || surface::divider(div().flex_1(), theme, Axis::Horizontal);
    div()
        .id(id)
        .role(Role::Splitter)
        .w_full()
        .flex()
        .items_center()
        .gap(theme.space(3.))
        .px(theme.space(4.))
        .py(theme.space(2.))
        .child(rule())
        .child(day_pill(label.into(), theme))
        .child(rule())
}

/// The rounded date label of a [`day_divider`].
fn day_pill(label: SharedString, theme: &UiTheme) -> gpui_kit::Div {
    div()
        .px(theme.space(3.))
        .h(theme.space(6.))
        .flex()
        .items_center()
        .rounded_full()
        .border_1()
        .border_color(theme.colors.border)
        .bg(theme.colors.background)
        .text_size(theme.text(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.foreground)
        .child(label)
}

/// The destructive rule that marks where unread messages start.
pub fn new_messages_divider(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &App,
) -> impl IntoElement {
    let theme = UiTheme::read(cx);
    div()
        .id(id)
        .role(Role::Splitter)
        .w_full()
        .flex_row_in(theme.direction)
        .items_center()
        .gap(theme.space(2.))
        .px(theme.space(4.))
        .py(theme.space(1.))
        .child(
            surface::divider(div().flex_1(), theme, Axis::Horizontal)
                .bg(theme.colors.new_messages()),
        )
        .child(new_messages_label(label.into(), theme))
}

/// One line for a day whose first message is also the first unread: the
/// new-messages rule with the date in its middle, instead of a
/// [`day_divider`] right above a [`new_messages_divider`].
pub fn new_messages_day_divider(
    id: impl Into<ElementId>,
    day: impl Into<SharedString>,
    label: impl Into<SharedString>,
    cx: &App,
) -> impl IntoElement {
    let theme = UiTheme::read(cx);
    let rule = || {
        surface::divider(div().flex_1(), theme, Axis::Horizontal).bg(theme.colors.new_messages())
    };
    div()
        .id(id)
        .role(Role::Splitter)
        .w_full()
        .flex_row_in(theme.direction)
        .items_center()
        .gap(theme.space(2.))
        .px(theme.space(4.))
        .py(theme.space(2.))
        .child(rule())
        .child(day_pill(day.into(), theme))
        .child(rule())
        .child(new_messages_label(label.into(), theme))
}

/// The words at the end of the new-messages rule, in its color.
fn new_messages_label(label: SharedString, theme: &UiTheme) -> gpui_kit::Div {
    div()
        .text_size(theme.text(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.colors.new_messages())
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_markers_become_one_line_per_group() {
        let mark = marker_text;
        let ada = "Ada [12:24]: ";
        let niklaus = "Niklaus [12:24]: ";
        // From Ada's name to inside Niklaus's message.
        let text = format!(
            "{}\n{}\nworked!\n{}\n{}\n{}\nBack online.",
            header_copy_text(Some(ada), None, "Ada"),
            header_copy_text(Some(ada), None, "12:24"),
            mark('E', ada),
            mark('S', niklaus),
            header_copy_text(Some(niklaus), None, "Niklaus"),
        );
        assert_eq!(
            apply_copy_prefixes(&text),
            "Ada [12:24]: worked!\nNiklaus [12:24]: Back online."
        );
        // From inside Ada's message: her name is not selected, so her text
        // has no prefix.
        let text = format!(
            "worked!\n{}\n{}\nBack online.",
            mark('E', ada),
            mark('S', niklaus)
        );
        assert_eq!(
            apply_copy_prefixes(&text),
            "worked!\nNiklaus [12:24]: Back online."
        );
        // A continuation row has no name; its start stands in for it.
        let text = format!("{}\nhello", mark('S', "Ada: "));
        assert_eq!(apply_copy_prefixes(&text), "Ada: hello");
        // A name or time alone copies as itself.
        let text = format!(
            "{}\n{}",
            header_copy_text(Some(ada), None, "Ada"),
            header_copy_text(Some(ada), None, "12:24"),
        );
        assert_eq!(apply_copy_prefixes(&text), "Ada 12:24");
        assert_eq!(header_copy_text(None, None, "Ada").as_ref(), "Ada");
        assert_eq!(apply_copy_prefixes("plain"), "plain");
        // The marker characters in the reader's own text stay as they are.
        for own in [
            "5 \u{A4} each \u{A6} ",
            "\u{A4}S41",
            "\u{A4}Sxy\u{A6}",
            "\u{A4}S4\u{A6}",
        ] {
            assert!(!has_copy_groups(own), "{own:?}");
            assert_eq!(apply_copy_prefixes(own), own);
        }
    }

    /// Text a message carries can't pass for a copy-group marker, even well
    /// formed: copied, it stays exactly as written, alone or between real
    /// markers, so a message can't change what a reader pastes.
    #[test]
    fn literal_marker_text_is_copied_as_written() {
        let forged = [
            "price \u{A4}S41\u{A6}tag".to_string(),
            "\u{A4}E4164613a20\u{A6}".to_string(),
            // Another process's token, or a near miss of this one's.
            format!("x \u{A4}S41:{}\u{A6} y", "0".repeat(32)),
            format!("x \u{A4}S41:{}\u{A6} y", &copy_token()[1..]),
            format!("x \u{A4}S41:{}0\u{A6} y", copy_token()),
        ];
        for own in &forged {
            assert!(!has_copy_groups(own), "{own:?}");
            assert_eq!(&apply_copy_prefixes(own), own);
        }
        // Between real markers, the message's text is still its own.
        let text = format!(
            "{}{}\n{}{}\n{}",
            marker_text('S', "Ada: "),
            forged[0],
            marker_text('E', "Ada: "),
            marker_text('S', "Bob: "),
            "hi"
        );
        assert_eq!(
            apply_copy_prefixes(&text),
            format!("Ada: {}\nBob: hi", forged[0])
        );
        // One process, one token.
        assert_eq!(copy_token(), copy_token());
        assert_eq!(copy_token().len(), 32);
    }

    #[test]
    fn a_whole_message_copies_its_source_and_a_quote_copies_as_a_quote() {
        let mark = marker_hex_text;
        let ada = "Ada [12:24]: ";
        let end = |key: &str| mark('E', &format!("{}:{}", hex(ada), hex(key)));
        let source = |key: &str| {
            (key == "p1").then(|| CopySource {
                source: "**Ship it** after `review`".into(),
                text: "Ship it after review".into(),
            })
        };
        // From Ada's name to her message's end: its source, prefixed.
        let name = header_copy_text(Some(ada), Some("p1"), "Ada");
        let whole = format!("{name}\nShip it after review\n{}", end("p1"));
        assert_eq!(
            apply_copy_prefixes_with(&whole, source),
            "Ada [12:24]: **Ship it** after `review`"
        );
        // From her name to her last word, short of the end marker: whole too.
        let to_last_word = format!("{name}\nShip it after review");
        assert_eq!(
            apply_copy_prefixes_with(&to_last_word, source),
            "Ada [12:24]: **Ship it** after `review`"
        );
        // From her name to the middle: the rendered text.
        let to_middle = format!("{name}\nShip it after");
        assert_eq!(
            apply_copy_prefixes_with(&to_middle, source),
            "Ada [12:24]: Ship it after"
        );
        // From her name to the end of an opening the message ends with too:
        // only what was selected.
        let repeats = |key: &str| {
            (key == "p1").then(|| CopySource {
                source: "Release notes posted.\n\nAsk here.\n\nRelease notes posted.".into(),
                text: "Release notes posted.\nAsk here.\nRelease notes posted.".into(),
            })
        };
        // From her name to the last word, short of a closing emoji: only
        // what was selected.
        let emoji = |key: &str| {
            (key == "p1").then(|| CopySource {
                source: "Ship it, **done** ✅".into(),
                text: "Ship it, done ✅".into(),
            })
        };
        let to_done = format!("{name}\nShip it, done");
        assert_eq!(
            apply_copy_prefixes_with(&to_done, emoji),
            "Ada [12:24]: Ship it, done"
        );
        let to_emoji = format!("{name}\nShip it, done ✅");
        assert_eq!(
            apply_copy_prefixes_with(&to_emoji, emoji),
            "Ada [12:24]: Ship it, **done** ✅"
        );
        let to_first = format!("{name}\nRelease notes posted.");
        assert_eq!(
            apply_copy_prefixes_with(&to_first, repeats),
            "Ada [12:24]: Release notes posted."
        );
        // Without a source for its key, or without one at all: the text.
        assert_eq!(
            apply_copy_prefixes_with(&whole, |_| None),
            "Ada [12:24]: Ship it after review"
        );
        // Part of the message: the rendered text, with no prefix.
        let part = format!("after review\n{}", end("p1"));
        assert_eq!(apply_copy_prefixes_with(&part, source), "after review");

        // A quoted message inside a message copies as a Markdown quote,
        // under its author and time when the selection took in its start.
        let quoted = format!(
            "{}\nSee this\n{}\nFirst line\nSecond line\n{}\n{}",
            mark('S', &hex(ada)),
            mark('Q', &hex("**Lena** [09:12]:")),
            mark('q', ""),
            end("p2"),
        );
        assert_eq!(
            apply_copy_prefixes(&quoted),
            "Ada [12:24]: See this\n> **Lena** [09:12]:\n> First line\n> Second line"
        );
        // From the middle of the quote: its lines, still quoted.
        let middle = format!("Second line\n{}\n{}", mark('q', ""), end("p2"));
        assert_eq!(apply_copy_prefixes(&middle), "> Second line");
    }
    #[test]
    fn a_message_that_starts_with_a_block_starts_below_its_prefix() {
        let ada = "Ada [12:24]: ";
        for block in [
            "```\nlet x = 1;\n```",
            "- one\n- two",
            "1. one",
            "> quoted",
            "| a | b |",
            "## Notes",
        ] {
            assert_eq!(
                join_copy_prefix(ada, block),
                format!("Ada [12:24]:\n{block}")
            );
        }
        assert_eq!(join_copy_prefix(ada, "Ship it"), "Ada [12:24]: Ship it");
        assert_eq!(
            join_copy_prefix(ada, "2024 was long"),
            "Ada [12:24]: 2024 was long"
        );
        assert_eq!(join_copy_prefix("", "- one"), "- one");
    }
    use gpui_kit::{Context, Pixels, Render, TestAppContext, VisualTestContext};

    struct Probe(MessageDensity);

    impl Render for Probe {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .flex()
                .flex_col()
                .w(px(600.))
                .child(
                    div().debug_selector(|| "post".into()).child(
                        Message::new("post")
                            .density(self.0)
                            .author("Arya")
                            .timestamp("10:42")
                            .header_child(div().child("Bot"))
                            .child("First line"),
                    ),
                )
                .child(
                    div().debug_selector(|| "follow".into()).child(
                        Message::new("follow")
                            .density(self.0)
                            .continuation(true)
                            .gutter_time("10:43")
                            .child("Second"),
                    ),
                )
        }
    }

    fn row_heights(cx: &mut TestAppContext, density: MessageDensity) -> (Pixels, Pixels) {
        let window = cx.add_window(|_, _| Probe(density));
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let height = |cx: &mut VisualTestContext, id: &'static str| {
            cx.debug_bounds(id)
                .unwrap_or_else(|| panic!("{id} drew"))
                .size
                .height
        };
        (height(&mut cx, "post"), height(&mut cx, "follow"))
    }

    #[gpui_kit::test]
    fn compact_rows_are_one_line_and_shorter(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let (standard_first, standard_follow) = row_heights(cx, MessageDensity::Standard);
        let (compact_first, compact_follow) = row_heights(cx, MessageDensity::Compact);
        assert!(
            compact_first < standard_first,
            "compact first row {compact_first:?} should be shorter than {standard_first:?}"
        );
        assert!(compact_follow < standard_follow);
        // One line: the name sits inline, so the first row is as tall as a continuation row.
        assert_eq!(compact_first, compact_follow);
    }

    struct GutterProbe(Rc<std::cell::Cell<usize>>);

    impl Render for GutterProbe {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.0.clone();
            div().w(px(600.)).child(
                div().debug_selector(|| "row".into()).child(
                    Message::new("row")
                        .continuation(true)
                        .gutter_time("10:43")
                        .timestamp_tooltip("Tuesday, 3 November 2026 at 10:43")
                        .on_gutter_click(move |_, _, _| clicks.set(clicks.get() + 1))
                        .child("Second"),
                ),
            )
        }
    }

    /// The gutter of a continuation row is a click target, and the body is not
    /// (karyalabs/gpuicn#98).
    #[gpui_kit::test]
    fn the_gutter_selects_the_row_and_the_body_does_not(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let clicks = Rc::new(std::cell::Cell::new(0));
        let probe = clicks.clone();
        let window = cx.add_window(move |_, _| GutterProbe(probe));
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let row = cx.debug_bounds("row").expect("row drew");
        let y = row.center().y;
        // The gutter starts after the row's 16px padding and 2px bar.
        cx.simulate_click(
            gpui_kit::point(row.left() + px(30.), y),
            gpui_kit::Modifiers::default(),
        );
        assert_eq!(clicks.get(), 1);
        cx.simulate_click(
            gpui_kit::point(row.left() + px(200.), y),
            gpui_kit::Modifiers::default(),
        );
        assert_eq!(clicks.get(), 1);
    }

    struct RowClickProbe(Rc<std::cell::Cell<usize>>);

    impl Render for RowClickProbe {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.0.clone();
            div().w(px(600.)).child(
                div().debug_selector(|| "row".into()).child(
                    Message::new("row")
                        .continuation(true)
                        .gutter_time("10:43")
                        .on_gutter_click(|_, _, _| {})
                        .reactions([Reaction::new("👍", 2, false)])
                        .on_reaction(|_, _, _| {})
                        .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
                        .child(div().h(px(40.)).child("Body")),
                ),
            )
        }
    }

    /// A press on the row that is let go outside it leaves nothing behind:
    /// a later press just outside the row's edge, let go inside it near
    /// where the first press began, does not open the row.
    #[gpui_kit::test]
    fn a_press_released_outside_the_row_does_not_open_it_later(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, MouseButton};
        cx.update(super::super::theme::init);
        let clicks = Rc::new(std::cell::Cell::new(0));
        let probe = clicks.clone();
        let window = cx.add_window(move |_, _| RowClickProbe(probe));
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let row = cx.debug_bounds("row").expect("row drew");
        let body = gpui_kit::point(row.left() + px(300.), row.top() + px(20.));
        let away = gpui_kit::point(body.x, row.bottom() + px(60.));
        let just_outside = gpui_kit::point(body.x, row.bottom() + px(1.));
        let near_first = gpui_kit::point(body.x + px(1.), body.y);

        cx.simulate_mouse_down(body, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(away, MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_mouse_down(just_outside, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(near_first, MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(
            clicks.get(),
            0,
            "a release inside opened the row from a stale press"
        );

        // The row still opens on a plain click.
        cx.simulate_click(body, Modifiers::default());
        assert_eq!(clicks.get(), 1);
    }

    struct ControlInBodyProbe(Rc<std::cell::Cell<usize>>, Rc<std::cell::Cell<usize>>);

    impl Render for ControlInBodyProbe {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let (rows, buttons) = (self.0.clone(), self.1.clone());
            div().w(px(600.)).child(
                Message::new("row")
                    .on_click(move |_, _, _| rows.set(rows.get() + 1))
                    .child(
                        div().h(px(40.)).child(
                            // Like a code block's copy button: its handler
                            // does not stop propagation.
                            div().debug_selector(|| "control".into()).child(
                                Button::new("copy")
                                    .label("Copy")
                                    .on_click(move |_, _, _| buttons.set(buttons.get() + 1)),
                            ),
                        ),
                    ),
            )
        }
    }

    /// A button inside the body claims its press, so the row does not open
    /// even though the button lets the click propagate (matty#749).
    #[gpui_kit::test]
    fn a_control_in_the_body_keeps_its_click(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let rows = Rc::new(std::cell::Cell::new(0));
        let buttons = Rc::new(std::cell::Cell::new(0));
        let (row_probe, button_probe) = (rows.clone(), buttons.clone());
        let window = cx.add_window(move |_, _| ControlInBodyProbe(row_probe, button_probe));
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let control = cx.debug_bounds("control").expect("control drew");
        cx.simulate_click(control.center(), gpui_kit::Modifiers::default());
        assert_eq!(buttons.get(), 1, "the button ran");
        assert_eq!(rows.get(), 0, "the row left the click to the button");

        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_click(
            gpui_kit::point(control.center().x, control.bottom() + px(4.)),
            gpui_kit::Modifiers::default(),
        );
        assert_eq!(rows.get(), 1, "a click beside it opens the row");
    }

    /// A click on the row runs `on_click`; one on the gutter or a reaction,
    /// or a drag across the body, does not (#670: click a message to open
    /// its thread).
    #[gpui_kit::test]
    fn a_click_on_the_row_opens_it_but_not_one_on_its_controls(cx: &mut TestAppContext) {
        use gpui_kit::{MouseButton, MouseDownEvent, MouseUpEvent};
        cx.update(super::super::theme::init);
        let clicks = Rc::new(std::cell::Cell::new(0));
        let probe = clicks.clone();
        let window = cx.add_window(move |_, _| RowClickProbe(probe));
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let row = cx.debug_bounds("row").expect("row drew");
        let body = gpui_kit::point(row.left() + px(300.), row.top() + px(20.));
        cx.simulate_click(body, gpui_kit::Modifiers::default());
        assert_eq!(clicks.get(), 1, "a click on the body opens the row");

        cx.simulate_click(
            gpui_kit::point(row.left() + px(30.), row.top() + px(20.)),
            gpui_kit::Modifiers::default(),
        );
        assert_eq!(clicks.get(), 1, "the gutter keeps its own click");

        cx.update(|window, cx| window.draw(cx).clear(cx));
        let chip = cx.update(|window, _| {
            use gpui_kit::test::TestQueryExt as _;
            let buttons = window.find_all_by_role(Role::Button);
            buttons.first().expect("the reaction chip drew").bounds()
        });
        cx.simulate_click(chip.center(), gpui_kit::Modifiers::default());
        assert_eq!(clicks.get(), 1, "a reaction keeps its own click");

        let far = gpui_kit::point(body.x + px(80.), body.y);
        cx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: body,
            modifiers: gpui_kit::Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        });
        cx.simulate_event(MouseUpEvent {
            button: MouseButton::Left,
            position: far,
            modifiers: gpui_kit::Modifiers::default(),
            click_count: 1,
        });
        assert_eq!(clicks.get(), 1, "a drag is a selection, not a click");
    }

    struct ActionsProbe(Rc<std::cell::Cell<usize>>);

    impl Render for ActionsProbe {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let builds = self.0.clone();
            div()
                .w(px(600.))
                .pt(px(40.))
                .flex()
                .flex_col()
                .children(["a", "b", "c"].map(|id| {
                    let builds = builds.clone();
                    let row =
                        Message::new(id)
                            .author("Arya")
                            .child("Hello")
                            .actions_with(move |_, _| {
                                builds.set(builds.get() + 1);
                                div()
                                    .size(px(20.))
                                    .debug_selector(move || format!("bar-{id}"))
                                    .into_any_element()
                            });
                    div().debug_selector(move || format!("row-{id}")).child(row)
                }))
        }
    }

    /// Only the hovered row builds and lays out its action bar, and the bar
    /// stays while the pointer moves onto it (#670 perf: rows that are not
    /// hovered cost nothing for their bar).
    #[gpui_kit::test]
    fn only_the_hovered_row_builds_its_action_bar(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let builds = Rc::new(std::cell::Cell::new(0));
        let window = cx.add_window({
            let builds = builds.clone();
            move |_, _| ActionsProbe(builds)
        });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(builds.get(), 0, "no row is hovered");
        assert!(cx.debug_bounds("bar-b").is_none());
        let row = cx.debug_bounds("row-b").expect("row drew");
        cx.simulate_mouse_move(row.center(), None, gpui_kit::Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let bar = cx
            .debug_bounds("bar-b")
            .expect("the hovered row shows its bar");
        assert!(cx.debug_bounds("bar-a").is_none() && cx.debug_bounds("bar-c").is_none());
        // Onto the bar, which floats over the row's top edge.
        cx.simulate_mouse_move(bar.center(), None, gpui_kit::Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("bar-b").is_some(),
            "the bar stays under the pointer"
        );
    }

    struct InsetProbe;

    impl Render for InsetProbe {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div().w(px(600.)).pt(px(40.)).flex().flex_col().children(
                [("a", false), ("b", true)].map(|(id, inset)| {
                    let row = Message::new(id)
                        .author("Arya")
                        .child("Hello")
                        .highlight(MessageHighlight::Selected)
                        .actions_inset(inset)
                        .actions(
                            div()
                                .size(px(20.))
                                .debug_selector(move || format!("bar-{id}")),
                        );
                    div().debug_selector(move || format!("row-{id}")).child(row)
                }),
            )
        }
    }

    /// The bar floats over the row above unless the row keeps it inset,
    /// as under a divider whose label it would cover.
    #[gpui_kit::test]
    fn an_inset_action_bar_stays_inside_its_row(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let window = cx.add_window(|_, _| InsetProbe);
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let mut top = |name: &'static str| cx.debug_bounds(name).expect(name).top();
        assert!(top("bar-a") < top("row-a"));
        assert!(top("bar-b") > top("row-b"));
    }

    struct PressOnBarProbe(Rc<std::cell::Cell<usize>>, Rc<std::cell::Cell<usize>>);

    impl Render for PressOnBarProbe {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let (opened, menu) = (self.0.clone(), self.1.clone());
            div().w(px(600.)).pt(px(40.)).child(
                div().debug_selector(|| "row".into()).child(
                    Message::new("a")
                        .author("Arya")
                        .child("Hello")
                        .on_click(move |_, _, _| opened.set(opened.get() + 1))
                        .actions_with(move |_, _| {
                            let menu = menu.clone();
                            div()
                                .debug_selector(|| "more".into())
                                .child(
                                    Button::new("more")
                                        .label("...")
                                        .on_click(move |_, _, _| menu.set(menu.get() + 1)),
                                )
                                .into_any_element()
                        }),
                ),
            )
        }
    }

    /// A press on a button of the action bar that moves a few pixels before
    /// it is let go stays a click on that button, and the bar stays shown
    /// throughout; the row does not open.
    #[gpui_kit::test]
    fn a_press_on_the_action_bar_that_moves_keeps_the_bar(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, MouseButton};
        cx.update(super::super::theme::init);
        let (opened, menu) = (
            Rc::new(std::cell::Cell::new(0)),
            Rc::new(std::cell::Cell::new(0)),
        );
        let window = cx.add_window({
            let (opened, menu) = (opened.clone(), menu.clone());
            move |_, _| PressOnBarProbe(opened, menu)
        });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let row = cx.debug_bounds("row").expect("row drew");
        cx.simulate_mouse_move(row.center(), None, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let more = cx
            .debug_bounds("more")
            .expect("the hovered row shows its bar");
        cx.simulate_mouse_move(more.center(), None, Modifiers::default());
        cx.simulate_mouse_down(more.center(), MouseButton::Left, Modifiers::default());
        for step in [1., 2., 3.] {
            let at = more.center() + gpui_kit::point(px(step), px(step / 2.));
            cx.simulate_mouse_move(at, Some(MouseButton::Left), Modifiers::default());
            cx.update(|window, cx| window.draw(cx).clear(cx));
            assert!(
                cx.debug_bounds("more").is_some(),
                "the bar hid {step}px into the press"
            );
        }
        let at = more.center() + gpui_kit::point(px(3.), px(1.5));
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(menu.get(), 1, "the button took its click");
        assert_eq!(opened.get(), 0, "the row opened");
        assert!(
            cx.debug_bounds("more").is_some(),
            "the bar hid after the click"
        );
    }

    struct AuthorHoverProbe;

    impl Render for AuthorHoverProbe {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(600.))
                .pt(px(40.))
                .flex()
                .flex_col()
                .children(["a", "b"].map(|id| {
                    let row = Message::new(id)
                        .author("Arya")
                        .timestamp("10:42")
                        .child("Hello")
                        .author_hover_with(move |_, _| {
                            div()
                                .w(px(80.))
                                .h(px(10.))
                                .debug_selector(move || format!("extra-{id}"))
                                .into_any_element()
                        });
                    div().debug_selector(move || format!("row-{id}")).child(row)
                }))
        }
    }

    /// The author's hover element shows only on the hovered row, and takes
    /// no room on the others.
    #[gpui_kit::test]
    fn author_hover_shows_only_on_the_hovered_row(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let window = cx.add_window(|_, _| AuthorHoverProbe);
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("extra-a").is_none() && cx.debug_bounds("extra-b").is_none());
        let row = cx.debug_bounds("row-b").expect("row drew");
        cx.simulate_mouse_move(row.center(), None, gpui_kit::Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("extra-b").is_some(),
            "the hovered row shows it"
        );
        assert!(cx.debug_bounds("extra-a").is_none());
    }

    struct ReactionsProbe;

    impl Render for ReactionsProbe {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(600.))
                .pt(px(40.))
                .flex()
                .flex_col()
                .children(["a", "b"].map(|id| {
                    let row = Message::new(id)
                        .author("Arya")
                        .child("Hello")
                        .reactions([Reaction::new("🎉", 2, false)])
                        .on_add_reaction(|_, _, _| {})
                        .actions_with(|_, _| div().size(px(20.)).into_any_element());
                    div().debug_selector(move || format!("row-{id}")).child(row)
                }))
        }
    }

    /// The add-reaction button joins the chips only on the hovered row, as
    /// in Mattermost (matty#796): other rows lay out their chips alone.
    #[gpui_kit::test]
    fn the_add_reaction_button_shows_on_hover(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let window = cx.add_window(|_, _| ReactionsProbe);
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("add-reaction").is_none(),
            "no row is hovered"
        );
        let row = cx.debug_bounds("row-b").expect("row drew");
        cx.simulate_mouse_move(row.center(), None, gpui_kit::Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let button = cx
            .debug_bounds("add-reaction")
            .expect("the hovered row shows the button");
        assert!(row.contains(&button.center()), "on the hovered row");
    }

    struct BareReactionsProbe;

    impl Render for BareReactionsProbe {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div().w(px(600.)).child(
                Message::new("bare")
                    .author("Arya")
                    .child("Hello")
                    .reactions([Reaction::new("🎉", 2, false)])
                    .on_add_reaction(|_, _, _| {}),
            )
        }
    }

    /// A row without a hover bar tracks no hover, so it keeps the button.
    #[gpui_kit::test]
    fn a_row_without_actions_keeps_the_add_reaction_button(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let window = cx.add_window(|_, _| BareReactionsProbe);
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("add-reaction").is_some());
    }

    type Clicked = Rc<std::cell::RefCell<Vec<Bounds<Pixels>>>>;

    struct AuthorProbe(Clicked, MessageDensity);

    impl Render for AuthorProbe {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.0.clone();
            div()
                .w(px(600.))
                .flex()
                .flex_col()
                .child(
                    Message::new("post")
                        .density(self.1)
                        .author("Arya")
                        .on_author_click(move |_, bounds, _, _| clicks.borrow_mut().push(bounds))
                        .timestamp("10:42")
                        .child("Hello"),
                )
                .child(
                    Message::new("custom")
                        .density(self.1)
                        .author("ignored")
                        .author_element(div().debug_selector(|| "custom-name".into()).child("Dev"))
                        .child("Hi"),
                )
        }
    }

    /// The name opens something with the pointer or the keyboard and reports
    /// its bounds, and `author_element` replaces it (karyalabs/gpuicn#123).
    #[gpui_kit::test]
    fn the_author_name_is_a_button_with_its_bounds(cx: &mut TestAppContext) {
        use gpui_kit::test::TestQueryExt as _;
        use gpui_kit::{KeyDownEvent, KeyUpEvent, Keystroke};
        cx.update(super::super::theme::init);
        for density in [MessageDensity::Standard, MessageDensity::Compact] {
            let clicks = Clicked::default();
            let probe = clicks.clone();
            let window = cx.add_window(move |window, _| {
                window.activate_window();
                AuthorProbe(probe, density)
            });
            let mut cx = VisualTestContext::from_window(window.into(), cx);
            cx.update(|window, cx| window.draw(cx).clear(cx));
            assert!(
                cx.debug_bounds("custom-name").is_some(),
                "the custom element drew"
            );

            let name = cx.update(|window, _| {
                let name = window.find_by_label("Arya");
                assert_eq!(name.role(), Some(Role::Link));
                name.bounds()
            });
            cx.simulate_click(name.center(), gpui_kit::Modifiers::default());
            assert_eq!(
                *clicks.borrow(),
                [name],
                "{density:?}: the click reports the name's bounds"
            );

            cx.simulate_keystrokes("tab");
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let keystroke = Keystroke::parse("enter").unwrap();
            cx.simulate_event(KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            });
            cx.simulate_event(KeyUpEvent { keystroke });
            assert_eq!(
                clicks.borrow().len(),
                2,
                "{density:?}: Enter on the focused name"
            );
        }
    }

    /// A row whose hover action bar can leave the screen, as a channel's
    /// messages do when another channel opens.
    struct MountableRow(Rc<std::cell::Cell<bool>>);

    impl Render for MountableRow {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(600.))
                .pt(px(40.))
                .flex()
                .flex_col()
                .when(self.0.get(), |list| {
                    list.child(
                        div().debug_selector(|| "row".into()).child(
                            Message::new("a")
                                .author("Arya")
                                .child("Hello")
                                .actions_with(|_, _| {
                                    div()
                                        .size(px(20.))
                                        .debug_selector(|| "bar".into())
                                        .into_any_element()
                                }),
                        ),
                    )
                })
                .child(div().h(px(200.)).debug_selector(|| "elsewhere".into()))
        }
    }

    /// A row's hover lives only while the row is drawn: a row hovered when it
    /// left the screen, with no pointer move to say the pointer left, comes
    /// back without its action bar.
    #[gpui_kit::test]
    fn a_row_that_leaves_while_hovered_comes_back_unhovered(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let shown = Rc::new(std::cell::Cell::new(true));
        let window = cx.add_window({
            let shown = shown.clone();
            move |_, _| MountableRow(shown)
        });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let row = cx.debug_bounds("row").expect("row drew");
        cx.simulate_mouse_move(row.center(), None, gpui_kit::Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("bar").is_some(), "the hovered row's bar");

        // Another channel opens from the keyboard; the pointer moves on over
        // what replaced the row.
        shown.set(false);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let elsewhere = cx.debug_bounds("elsewhere").expect("drew");
        cx.simulate_mouse_move(elsewhere.center(), None, gpui_kit::Modifiers::default());
        shown.set(true);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("bar").is_none(),
            "a row back on screen is not hovered"
        );
    }

    /// The same post in two lists, such as the channel and the thread pane.
    struct TwoLists(Rc<std::cell::Cell<usize>>, Rc<std::cell::Cell<usize>>);

    impl Render for TwoLists {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let list = |name: &'static str, clicks: Rc<std::cell::Cell<usize>>| {
                div().id(name).w(px(600.)).pt(px(40.)).child(
                    div().debug_selector(move || format!("row-{name}")).child(
                        Message::new("post")
                            .author("Arya")
                            .child("Hello")
                            .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
                    ),
                )
            };
            div()
                .flex()
                .flex_col()
                .child(list("channel", self.0.clone()))
                .child(list("thread", self.1.clone()))
        }
    }

    /// A row's press is its own: the same post id in another list neither
    /// takes nor cancels it.
    #[gpui_kit::test]
    fn the_same_post_in_two_lists_keeps_its_own_click(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let channel = Rc::new(std::cell::Cell::new(0));
        let thread = Rc::new(std::cell::Cell::new(0));
        let window = cx.add_window({
            let (channel, thread) = (channel.clone(), thread.clone());
            move |_, _| TwoLists(channel, thread)
        });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        for (name, expected) in [("row-thread", (0, 1)), ("row-channel", (1, 1))] {
            let row = cx.debug_bounds(name).expect("row drew");
            let body = gpui_kit::point(row.left() + px(300.), row.top() + px(20.));
            cx.simulate_click(body, gpui_kit::Modifiers::default());
            cx.update(|window, cx| window.draw(cx).clear(cx));
            assert_eq!((channel.get(), thread.get()), expected, "a click on {name}");
        }
    }
}
