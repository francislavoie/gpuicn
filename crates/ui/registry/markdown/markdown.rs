//! Nova-styled Markdown, rendered by GPUI Kit's selectable rich text view.
//!
//! Code blocks are syntax-highlighted when the application enables GPUI Kit's
//! `syntect` (or `tree-sitter`) feature; without it they render as plain
//! monospaced text with the same frame.
//!
//! Wrap the window's content in `selection_root` so a selection can span
//! several views, such as many messages in a transcript, and copy with
//! Cmd+C or Ctrl+C.
//!
//! Images never load over the network on their own: add `MarkdownImages` to
//! resolve each image URL through the application's media cache, and
//! `CustomEmoji` for `:emoji:` images sized to the text.

use std::{collections::HashMap, sync::Arc};

use gpui_kit::base::{SelectableText, TextSelection, TextSelectionLayer};
use gpui_kit::component::text::{
    InlineElement, InlineRenderContext, MarkdownExtensions, MarkdownNode, MarkdownParseContext,
    MarkdownPlugin, TextView, TextViewStyle, markdown_ast,
};
use gpui_kit::{
    App, ClipboardItem, ElementId, FontStyle, HighlightStyle, ImageSource, InteractiveElement as _,
    IntoElement, ObjectFit, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    StrikethroughStyle, StyleRefinement, Styled, StyledImage as _, StyledText, Window, div,
    prelude::FluentBuilder as _, px, relative, rems,
};

pub use gpui_kit::component::text::TextView as MarkdownView;

use gpui_icons::{LucideIcon, lucide};

use super::button::{Button, ButtonSize, ButtonVariant};
use super::embed::{ImagePlaceholder, placeholder_in_box};
use super::theme::{UiText, UiTheme, locale};
use super::tooltip::{AnchoredTooltip as _, text_tooltip};

/// Renders Markdown with Nova typography, code blocks, quotes and tables.
///
/// Every fenced code block shows its language and a copy button in its top
/// corner; the button copies the raw code, without the fences.
///
/// The result is GPUI Kit's `TextView`: chain `plugin`, `on_link_click`,
/// `selectable` or `max_lines` onto it. Keep `id` stable for the message.
pub fn markdown(
    id: impl Into<ElementId>,
    source: impl Into<SharedString>,
    cx: &App,
) -> MarkdownView {
    markdown_with(id, source, MarkdownBlocks::new(), cx)
}

/// [`markdown`], with the tables and headings drawn by `blocks`, whose
/// [`MarkdownBlocks::inline`] renders their text the way the application
/// renders the rest of the message: with its link handler and plugins.
pub fn markdown_with(
    id: impl Into<ElementId>,
    source: impl Into<SharedString>,
    blocks: MarkdownBlocks,
    cx: &App,
) -> MarkdownView {
    let theme = UiTheme::read(cx);
    let colors = theme.colors;
    let mut code_block = StyleRefinement::default()
        .px(theme.space(3.))
        .py(theme.space(2.5))
        .rounded(theme.radius.lg)
        .border_1()
        .border_color(colors.border)
        .bg(colors.muted.opacity(0.5))
        .font_family(theme.fonts.mono.clone())
        .text_size(theme.text(13.));
    // A named code theme brings its own surface, so its colors stay legible.
    if let Some((background, foreground)) = theme.code_theme.surface() {
        code_block = code_block.bg(background).text_color(foreground);
    }
    code_block.overflow.x = Some(gpui_kit::Overflow::Scroll);
    let mut table = StyleRefinement::default()
        .rounded(theme.radius.lg)
        .border_1()
        .border_color(colors.border);
    table.overflow.x = Some(gpui_kit::Overflow::Scroll);
    let style = TextViewStyle::default()
        .paragraph_gap(rems(0.5))
        .code_block(code_block)
        .table(table)
        .table_cell(
            StyleRefinement::default()
                .px(theme.space(2.))
                .py(theme.space(1.5)),
        )
        .inline_code(HighlightStyle {
            background_color: Some(colors.muted.into()),
            ..Default::default()
        });
    let view = TextView::markdown(id, source);
    // Set before the plugins, which add to the extensions.
    let view = if blocks.text_html {
        view.markdown_extensions(MarkdownExtensions::default().raw_html(false))
    } else {
        view
    };
    view.style(style)
        .plugin(blocks)
        .code_block_actions(|block, _, _| CodeBlockActions {
            lang: block
                .lang()
                .filter(|lang| !lang.is_empty())
                .map(|lang| language_name(&lang)),
            code: block.code(),
        })
        .inline_code_style(
            StyleRefinement::default()
                .font_family(theme.fonts.mono.clone())
                .rounded(theme.radius.sm)
                .px(px(3.)),
        )
        // Quoted text reads at full strength, as in Mattermost; the rule
        // marks it as a quote.
        .blockquote_style(
            StyleRefinement::default()
                .border_l_2()
                .border_color(colors.border)
                .pl(theme.space(3.))
                .text_color(colors.foreground),
        )
        .list_style(StyleRefinement::default().text_color(colors.muted_foreground))
        .selectable(true)
        .w_full()
        .font_family(theme.fonts.body.clone())
        .text_size(theme.text(14.))
        .line_height(relative(1.45))
        .text_color(colors.foreground)
}

/// A fence's language as Mattermost labels it, such as "LaTeX" for
/// `latex` and "JavaScript" for `js`; an unknown one as written.
fn language_name(lang: &str) -> SharedString {
    let name = match lang.to_ascii_lowercase().as_str() {
        "actionscript" | "as" => "ActionScript",
        "applescript" | "osascript" => "AppleScript",
        "bash" | "sh" | "shell" | "zsh" => "Bash",
        "c" | "h" => "C",
        "clojure" | "clj" => "Clojure",
        "coffeescript" | "coffee" => "CoffeeScript",
        "cpp" | "c++" | "cc" | "cxx" | "hpp" => "C++",
        "cs" | "csharp" | "c#" => "C#",
        "css" => "CSS",
        "dart" => "Dart",
        "diff" | "patch" => "Diff",
        "dockerfile" | "docker" => "Dockerfile",
        "elixir" | "ex" | "exs" => "Elixir",
        "erlang" | "erl" => "Erlang",
        "fsharp" | "fs" | "f#" => "F#",
        "go" | "golang" => "Go",
        "graphql" | "gql" => "GraphQL",
        "groovy" => "Groovy",
        "haskell" | "hs" => "Haskell",
        "html" | "xhtml" => "HTML",
        "ini" => "INI",
        "java" => "Java",
        "javascript" | "js" | "jsx" | "mjs" => "JavaScript",
        "json" => "JSON",
        "julia" | "jl" => "Julia",
        "kotlin" | "kt" => "Kotlin",
        "latex" => "LaTeX",
        "less" => "Less",
        "lisp" => "Lisp",
        "lua" => "Lua",
        "makefile" | "make" | "mk" => "Makefile",
        "markdown" | "md" => "Markdown",
        "matlab" => "MATLAB",
        "nix" => "Nix",
        "objectivec" | "objc" | "obj-c" | "m" => "Objective-C",
        "ocaml" | "ml" => "OCaml",
        "perl" | "pl" => "Perl",
        "php" => "PHP",
        "powershell" | "ps1" | "pwsh" => "PowerShell",
        "python" | "py" => "Python",
        "r" => "R",
        "ruby" | "rb" => "Ruby",
        "rust" | "rs" => "Rust",
        "scala" => "Scala",
        "scss" => "SCSS",
        "sql" => "SQL",
        "swift" => "Swift",
        "tex" => "TeX",
        "toml" => "TOML",
        "typescript" | "ts" | "tsx" => "TypeScript",
        "vbnet" | "vb" => "VB.NET",
        "xml" => "XML",
        "yaml" | "yml" => "YAML",
        _ => return SharedString::from(lang.to_string()),
    };
    SharedString::from(name)
}

/// How long a copy button shows "Copied" after a click.
const COPIED_FOR: std::time::Duration = std::time::Duration::from_millis(1500);

/// The language and copy button in a code block's corner.
#[derive(gpui_kit::IntoElement)]
struct CodeBlockActions {
    lang: Option<SharedString>,
    code: SharedString,
}

/// Whether the copy button just copied, and the task that resets it.
#[derive(Default)]
struct CopyState {
    copied: bool,
    reset: Option<gpui_kit::Task<()>>,
}

impl gpui_kit::RenderOnce for CodeBlockActions {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        // Scoped by the code block's own element id.
        let state = window.use_keyed_state("copy-state", cx, |_, _| CopyState::default());
        let copied = state.read(cx).copied;
        let label = locale::text(
            cx,
            if copied {
                UiText::Copied
            } else {
                UiText::CopyCode
            },
        );
        let code = self.code;
        div()
            .flex()
            .items_center()
            .gap(theme.space(1.))
            .children(self.lang.map(|lang| {
                div()
                    .pl(theme.space(1.5))
                    .text_size(theme.text(12.))
                    .text_color(theme.colors.muted_foreground)
                    .child(lang)
            }))
            .child(
                Button::new("copy")
                    .size(ButtonSize::IconXs)
                    .variant(ButtonVariant::Ghost)
                    .aria_label(label)
                    .child(
                        lucide(if copied {
                            LucideIcon::Check
                        } else {
                            LucideIcon::Copy
                        })
                        .size(theme.space(3.5))
                        .text_color(theme.colors.muted_foreground),
                    )
                    .on_click(move |_, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(code.to_string()));
                        state.update(cx, |state, cx| {
                            state.copied = true;
                            state.reset = Some(cx.spawn_in(window, async move |this, cx| {
                                cx.background_executor().timer(COPIED_FOR).await;
                                _ = this.update(cx, |state, cx| {
                                    state.copied = false;
                                    cx.notify();
                                });
                            }));
                            cx.notify();
                        });
                    }),
            )
    }
}

type EntityClick = Arc<dyn Fn(&SharedString, &mut Window, &mut App) + Send + Sync + 'static>;
type EntityHighlight = Arc<dyn Fn(&str) -> bool + Send + Sync + 'static>;

/// Renders links with a custom URL scheme as Nova entity links, for mentions
/// such as `[@arya](mention:arya)` or channels such as `[~town-square](channel:town-square)`.
///
/// The application rewrites its own syntax (`@arya`, `~town-square`) into these
/// links before rendering, so entity rules stay application-owned.
pub struct EntityLinks {
    scheme: SharedString,
    on_click: Option<EntityClick>,
    highlight: Option<EntityHighlight>,
    fill: Option<(gpui_kit::Rgba, gpui_kit::Rgba)>,
}

/// The target and label of one entity chip.
#[derive(Clone, Debug)]
struct Entity {
    target: SharedString,
    label: SharedString,
}

impl EntityLinks {
    /// Matches links whose URL starts with `scheme:`, such as `"mention"`.
    pub fn new(scheme: impl Into<SharedString>) -> Self {
        Self {
            scheme: scheme.into(),
            on_click: None,
            highlight: None,
            fill: None,
        }
    }

    /// Runs with the link target (the part after `scheme:`) when a chip is clicked.
    pub fn on_click(
        mut self,
        handler: impl Fn(&SharedString, &mut Window, &mut App) + Send + Sync + 'static,
    ) -> Self {
        self.on_click = Some(Arc::new(handler));
        self
    }

    /// Fills chips whose target matches, for example mentions of the reader.
    pub fn highlight(mut self, matches: impl Fn(&str) -> bool + Send + Sync + 'static) -> Self {
        self.highlight = Some(Arc::new(matches));
        self
    }

    /// Fills highlighted chips with `fill` and draws their text in `text`,
    /// instead of the mention colors, for highlights that are not mentions,
    /// such as search hits.
    pub fn highlight_colors(
        mut self,
        fill: impl Into<gpui_kit::Rgba>,
        text: impl Into<gpui_kit::Rgba>,
    ) -> Self {
        self.fill = Some((fill.into(), text.into()));
        self
    }
}

impl MarkdownPlugin for EntityLinks {
    fn name(&self) -> &str {
        &self.scheme
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        _cx: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::Link(link) = node else {
            return None;
        };
        let target = link
            .url
            .strip_prefix(self.scheme.as_ref())?
            .strip_prefix(':')?;
        let label: String = link
            .children
            .iter()
            .map(|child| child.to_string())
            .collect();
        let entity = Entity {
            target: target.to_string().into(),
            label: label.clone().into(),
        };
        Some(
            MarkdownNode::new(self.scheme.clone(), entity)
                .text(label.clone())
                .accessibility_label(label),
        )
    }

    fn render(&self, node: &MarkdownNode, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(entity) = node.data::<Entity>().cloned() else {
            return div().child(node.as_text().to_string()).into_any_element();
        };
        let theme = UiTheme::read(cx);
        let colors = theme.colors;
        let strong = self
            .highlight
            .as_ref()
            .is_some_and(|matches| matches(&entity.target));
        let (fill, strong_text) = self.fill.unwrap_or((
            colors.mention_highlight(),
            colors.mention_highlight_foreground(),
        ));
        let on_click = self.on_click.clone();
        let target = entity.target.clone();
        div()
            .id(ElementId::Name(
                format!("{}:{}", self.scheme, entity.target).into(),
            ))
            // Like Mattermost: other entities read as links, and only the
            // ones that match (the reader's own mentions) get a filled chip.
            .when(strong, |chip| {
                chip.px(px(2.)).rounded(theme.radius.sm).bg(fill)
            })
            .text_color(if strong { strong_text } else { colors.link() })
            .when_some(on_click, move |chip, handler| {
                chip.cursor_pointer()
                    .hover(|style| style.underline())
                    .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                        super::theme::primitives::press::claim_now(cx)
                    })
                    .on_click(move |_, window, cx| handler(&target, window, cx))
            })
            .child(entity.label)
            .into_any_element()
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        _context: &InlineRenderContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        Some(InlineElement::new(self.render(node, window, cx)))
    }
}

type ImageResolver =
    Arc<dyn Fn(&str, &mut Window, &mut App) -> Option<ImageSource> + Send + Sync + 'static>;
type ImageClick = Arc<dyn Fn(&SharedString, &mut Window, &mut App) + Send + Sync + 'static>;

/// One image the application resolves: its key and the text that stands in for it.
#[derive(Clone, Debug)]
struct ResolvedImage {
    key: SharedString,
    alt: SharedString,
    /// `![alt](url "title")`'s title, shown on hover.
    title: Option<SharedString>,
}

/// Renders `![:tada:](emoji:tada)` images at the height of the surrounding
/// text, from images the application supplies.
///
/// The application rewrites its emoji syntax (`:tada:`) into these images
/// before rendering. Selection and copy keep the alt text, and an emoji the
/// resolver does not know renders as that text, so `![🎉](emoji:tada)` draws
/// a font emoji in its place.
pub struct CustomEmoji {
    scheme: SharedString,
    resolve: ImageResolver,
    tooltips: bool,
}

impl CustomEmoji {
    /// Matches images whose URL starts with `scheme:`, such as `"emoji"`, and
    /// resolves the name after it, usually from a decoded-image cache.
    pub fn new(
        scheme: impl Into<SharedString>,
        resolve: impl Fn(&str, &mut Window, &mut App) -> Option<ImageSource> + Send + Sync + 'static,
    ) -> Self {
        Self {
            scheme: scheme.into(),
            resolve: Arc::new(resolve),
            tooltips: false,
        }
    }

    /// Names each emoji on hover, as a chat client does: the emoji large over
    /// its `:name:`, in the same tooltip as a reaction chip's
    /// ([`super::message::emoji_tooltip`]). An emoji drawn as its alt text,
    /// such as `![🎉](emoji:tada)`, is named too, and drawn at the size of
    /// the text around it. Off by default.
    pub fn tooltips(mut self, value: bool) -> Self {
        self.tooltips = value;
        self
    }
}

impl MarkdownPlugin for CustomEmoji {
    fn name(&self) -> &str {
        &self.scheme
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        _cx: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::Image(image) = node else {
            return None;
        };
        let name = image
            .url
            .strip_prefix(self.scheme.as_ref())?
            .strip_prefix(':')?;
        let alt: SharedString = if image.alt.is_empty() {
            format!(":{name}:").into()
        } else {
            image.alt.clone().into()
        };
        Some(
            MarkdownNode::new(
                self.scheme.clone(),
                ResolvedImage {
                    key: name.to_string().into(),
                    alt: alt.clone(),
                    title: None,
                },
            )
            .text(alt.clone())
            .accessibility_label(alt),
        )
    }

    fn render(&self, node: &MarkdownNode, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let text_size = UiTheme::read(cx).text(14.);
        emoji_element(self, node, text_size, window, cx)
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        context: &InlineRenderContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        let element = emoji_element(self, node, context.font_size(), window, cx);
        // Sit the image on the baseline, with the descent below it like text.
        Some(InlineElement::new(element).with_baseline(context.font_size() * 1.05))
    }
}

/// The emoji in text of `text_size`: an image a little taller than the
/// text, or its alt text.
fn emoji_element(
    plugin: &CustomEmoji,
    node: &MarkdownNode,
    text_size: gpui_kit::Pixels,
    window: &mut Window,
    cx: &mut App,
) -> gpui_kit::AnyElement {
    let Some(emoji) = node.data::<ResolvedImage>().cloned() else {
        return div().child(node.as_text().to_string()).into_any_element();
    };
    let image = (plugin.resolve)(&emoji.key, window, cx);
    if !plugin.tooltips {
        return match image {
            Some(source) => super::theme::primitives::image(source)
                .size(text_size * 1.25)
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => div().child(emoji.alt).into_any_element(),
        };
    }
    let element = match image.clone() {
        Some(source) => super::theme::primitives::image(source)
            .size(text_size * 1.25)
            .object_fit(ObjectFit::Contain)
            .into_any_element(),
        None => div()
            .text_size(text_size)
            .child(emoji.alt.clone())
            .into_any_element(),
    };
    // Keyed by where it is in the source: the same emoji may come twice.
    let at = node.source_range().map_or(0, |range| range.start);
    let key = emoji.key;
    let selector = format!("markdown-emoji-{key}");
    div()
        .id(ElementId::Name(
            format!("{}:{key}:{at}", plugin.scheme).into(),
        ))
        .debug_selector(move || selector)
        .child(element)
        .anchored_tooltip(move |_, cx| {
            super::message::emoji_tooltip(
                emoji.alt.clone(),
                image.clone(),
                format!(":{key}:").into(),
                None,
                cx,
            )
        })
        .into_any_element()
}

type PlaceholderFor =
    Arc<dyn Fn(&str, &mut Window, &mut App) -> Option<ImagePlaceholder> + Send + Sync>;

/// The widest an inline Markdown image shows.
pub const MARKDOWN_IMAGE_MAX_WIDTH: f32 = 360.;
/// The tallest an inline Markdown image shows, and the height of one whose
/// size is unknown.
pub const MARKDOWN_IMAGE_MAX_HEIGHT: f32 = 200.;

/// The box an inline image of `width` by `height` pixels takes: its own size,
/// scaled down to fit 360 by 200 with its aspect ratio kept.
pub fn markdown_image_box(width: u32, height: u32) -> (f32, f32) {
    markdown_image_box_within(
        width,
        height,
        (MARKDOWN_IMAGE_MAX_WIDTH, MARKDOWN_IMAGE_MAX_HEIGHT),
    )
}

/// The box an inline image of `width` by `height` pixels takes inside
/// `largest` (width, height): its own size, scaled down to fit with its
/// aspect ratio kept.
pub fn markdown_image_box_within(width: u32, height: u32, largest: (f32, f32)) -> (f32, f32) {
    let (width, height) = (width.max(1) as f32, height.max(1) as f32);
    let scale = (largest.0 / width).min(largest.1 / height).min(1.);
    ((width * scale).round(), (height * scale).round())
}

/// Resolves every Markdown image through the application, so nothing is
/// fetched by the view itself.
///
/// The resolver gets the image URL and returns a source, such as a decoded
/// image from the application's media cache. An image it cannot supply yet
/// renders as the `placeholder` the application returns for it, such as a
/// click-to-load [`ImagePlaceholder`], or else as its alt text in a muted
/// frame. Images with a size from [`MarkdownImages::image_size`] take their
/// own box, scaled to fit 360 by 200 (or [`MarkdownImages::max_size`]);
/// others show 200px tall, at most 360px wide. Add `CustomEmoji` first so its images are not taken as ordinary
/// images.
pub struct MarkdownImages {
    resolve: ImageResolver,
    on_click: Option<ImageClick>,
    placeholder: Option<PlaceholderFor>,
    sizes: HashMap<SharedString, (u32, u32)>,
    largest: (f32, f32),
}

impl MarkdownImages {
    /// Resolves image URLs through `resolve`.
    pub fn new(
        resolve: impl Fn(&str, &mut Window, &mut App) -> Option<ImageSource> + Send + Sync + 'static,
    ) -> Self {
        Self {
            resolve: Arc::new(resolve),
            on_click: None,
            placeholder: None,
            sizes: HashMap::new(),
            largest: (MARKDOWN_IMAGE_MAX_WIDTH, MARKDOWN_IMAGE_MAX_HEIGHT),
        }
    }

    /// The largest box an image of known size shows in, 360 by 200 unless
    /// set. Mattermost shows inline images up to 500px tall, for example.
    /// An inline image is measured once at its box, not against the column,
    /// so keep the width within the narrowest column it shows in.
    pub fn max_size(mut self, width: f32, height: f32) -> Self {
        self.largest = (width.max(1.), height.max(1.));
        self
    }

    /// Runs with the image URL when an image is clicked, for opening a lightbox.
    pub fn on_click(
        mut self,
        handler: impl Fn(&SharedString, &mut Window, &mut App) + Send + Sync + 'static,
    ) -> Self {
        self.on_click = Some(Arc::new(handler));
        self
    }

    /// Shows a placeholder for an image the resolver cannot supply yet, such
    /// as `ImagePlaceholder::new(host, load)` when remote images load on
    /// request. Return `None` to show the alt text instead. The placeholder
    /// takes the image's box from [`MarkdownImages::image_size`].
    pub fn placeholder(
        mut self,
        placeholder: impl Fn(&str, &mut Window, &mut App) -> Option<ImagePlaceholder>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.placeholder = Some(Arc::new(placeholder));
        self
    }

    /// Gives an image URL's pixel size, such as from Mattermost's
    /// `metadata.images`, so the image and its placeholder reserve the right
    /// box before it loads.
    pub fn image_size(mut self, url: impl Into<SharedString>, width: u32, height: u32) -> Self {
        self.sizes.insert(url.into(), (width, height));
        self
    }

    /// Gives several image sizes; see [`MarkdownImages::image_size`].
    pub fn image_sizes(
        mut self,
        sizes: impl IntoIterator<Item = (impl Into<SharedString>, u32, u32)>,
    ) -> Self {
        for (url, width, height) in sizes {
            self.sizes.insert(url.into(), (width, height));
        }
        self
    }
}

impl MarkdownPlugin for MarkdownImages {
    fn name(&self) -> &str {
        "image"
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        _cx: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::Image(image) = node else {
            return None;
        };
        let alt: SharedString = if image.alt.is_empty() {
            "Image".into()
        } else {
            image.alt.clone().into()
        };
        Some(
            MarkdownNode::new(
                "image",
                ResolvedImage {
                    key: image.url.clone().into(),
                    alt: alt.clone(),
                    title: image
                        .title
                        .clone()
                        .filter(|title| !title.is_empty())
                        .map(Into::into),
                },
            )
            .text(alt.clone())
            .accessibility_label(alt),
        )
    }

    fn render(&self, node: &MarkdownNode, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(image) = node.data::<ResolvedImage>().cloned() else {
            return div().child(node.as_text().to_string()).into_any_element();
        };
        let theme = UiTheme::read(cx).clone();
        let colors = theme.colors;
        let source = (self.resolve)(&image.key, window, cx);
        let known = self.sizes.get(&image.key).copied();
        let id = ElementId::Name(format!("image:{}", image.key).into());
        if source.is_none()
            && let Some(placeholder) = self
                .placeholder
                .as_ref()
                .and_then(|placeholder| placeholder(&image.key, window, cx))
        {
            // 16:9 at the usual height when nothing gives the size.
            let (width, height) = known
                .or(placeholder.known_size())
                .map(|(w, h)| markdown_image_box_within(w, h, self.largest))
                .unwrap_or((356., MARKDOWN_IMAGE_MAX_HEIGHT));
            return div()
                .my(theme.space(1.))
                .child(placeholder_in_box(
                    (id, "placeholder"),
                    placeholder,
                    px(width),
                    px(height),
                    window,
                    cx,
                ))
                .into_any_element();
        }
        let on_click = self.on_click.clone();
        let key = image.key.clone();
        div()
            .id(id)
            .when_some(image.title.clone(), |frame, title| {
                frame.anchored_tooltip(move |_, cx| text_tooltip(title.clone(), cx))
            })
            .my(theme.space(1.))
            .rounded(theme.radius.lg)
            .overflow_hidden()
            .border_1()
            .border_color(colors.border)
            .when_some(on_click, move |frame, handler| {
                frame
                    .cursor_pointer()
                    .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                        super::theme::primitives::press::claim_now(cx)
                    })
                    .on_click(move |_, window, cx| handler(&key, window, cx))
            })
            .map(|frame| match (source, known) {
                (Some(source), Some((width, height))) => {
                    let (width, height) = markdown_image_box_within(width, height, self.largest);
                    // The height follows the width through a padding
                    // fraction, which resolves against the width: an `img`
                    // with an auto height takes its natural height instead.
                    frame
                        .relative()
                        .w(px(width))
                        .max_w_full()
                        .child(div().w_full().pb(relative(height / width)))
                        .child(
                            super::theme::primitives::image(source)
                                .debug_selector(|| "markdown-image".into())
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full()
                                .rounded(theme.radius.lg - px(1.))
                                .object_fit(ObjectFit::Contain),
                        )
                }
                (Some(source), None) => frame.child(
                    super::theme::primitives::image(source)
                        .debug_selector(|| "markdown-image".into())
                        .h(px(MARKDOWN_IMAGE_MAX_HEIGHT))
                        .max_w(px(MARKDOWN_IMAGE_MAX_WIDTH))
                        .rounded(theme.radius.lg - px(1.))
                        .object_fit(ObjectFit::Contain),
                ),
                (None, _) => frame
                    .px(theme.space(3.))
                    .py(theme.space(2.))
                    .bg(colors.muted)
                    .text_size(theme.text(13.))
                    .text_color(colors.muted_foreground)
                    .child(image.alt),
            })
            .into_any_element()
    }
}

type InlineView = Arc<
    dyn Fn(ElementId, SharedString, &mut Window, &mut App) -> MarkdownView + Send + Sync + 'static,
>;

/// Draws Markdown tables and headings as Mattermost does: a table as wide as
/// its content, with a bold header and a rule between every cell, and
/// headings with a modest gap above them.
///
/// [`markdown`] adds it with plain text views for the cells and headings;
/// pass one to [`markdown_with`] with [`MarkdownBlocks::inline`] so their
/// links, mentions and emoji behave like the rest of the message.
#[derive(Clone, Default)]
pub struct MarkdownBlocks {
    inline: Option<InlineView>,
    /// `false` shows raw HTML as the text it is written as.
    text_html: bool,
}

#[derive(Clone, Debug)]
struct TableWidthCache {
    key: (u32, u32, SharedString, SharedString),
    widths: Vec<f32>,
}

/// A parsed table: each row's cells, the first row the header.
#[derive(Clone, Debug)]
struct TableBlock {
    align: Vec<markdown_ast::AlignKind>,
    rows: Vec<Vec<InlineSource>>,
    cached_widths: Arc<std::sync::Mutex<Option<TableWidthCache>>>,
}

/// A parsed heading.
#[derive(Clone, Debug)]
struct HeadingBlock {
    level: u8,
    content: InlineSource,
}

/// Inline Markdown and the runs it measures as.
#[derive(Clone, Debug, Default)]
struct InlineSource {
    source: SharedString,
    runs: Vec<(String, Run)>,
    simple: Option<SimpleInline>,
}

const SIMPLE_BOLD: u8 = 1;
const SIMPLE_ITALIC: u8 = 2;
const SIMPLE_STRIKE: u8 = 4;

#[derive(Clone, Debug)]
struct SimpleInline {
    text: SharedString,
    highlights: Vec<(std::ops::Range<usize>, u8)>,
}

impl SimpleInline {
    fn render(&self) -> gpui_kit::AnyElement {
        if self.highlights.is_empty() {
            return self.text.clone().into_any_element();
        }
        let highlights = self.highlights.iter().map(|(range, flags)| {
            let mut style = HighlightStyle::default();
            if flags & SIMPLE_BOLD != 0 {
                style.font_weight = Some(gpui_kit::FontWeight::BOLD);
            }
            if flags & SIMPLE_ITALIC != 0 {
                style.font_style = Some(FontStyle::Italic);
            }
            if flags & SIMPLE_STRIKE != 0 {
                style.strikethrough = Some(StrikethroughStyle {
                    thickness: px(1.),
                    ..Default::default()
                });
            }
            (range.clone(), style)
        });
        StyledText::new(self.text.clone())
            .with_highlights(highlights)
            .into_any_element()
    }
}

/// How a run of text is drawn, for measuring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Run {
    Text,
    Strong,
    Code,
    Emoji,
}

impl MarkdownBlocks {
    /// Tables and headings with gpuicn's plain Markdown view for their text.
    pub fn new() -> Self {
        Self::default()
    }

    /// Renders the text of a table cell or heading: `source` is inline
    /// Markdown, already escaped so that it parses as one paragraph. Return
    /// the application's Markdown view for it, such as [`markdown_with`] with
    /// its plugins and link handler; keep `id`. When set, it renders every
    /// non-empty cell and heading. Without it, gpuicn draws a cell or heading
    /// that holds only plain, bold, italic or struck-through text as styled
    /// text directly, without a nested Markdown view.
    pub fn inline(
        mut self,
        view: impl Fn(ElementId, SharedString, &mut Window, &mut App) -> MarkdownView
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.inline = Some(Arc::new(view));
        self
    }

    /// Shows raw HTML in the Markdown, such as `<b>`, as the text it is
    /// written as instead of rendering it, as Mattermost shows a message.
    /// Applies to the table cells and headings too.
    pub fn html_as_text(mut self) -> Self {
        self.text_html = true;
        self
    }

    /// The plain styled text for `content` when it has only text, bold,
    /// italic and strikethrough, and the app set no [`Self::inline`]
    /// renderer, which then draws every cell and heading itself.
    fn simple<'a>(&self, content: &'a InlineSource) -> Option<&'a SimpleInline> {
        content.simple.as_ref().filter(|_| self.inline.is_none())
    }

    fn inline_view(
        &self,
        id: ElementId,
        source: &SharedString,
        window: &mut Window,
        cx: &mut App,
    ) -> MarkdownView {
        let view = match &self.inline {
            Some(view) => view(id, source.clone(), window, cx),
            None => {
                let blocks = MarkdownBlocks {
                    inline: None,
                    text_html: self.text_html,
                };
                markdown_with(id, source.clone(), blocks, cx)
            }
        };
        // The block is selected and copied as a whole; its text still shows
        // the text cursor, and its links the pointing hand.
        view.selectable(false).cursor_text()
    }

    fn render_table(
        &self,
        node: &MarkdownNode,
        table: &TableBlock,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui_kit::AnyElement {
        let theme = UiTheme::read(cx).clone();
        let colors = theme.colors;
        let font_size = theme.text(14.);
        let pad_x = theme.space(3.);
        let pad_y = theme.space(1.5);
        let columns = table.rows.iter().map(Vec::len).max().unwrap_or(0);
        let cache_key = (
            f32::from(font_size).to_bits(),
            f32::from(pad_x).to_bits(),
            theme.fonts.body.clone(),
            theme.fonts.mono.clone(),
        );
        let cached = table.cached_widths.lock().ok().and_then(|guard| {
            guard
                .as_ref()
                .filter(|entry| entry.key == cache_key)
                .map(|entry| entry.widths.clone())
        });
        let widths = match cached {
            Some(widths) => widths,
            None => {
                let mut widths = vec![0f32; columns];
                for (row_ix, row) in table.rows.iter().enumerate() {
                    for (ix, cell) in row.iter().enumerate() {
                        let width = measure(&cell.runs, row_ix == 0, font_size, &theme, window);
                        widths[ix] = widths[ix].max(width);
                    }
                }
                // Room for the padding, the rule after the cell and rounding.
                let widths: Vec<f32> = widths
                    .into_iter()
                    .map(|width| (width + f32::from(pad_x) * 2. + 3.).ceil())
                    .collect();
                if let Ok(mut guard) = table.cached_widths.lock() {
                    *guard = Some(TableWidthCache {
                        key: cache_key,
                        widths: widths.clone(),
                    });
                }
                widths
            }
        };
        let total: f32 = widths.iter().sum::<f32>() + 2.;
        let start = node.source_range().map_or(0, |range| range.start);
        let row_count = table.rows.len();
        let rows = table.rows.iter().enumerate().map(|(row_ix, row)| {
            let header = row_ix == 0;
            div()
                .flex()
                .w_full()
                .when(row_ix + 1 < row_count, |row| {
                    row.border_b_1().border_color(colors.border)
                })
                .when(header, |row| {
                    row.bg(colors.muted.opacity(0.5))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                })
                .children((0..columns).map(|ix| {
                    let width = widths[ix];
                    let cell = div()
                        .flex_basis(px(width))
                        .flex_grow(1.)
                        .flex_shrink(1.)
                        .min_w(px(width.min(64.)))
                        .px(pad_x)
                        .py(pad_y)
                        .overflow_hidden()
                        .when(ix + 1 < columns, |cell| {
                            cell.border_r_1().border_color(colors.border)
                        })
                        .map(|cell| match table.align.get(ix) {
                            Some(markdown_ast::AlignKind::Center) => cell.text_center(),
                            Some(markdown_ast::AlignKind::Right) => cell.text_right(),
                            _ => cell,
                        });
                    match row.get(ix).filter(|content| {
                        !content.source.is_empty()
                            && self
                                .simple(content)
                                .is_none_or(|simple| !simple.text.is_empty())
                    }) {
                        Some(content) => match self.simple(content) {
                            Some(simple) => cell.child(simple.render()),
                            None => cell.child(
                                self.inline_view(
                                    ElementId::Name(
                                        format!("md-cell-{start}-{row_ix}-{ix}").into(),
                                    ),
                                    &content.source,
                                    window,
                                    cx,
                                )
                                .when(header, |view| {
                                    view.font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                }),
                            ),
                        },
                        None => cell,
                    }
                }))
                .into_any_element()
        });
        let rows: Vec<_> = rows.collect();
        div()
            .debug_selector(|| "markdown-table".into())
            .w(px(total))
            .max_w_full()
            .overflow_hidden()
            .rounded(theme.radius.lg)
            .border_1()
            .border_color(colors.border)
            .bg(colors.background)
            .font_family(theme.fonts.body.clone())
            .text_size(font_size)
            .line_height(relative(1.45))
            .text_color(colors.foreground)
            .children(rows)
            .into_any_element()
    }

    fn render_heading(
        &self,
        node: &MarkdownNode,
        heading: &HeadingBlock,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui_kit::AnyElement {
        let theme = UiTheme::read(cx).clone();
        let (scale, line_height) = match heading.level {
            1 => (1.6, 1.25),
            2 => (1.36, 1.3),
            3 => (1.18, 1.35),
            4 => (1.07, 1.35),
            5 => (1., 1.35),
            _ => (0.93, 1.35),
        };
        let size = theme.text(14.) * scale;
        let start = node.source_range().map_or(0, |range| range.start);
        div()
            .pt(size * 0.35)
            .font_family(theme.fonts.body.clone())
            .text_size(size)
            .line_height(relative(line_height))
            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
            .when(heading.level >= 6, |el| {
                el.text_color(theme.colors.muted_foreground)
            })
            .child(match self.simple(&heading.content) {
                Some(simple) => simple.render(),
                None => self
                    .inline_view(
                        ElementId::Name(format!("md-heading-{start}").into()),
                        &heading.content.source,
                        window,
                        cx,
                    )
                    .text_size(size)
                    .line_height(relative(line_height))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .when(heading.level >= 6, |view| {
                        view.text_color(theme.colors.muted_foreground)
                    })
                    .into_any_element(),
            })
            .into_any_element()
    }
}

impl MarkdownPlugin for MarkdownBlocks {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        "gpuicn-blocks"
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        cx: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        match node {
            markdown_ast::Node::Table(table) => {
                let rows: Vec<Vec<InlineSource>> = table
                    .children
                    .iter()
                    .filter_map(|row| match row {
                        markdown_ast::Node::TableRow(row) => Some(
                            row.children
                                .iter()
                                .map(|cell| {
                                    inline_source(cell.children().map_or(&[][..], |c| c), cx)
                                })
                                .collect(),
                        ),
                        _ => None,
                    })
                    .collect();
                let text = rows
                    .iter()
                    .map(|row| {
                        row.iter()
                            .map(|cell| plain(&cell.runs))
                            .collect::<Vec<_>>()
                            .join("\t")
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let markdown = cx.node_source(node).unwrap_or_default().to_string();
                Some(
                    MarkdownNode::new(
                        "gpuicn-blocks",
                        Block::Table(TableBlock {
                            align: table.align.clone(),
                            rows,
                            cached_widths: Arc::new(std::sync::Mutex::new(None)),
                        }),
                    )
                    .text(text)
                    .markdown(markdown),
                )
            }
            markdown_ast::Node::Heading(heading) => {
                let content = inline_source(&heading.children, cx);
                let text = plain(&content.runs);
                let markdown = cx.node_source(node).unwrap_or_default().to_string();
                Some(
                    MarkdownNode::new(
                        "gpuicn-blocks",
                        Block::Heading(HeadingBlock {
                            level: heading.depth,
                            content,
                        }),
                    )
                    .text(text)
                    .markdown(markdown),
                )
            }
            // A chat message's section break: a hairline with a little room,
            // not the document rule's two blank lines around it.
            markdown_ast::Node::ThematicBreak(_) => {
                let markdown = cx.node_source(node).unwrap_or("---").to_string();
                Some(MarkdownNode::new("gpuicn-blocks", Block::Rule).markdown(markdown))
            }
            _ => None,
        }
    }

    fn render(&self, node: &MarkdownNode, window: &mut Window, cx: &mut App) -> impl IntoElement {
        match node.data::<Block>() {
            Some(Block::Table(table)) => self.render_table(node, table, window, cx),
            Some(Block::Heading(heading)) => self.render_heading(node, heading, window, cx),
            Some(Block::Rule) => {
                let theme = UiTheme::read(cx);
                div()
                    .w_full()
                    .py(theme.space(1.))
                    .child(div().h(px(1.)).bg(theme.colors.border))
                    .into_any_element()
            }
            None => div().child(node.as_text().to_string()).into_any_element(),
        }
    }
}

/// What [`MarkdownBlocks`] parsed.
#[derive(Clone, Debug)]
enum Block {
    Table(TableBlock),
    Heading(HeadingBlock),
    Rule,
}

fn collect_simple_inline(
    children: &[markdown_ast::Node],
    flags: u8,
    text: &mut String,
    highlights: &mut Vec<(std::ops::Range<usize>, u8)>,
) -> bool {
    use markdown_ast::Node;
    for child in children {
        match child {
            Node::Text(node) => {
                let start = text.len();
                // A soft line break, as in a multi-line setext heading, is a
                // space, as the Markdown view draws it; only `Break` is a line
                // break.
                let mut lines = node.value.split('\n').peekable();
                while let Some(line) = lines.next() {
                    match lines.peek() {
                        Some(_) => {
                            text.push_str(line.strip_suffix('\r').unwrap_or(line));
                            text.push(' ');
                        }
                        None => text.push_str(line),
                    }
                }
                if flags != 0 && text.len() > start {
                    highlights.push((start..text.len(), flags));
                }
            }
            Node::Break(_) => {
                let start = text.len();
                text.push('\n');
                if flags != 0 {
                    highlights.push((start..text.len(), flags));
                }
            }
            Node::Strong(node) => {
                if !collect_simple_inline(&node.children, flags | SIMPLE_BOLD, text, highlights) {
                    return false;
                }
            }
            Node::Emphasis(node) => {
                if !collect_simple_inline(&node.children, flags | SIMPLE_ITALIC, text, highlights) {
                    return false;
                }
            }
            Node::Delete(node) => {
                if !collect_simple_inline(&node.children, flags | SIMPLE_STRIKE, text, highlights) {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

/// The inline Markdown of `children`, escaped to parse as one paragraph,
/// and its runs for measuring.
fn inline_source(children: &[markdown_ast::Node], cx: &MarkdownParseContext<'_>) -> InlineSource {
    let source = match (children.first(), children.last()) {
        (Some(first), Some(last)) => match (first.position(), last.position()) {
            (Some(start), Some(end)) => cx
                .source()
                .get(start.start.offset..end.end.offset)
                .unwrap_or_default(),
            _ => "",
        },
        _ => "",
    };
    let mut runs = Vec::new();
    collect_runs(children, Run::Text, &mut runs);
    let mut simple_text = String::new();
    let mut highlights = Vec::new();
    let simple = collect_simple_inline(children, 0, &mut simple_text, &mut highlights).then(|| {
        SimpleInline {
            text: simple_text.into(),
            highlights,
        }
    });
    InlineSource {
        // Still escaped when simple: an app's `inline` renderer parses it.
        source: escape_block_start(source.trim()).into(),
        runs,
        simple,
    }
}

fn collect_runs(children: &[markdown_ast::Node], run: Run, runs: &mut Vec<(String, Run)>) {
    use markdown_ast::Node;
    for child in children {
        match child {
            Node::Text(text) => runs.push((text.value.clone(), run)),
            Node::InlineCode(code) => runs.push((code.value.clone(), Run::Code)),
            Node::InlineMath(math) => runs.push((math.value.clone(), Run::Code)),
            Node::Strong(strong) => collect_runs(&strong.children, Run::Strong, runs),
            Node::Image(image) if image.url.starts_with("emoji:") => {
                runs.push((image.alt.clone(), Run::Emoji))
            }
            Node::Image(image) => runs.push((image.alt.clone(), run)),
            Node::Break(_) => runs.push((" ".into(), run)),
            other => {
                if let Some(children) = other.children() {
                    collect_runs(children, run, runs);
                }
            }
        }
    }
}

fn plain(runs: &[(String, Run)]) -> String {
    runs.iter().map(|(text, _)| text.as_str()).collect()
}

/// `source` with a leading character escaped when it would start a block,
/// such as `1. ` or `# `, so a cell or heading's text stays a paragraph.
fn escape_block_start(source: &str) -> String {
    let first = source.chars().next();
    let rest_after = |n: usize| source[n..].chars().next();
    let ends_marker = |n: usize| rest_after(n).is_none_or(|c| c == ' ' || c == '\t');
    let escape_at = match first {
        Some('#' | '>') => Some(0),
        Some('`' | '~') if source.starts_with("```") || source.starts_with("~~~") => Some(0),
        Some('-' | '+' | '*' | '_' | '=') => {
            let marker = first.unwrap_or_default();
            let rule = source.chars().all(|c| c == marker || c == ' ')
                && source.matches(marker).count() >= 3;
            (rule || (marker != '_' && marker != '=' && ends_marker(1))).then_some(0)
        }
        Some(c) if c.is_ascii_digit() => {
            let digits = source.len()
                - source
                    .trim_start_matches(|c: char| c.is_ascii_digit())
                    .len();
            (digits <= 9
                && matches!(rest_after(digits), Some('.' | ')'))
                && ends_marker(digits + 1))
            .then_some(digits)
        }
        _ => None,
    };
    match escape_at {
        Some(at) => format!("{}\\{}", &source[..at], &source[at..]),
        None => source.to_string(),
    }
}

/// The width `runs` take on one line, in pixels.
fn measure(
    runs: &[(String, Run)],
    bold: bool,
    font_size: gpui_kit::Pixels,
    theme: &UiTheme,
    window: &mut Window,
) -> f32 {
    let weight = |run: Run| {
        if bold || run == Run::Strong {
            gpui_kit::FontWeight::SEMIBOLD
        } else {
            gpui_kit::FontWeight::NORMAL
        }
    };
    let mut width = 0.;
    for (text, run) in runs {
        if *run == Run::Emoji {
            width += f32::from(font_size) * 1.25;
            continue;
        }
        if text.is_empty() {
            continue;
        }
        let text: SharedString = if text.contains('\n') {
            text.replace('\n', " ").into()
        } else {
            text.clone().into()
        };
        let family = if *run == Run::Code {
            theme.fonts.mono.clone()
        } else {
            theme.fonts.body.clone()
        };
        let font = gpui_kit::Font {
            family,
            weight: weight(*run),
            ..gpui_kit::font("")
        };
        let len = text.len();
        let line = window.text_system().shape_line(
            text,
            font_size,
            &[gpui_kit::TextRun {
                len,
                font,
                color: theme.colors.foreground.into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            }],
            None,
        );
        width += f32::from(line.width);
        if *run == Run::Code {
            width += 8.;
        }
    }
    width
}

/// The window's root for text selection. Render it once around the window's
/// content; Markdown views and `selectable_text` inside it then share one
/// selection, and Cmd+C (Ctrl+C elsewhere) copies it in reading order.
///
/// A focused text field keeps its own copy shortcut.
pub fn selection_root(id: impl Into<ElementId>) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .key_context("SelectionRoot")
        .size_full()
        .relative()
        // GPUI Kit's views copy the raw selection themselves; a selection
        // across messages with copy prefixes is copied here first.
        .capture_action(|_: &gpui_kit::base::input::Copy, window, cx| {
            let text = TextSelection::selected_text(window, cx);
            if super::message::has_copy_groups(&text) && copy_selection(window, cx) {
                cx.stop_propagation();
            }
        })
        .on_key_down(|event, window, cx| {
            let keystroke = &event.keystroke;
            if keystroke.key != "c"
                || !keystroke.modifiers.secondary(cx)
                || keystroke.modifiers.shift
                || keystroke.modifiers.alt
            {
                return;
            }
            if copy_selection(window, cx) {
                cx.stop_propagation();
            }
        })
        .child(TextSelectionLayer)
}

/// Copies the window's text selection to the clipboard. Returns `false` when
/// nothing is selected.
///
/// When the selection covers several messages with a
/// [`Message::copy_prefix`](super::message::Message::copy_prefix), each
/// message is one line that starts with its prefix; a message it takes in
/// whole copies its [`Message::copy_source`](super::message::Message::copy_source).
pub fn copy_selection(window: &mut Window, cx: &mut App) -> bool {
    let text = super::message::selection_copy_text(window, cx);
    let text = text.trim();
    if text.is_empty() {
        return false;
    }
    cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
    true
}

/// Plain text that joins the window selection, for message bodies that are
/// not Markdown. Keep `id` stable for the message.
pub fn selectable_text(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    cx: &App,
) -> impl IntoElement {
    let theme = UiTheme::read(cx);
    div()
        .w_full()
        .text_size(theme.text(14.))
        .text_color(theme.colors.foreground)
        .child(SelectableText::new(id, text))
}

#[cfg(test)]
mod image_tests {
    use super::*;
    use gpui_kit::{Context, Render, TestAppContext, VisualTestContext, test::TestQueryExt as _};
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn code_blocks_name_their_language_as_mattermost_does() {
        assert_eq!(language_name("latex").as_ref(), "LaTeX");
        assert_eq!(language_name("js").as_ref(), "JavaScript");
        assert_eq!(language_name("Rust").as_ref(), "Rust");
        assert_eq!(language_name("cpp").as_ref(), "C++");
        assert_eq!(language_name("brainfuck").as_ref(), "brainfuck");
    }

    #[test]
    fn known_sizes_scale_to_fit_and_keep_their_shape() {
        assert_eq!(markdown_image_box(1200, 600), (360., 180.));
        assert_eq!(markdown_image_box(400, 800), (100., 200.));
        assert_eq!(markdown_image_box(64, 48), (64., 48.));
        assert_eq!(
            markdown_image_box_within(1920, 1080, (1200., 500.)),
            (889., 500.)
        );
        assert_eq!(
            markdown_image_box_within(3000, 600, (1200., 500.)),
            (1200., 240.)
        );
    }

    struct Post {
        loads: Arc<AtomicUsize>,
    }

    impl Render for Post {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let loads = self.loads.clone();
            div().w(px(480.)).child(
                markdown(
                    "post",
                    "Look:\n\n![Chart](https://cdn.example.com/chart.png)",
                    cx,
                )
                .plugin(
                    MarkdownImages::new(|_, _, _| None)
                        .image_size("https://cdn.example.com/chart.png", 1200, 600)
                        .placeholder(move |url, _, _| {
                            let loads = loads.clone();
                            url.starts_with("https://cdn.example.com/").then(|| {
                                ImagePlaceholder::new("cdn.example.com", move |_, _, _| {
                                    loads.fetch_add(1, Ordering::SeqCst);
                                })
                            })
                        }),
                ),
            )
        }
    }

    #[gpui_kit::test]
    fn unloaded_images_show_a_placeholder_in_their_box(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let loads = Arc::new(AtomicUsize::new(0));
        let window = cx.add_window({
            let loads = loads.clone();
            move |_, _| Post { loads }
        });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let frame = cx
            .debug_bounds("markdown-image-placeholder")
            .expect("the placeholder is drawn");
        assert_eq!(frame.size.width, px(360.));
        assert_eq!(frame.size.height, px(180.));
        let button = cx.update(|window, _| window.find_by_label("Load image from cdn.example.com"));
        cx.simulate_click(button.bounds().center(), gpui_kit::Modifiers::default());
        assert_eq!(loads.load(Ordering::SeqCst), 1);
    }

    struct Rules;

    impl Render for Rules {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let block = |id: &'static str, source: &'static str| {
                div()
                    .debug_selector(move || id.into())
                    .child(markdown(id, source, cx))
            };
            div()
                .w(px(480.))
                .flex()
                .flex_col()
                .child(block("plain", "Above\n\nBelow"))
                .child(block("ruled", "Above\n\n---\n\nBelow"))
        }
    }

    /// A `---` in a message is a hairline with a little room, about a line
    /// in all, not the two blank lines a document puts around a rule.
    #[gpui_kit::test]
    fn a_rule_takes_about_a_line(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let window = cx.add_window(|_, _| Rules);
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let mut height = |id: &'static str| cx.debug_bounds(id).expect(id).size.height;
        let added = height("ruled") - height("plain");
        assert!(
            added > px(12.) && added <= px(26.),
            "the rule adds {added:?}"
        );
    }

    struct Emoji {
        tooltips: bool,
    }

    impl Render for Emoji {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().w(px(480.)).child(
                markdown("emoji", "Ship it ![🎉](emoji:tada) now", cx)
                    .plugin(CustomEmoji::new("emoji", |_, _, _| None).tooltips(self.tooltips)),
            )
        }
    }

    #[gpui_kit::test]
    fn emoji_tooltips_name_each_emoji_on_hover(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let hover = |tooltips: bool, cx: &mut TestAppContext| {
            let window = cx.add_window(move |_, _| Emoji { tooltips });
            let mut cx = VisualTestContext::from_window(window.into(), cx);
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let emoji = cx.debug_bounds("markdown-emoji-tada")?;
            cx.simulate_mouse_move(emoji.center(), None, gpui_kit::Modifiers::default());
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(550));
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.debug_bounds("anchored-tooltip")
        };
        assert!(hover(false, cx).is_none(), "off by default");
        assert!(hover(true, cx).is_some(), "a font emoji is named on hover");
    }

    struct Snippet;

    impl Render for Snippet {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().w(px(480.)).child(markdown(
                "snippet",
                "Payload:\n\n```json\n{\"ok\": true}\n```",
                cx,
            ))
        }
    }

    #[gpui_kit::test]
    fn the_copy_button_copies_the_raw_code(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let window = cx.add_window(|_, _| Snippet);
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let button = cx.update(|window, _| window.find_by_label("Copy code"));
        cx.simulate_click(button.bounds().center(), gpui_kit::Modifiers::default());
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some("{\"ok\": true}".to_string())
        );
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|window, _| {
            window.find_by_label("Copied");
        });
    }
    #[test]
    fn block_starts_are_escaped_in_inline_text() {
        for (source, escaped) in [
            ("1. Intro", "1\\. Intro"),
            ("2) next", "2\\) next"),
            ("# not a heading", "\\# not a heading"),
            ("> not a quote", "\\> not a quote"),
            ("- dash", "\\- dash"),
            ("+", "\\+"),
            ("***", "\\***"),
            ("```", "\\```"),
        ] {
            assert_eq!(escape_block_start(source), escaped, "{source:?}");
        }
        for source in [
            "*emphasis* text",
            "**bold**",
            "2024 was good",
            "-1 point",
            "_x_",
            "plain",
        ] {
            assert_eq!(escape_block_start(source), source, "{source:?}");
        }
    }

    struct Tables;

    impl Render for Tables {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().w(px(600.)).child(markdown(
                "tables",
                "| Service | Status |\n| --- | --- |\n| api | up |",
                cx,
            ))
        }
    }

    #[gpui_kit::test]
    fn tables_are_as_wide_as_their_content(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let window = cx.add_window(|_, _| Tables);
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let table = cx
            .debug_bounds("markdown-table")
            .expect("the table is drawn");
        assert!(table.size.width > px(80.), "{:?}", table.size);
        assert!(table.size.width < px(300.), "{:?}", table.size);
    }

    struct Html;

    impl Render for Html {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let source = "<b>bold</b> <i>and</i> <u>more</u>";
            div()
                .flex()
                .flex_col()
                .items_start()
                .child(
                    div()
                        .debug_selector(|| "rendered".into())
                        .child(markdown("rendered", source, cx)),
                )
                .child(
                    div()
                        .debug_selector(|| "as-text".into())
                        .child(markdown_with(
                            "as-text",
                            source,
                            MarkdownBlocks::new().html_as_text(),
                            cx,
                        )),
                )
        }
    }

    #[gpui_kit::test]
    fn html_as_text_keeps_the_tags(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let window = cx.add_window(|_, _| Html);
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let rendered = cx.debug_bounds("rendered").expect("drawn");
        let as_text = cx.debug_bounds("as-text").expect("drawn");
        // The tags take room only when they show as text.
        assert!(
            as_text.size.width > rendered.size.width + px(40.),
            "{:?} vs {:?}",
            as_text.size,
            rendered.size
        );
    }

    /// Renders `source` with an `inline` renderer that records the sources
    /// it is called with.
    fn inline_calls(source: &'static str, cx: &mut TestAppContext) -> Vec<SharedString> {
        use std::sync::Mutex;
        cx.update(super::super::theme::init);
        let calls = Arc::new(Mutex::new(Vec::new()));
        struct Recorded {
            source: &'static str,
            calls: Arc<Mutex<Vec<SharedString>>>,
        }
        impl Render for Recorded {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let calls = self.calls.clone();
                div().w(px(600.)).child(markdown_with(
                    "recorded-md",
                    self.source,
                    MarkdownBlocks::new().inline(move |id, src, _, cx| {
                        calls.lock().unwrap().push(src.clone());
                        markdown(id, src, cx)
                    }),
                    cx,
                ))
            }
        }
        let recorded = calls.clone();
        let window = cx.add_window(move |_, _| Recorded {
            source,
            calls: recorded,
        });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        calls.lock().map(|calls| calls.clone()).unwrap()
    }

    #[gpui_kit::test]
    fn simple_inline_fast_path_and_fallbacks_work(cx: &mut TestAppContext) {
        // With no `inline` renderer, a simple cell or heading has styled text
        // and skips the nested Markdown view; code and links do not.
        let simple = InlineSource {
            source: "**bold** *it* ~~del~~".into(),
            runs: Vec::new(),
            simple: Some(SimpleInline {
                text: "bold it del".into(),
                highlights: vec![(0..4, SIMPLE_BOLD)],
            }),
        };
        let rich = InlineSource {
            source: "`x`".into(),
            runs: Vec::new(),
            simple: None,
        };
        let plain = MarkdownBlocks::new();
        assert!(plain.simple(&simple).is_some());
        assert!(plain.simple(&rich).is_none());
        let custom = MarkdownBlocks::new().inline(|id, src, _, cx| markdown(id, src, cx));
        assert!(
            custom.simple(&simple).is_none(),
            "an app's inline renderer draws every cell and heading"
        );

        let calls = inline_calls(
            "| Code | Link |\n| --- | --- |\n| `x` | [site](https://example.com) |\n",
            cx,
        );
        assert!(
            calls.iter().any(|src| src.as_ref() == "`x`")
                && calls.iter().any(|src| src.contains("example.com")),
            "code and link cells call inline: {calls:?}"
        );
    }

    #[gpui_kit::test]
    fn inline_renderer_is_called_for_simple_cells_and_headings(cx: &mut TestAppContext) {
        let calls = inline_calls(
            "# 1. Intro\n\n| Col | Val |\n| --- | --- |\n| plain | **bold** *it* ~~del~~ |\n",
            cx,
        );
        for expected in ["1\\. Intro", "Col", "Val", "plain", "**bold** *it* ~~del~~"] {
            assert!(
                calls.iter().any(|src| src.as_ref() == expected),
                "inline called with {expected:?}: {calls:?}"
            );
        }
    }

    #[test]
    fn simple_inline_draws_soft_breaks_as_spaces_and_hard_breaks_as_lines() {
        let mut text = String::new();
        let mut highlights = Vec::new();
        let nodes = [
            markdown_ast::Node::Text(markdown_ast::Text {
                value: "Multi\nline\r\nheading".into(),
                position: None,
            }),
            markdown_ast::Node::Break(markdown_ast::Break { position: None }),
            markdown_ast::Node::Text(markdown_ast::Text {
                value: "next".into(),
                position: None,
            }),
        ];
        assert!(collect_simple_inline(&nodes, 0, &mut text, &mut highlights));
        assert_eq!(text, "Multi line heading\nnext");
    }

    #[test]
    fn simple_inline_skips_backslash_escaping_for_block_start_text() {
        let mut text = String::new();
        let mut highlights = Vec::new();
        let node = markdown_ast::Node::Text(markdown_ast::Text {
            value: "1. Intro".into(),
            position: None,
        });
        assert!(collect_simple_inline(
            &[node],
            0,
            &mut text,
            &mut highlights
        ));
        assert_eq!(text, "1. Intro");
        assert!(highlights.is_empty());
    }
}
