//! Nova image lightbox: a full-window viewer with zoom, pan and keyboard
//! previous and next, for images the application supplies.
//!
//! The application passes `ImageSource`s it has already resolved (a cached
//! file, bytes, or an authenticated URL), so the lightbox never fetches.
//!
//! [`LightboxLayout::Strip`] shows the images as one scrolling column
//! instead, as a document viewer shows pages: the application renders the
//! pages in [`LightboxState::visible`] at [`LightboxState::drawn_size`] and
//! swaps them in with [`LightboxState::replace_images`].

use gpui_icons::{LucideIcon, lucide};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, EventEmitter, ImageSource,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ObjectFit, ParentElement as _,
    Pixels, Point, Render, Role, SharedString, Size, StatefulInteractiveElement as _, Styled,
    StyledImage as _, Window, div, hsla, point, prelude::FluentBuilder as _, px, size,
};

use super::button::{Button, ButtonSize, ButtonVariant};
use super::dialog::{Dialog, DialogHandle, modal_focus};
use super::menu::{Menu, MenuItem, MenuState};
use super::theme::{
    UiText, UiTheme,
    locale::{self, DirectionalStyled as _},
    primitives::{dismiss, window_content},
};
use super::title_bar::{traffic_light_inset, window_drag_area};
use super::tooltip::{AnchoredTooltip as _, text_tooltip};

/// How far one image zooms in past its fitted size at least, as a multiple
/// of it (8×: a small picture goes to 800%).
pub const MAX_ZOOM: f32 = 8.;
const ZOOM_STEP: f32 = 1.25;
/// The top bar's height, in spacing units.
const BAR: f32 = 14.;
/// Space kept clear on each side of a fitted image.
const MARGIN_X: Pixels = px(72.);
/// Space kept clear above and below a fitted image.
const MARGIN_Y: Pixels = px(24.);
/// How far the pointer may move between press and release for the press to
/// still count as a click rather than a drag.
const CLICK_SLOP: Pixels = px(4.);
/// The smallest zoom of a strip, where 1 is the images' natural size. An
/// image wider than the stage at this zoom still fits its width.
pub const MIN_STRIP_ZOOM: f32 = 0.1;
/// The largest zoom of a strip, where 1 is the images' natural size.
pub const MAX_STRIP_ZOOM: f32 = 5.;
/// The most a strip opens at: it fits the image it opens at to the stage's
/// width, but no larger than this (a PDF viewer's "Automatic zoom").
pub const STRIP_OPEN_MAX: f32 = 1.25;
/// The zooms the buttons and keys step through, from wherever it is, as
/// multiples of the natural size.
const ZOOM_STEPS: [f32; 19] = [
    0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 2.5, 3., 4., 5., 6., 8.,
];
/// The most one image zooms to, as a multiple of its natural size, unless
/// [`MAX_ZOOM`] times its fitted size is more.
pub const MAX_IMAGE_ZOOM: f32 = 5.;
/// The natural width of a strip's image of unknown size, when no image's
/// size is known: it is a square this wide.
const UNKNOWN_SIDE: Pixels = px(800.);
/// Space kept clear on each side of a strip fitted to the stage's width.
const STRIP_MARGIN: Pixels = px(24.);
/// Space between a strip's images, and above the first and below the last.
const STRIP_GAP: Pixels = px(12.);
/// How far an arrow key scrolls a strip or pans a zoomed image.
const KEY_STEP: Pixels = px(48.);

/// How a lightbox lays out its images.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LightboxLayout {
    /// One image at a time, fitted to the window: the wheel zooms, Left and
    /// Right change images. The default.
    #[default]
    Single,
    /// Every image in one column, as a document's pages. Zoom 1 (100%) is
    /// each image's natural size, as a PDF viewer's actual size, so images
    /// of different sizes keep their proportions. It opens fitting the
    /// widest image to the stage's width, but no larger than
    /// [`STRIP_OPEN_MAX`], and keeps fitting it as the window resizes until
    /// the reader zooms. The wheel and the trackpad scroll it; Ctrl or Cmd
    /// with the wheel zooms smoothly at the pointer, and the zoom buttons
    /// and `+` and `-` step through round zooms, keeping the place being
    /// read. The percentage in the bar switches between 100% and the
    /// stage's width, and `0` goes to 100%. Left and Right go to the top of
    /// the previous and next image, Up and Down, Page Up and Page Down,
    /// Home and End scroll, and "N of M" follows the image most in view.
    Strip,
}

/// One image in a lightbox.
#[derive(Clone)]
pub struct LightboxImage {
    /// The image, already resolved by the application.
    pub source: ImageSource,
    /// The file name, shown in the top bar and used as the accessible name.
    pub name: SharedString,
    /// Secondary text, such as who posted it and when.
    pub caption: Option<SharedString>,
    /// The image's natural size in pixels, when known: what 100% is (one
    /// image pixel per logical pixel), and the most it is fitted at, so a
    /// small image stays sharp. Without it, the decoded picture's size once
    /// loaded.
    pub size: Option<Size<Pixels>>,
}

impl LightboxImage {
    /// Creates an image entry.
    pub fn new(source: impl Into<ImageSource>, name: impl Into<SharedString>) -> Self {
        Self {
            source: source.into(),
            name: name.into(),
            caption: None,
            size: None,
        }
    }
    /// Sets the image's natural size in pixels, such as the width and
    /// height a server reports for an upload. The fitted image is never
    /// larger than this, so small images stay sharp.
    pub fn dimensions(mut self, width: u32, height: u32) -> Self {
        self.size = (width > 0 && height > 0).then(|| size(px(width as f32), px(height as f32)));
        self
    }
    /// Adds secondary text under the name.
    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = Some(caption.into());
        self
    }
}

/// Notifications from a lightbox.
#[derive(Clone, Debug, PartialEq)]
pub enum LightboxEvent {
    /// Another image is showing; its index.
    Change(usize),
}

/// Retained lightbox state: the images, the current one, zoom and pan.
pub struct LightboxState {
    images: Vec<LightboxImage>,
    index: usize,
    /// A strip: the drawn size over the natural size. One image: the
    /// drawn size over the fitted size, so 1 is fitted and more than 1 is
    /// larger than the window allows; [`zoom`](Self::zoom) turns it into
    /// the natural-size zoom.
    zoom: f32,
    pan: Point<Pixels>,
    drag: Option<Point<Pixels>>,
    stage: Point<Pixels>,
    /// The image's size at zoom 1: the stage, or less for a small image.
    fit: Point<Pixels>,
    /// The pointer went down on the image or a control, not the backdrop.
    press_inside: bool,
    /// The pointer went down on the backdrop around the image.
    backdrop_press: bool,
    /// Where the current press went down, and whether it has since moved
    /// far enough to be a drag rather than a click.
    press_origin: Option<Point<Pixels>>,
    dragged: bool,
    /// Closes the lightbox from a click on the backdrop.
    dialog: Option<DialogHandle>,
    /// The image's right-click menu, when the application gives one.
    context_menu: Option<ContextMenu>,
    /// The viewer was open at the last render, so a newly opened one
    /// moves keyboard focus to the picture once.
    open: bool,
    layout: LightboxLayout,
    /// How far a strip is scrolled down from its top.
    scroll: Pixels,
    /// The reader's place in a strip: the image at the stage's top edge
    /// and how far down its span (the gap above it, then the image) that
    /// edge is, from 0 to 1. Pixels change with the stage's width and the
    /// images' sizes; this doesn't, so a resized window or the first
    /// render after `show` scrolls back to it.
    place: (usize, f32),
    /// The stage the strip was last laid out for.
    laid_out: Point<Pixels>,
    /// The image `show` asked for, shown until the reader scrolls or
    /// zooms, even when the strip's end keeps it from the top.
    shown: Option<usize>,
    /// The images of a strip on screen.
    visible: std::ops::Range<usize>,
    /// Where the stage starts in the window, below the top bar.
    stage_origin: Point<Pixels>,
    /// How a strip's zoom follows the stage.
    strip_fit: StripFit,
    /// The image a strip's fit is for: the one it opened at, or the one
    /// shown when the reader last asked for a fit. One page much wider than
    /// the rest doesn't shrink them all.
    fit_to: usize,
}

/// How a strip's zoom follows the stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StripFit {
    /// The image it opened at fits the stage's width, up to [`STRIP_OPEN_MAX`]:
    /// how a strip opens.
    Open,
    /// The image shown when asked fits the stage's width, however large.
    Width,
    /// The zoom the reader chose, whatever the stage.
    Chosen,
}

/// The entries an application offers on a right-click on the image: it
/// gets the image's index and the image.
type ContextItems =
    std::rc::Rc<dyn Fn(usize, &LightboxImage, &mut Window, &mut App) -> Vec<MenuItem>>;

/// A lightbox's right-click menu: its state and what fills it.
struct ContextMenu {
    state: Entity<MenuState>,
    items: ContextItems,
}

impl EventEmitter<LightboxEvent> for LightboxState {}

impl LightboxState {
    /// Creates a lightbox over the images, showing the first.
    pub fn new(images: impl IntoIterator<Item = LightboxImage>) -> Self {
        Self {
            images: images.into_iter().collect(),
            index: 0,
            zoom: 1.,
            pan: Point::default(),
            drag: None,
            stage: point(px(800.), px(600.)),
            fit: point(px(800.), px(600.)),
            press_inside: false,
            backdrop_press: false,
            press_origin: None,
            dragged: false,
            dialog: None,
            context_menu: None,
            open: false,
            layout: LightboxLayout::Single,
            scroll: px(0.),
            place: (0, 0.),
            laid_out: point(px(800.), px(600.)),
            shown: None,
            visible: 0..0,
            stage_origin: Point::default(),
            strip_fit: StripFit::Open,
            fit_to: 0,
        }
    }

    /// Lays the images out one at a time (the default) or as one scrolling
    /// strip, like a document's pages. Switching shows the current image
    /// fitted again.
    pub fn set_layout(&mut self, layout: LightboxLayout, cx: &mut Context<Self>) {
        if self.layout == layout {
            return;
        }
        self.layout = layout;
        self.zoom = 1.;
        self.strip_fit = StripFit::Open;
        self.fit_to = self.index;
        self.pan = Point::default();
        self.scroll = px(0.);
        self.shown = None;
        let index = self.index;
        self.show(index, cx);
    }

    /// How the images are laid out.
    pub fn layout(&self) -> LightboxLayout {
        self.layout
    }

    fn strip(&self) -> bool {
        self.layout == LightboxLayout::Strip
    }

    /// Replaces the images in place, such as a page rendered sharper or a
    /// full-size image that arrived for the thumbnail shown. With as many
    /// images as before, the image shown, the zoom, the pan and a strip's
    /// scroll all stay; with another count it is [`set_images`](Self::set_images)
    /// at the current index.
    pub fn replace_images(
        &mut self,
        images: impl IntoIterator<Item = LightboxImage>,
        cx: &mut Context<Self>,
    ) {
        let images: Vec<LightboxImage> = images.into_iter().collect();
        if images.len() != self.images.len() {
            let index = self.index;
            return self.set_images(images, index, cx);
        }
        self.images = images;
        if self.strip() {
            // New sizes keep the reader on the same place of the same image.
            self.scroll_to_place();
            self.sync_strip(cx);
        } else {
            self.fit = self.fitted();
            self.clamp_pan();
        }
        cx.notify();
    }

    /// The images on screen: those a strip shows in the stage, or the one
    /// shown. An application that renders images lazily renders these.
    pub fn visible(&self) -> std::ops::Range<usize> {
        if self.strip() {
            self.visible.clone()
        } else if self.images.is_empty() {
            0..0
        } else {
            self.index..self.index + 1
        }
    }

    /// The size image `index` is drawn at now, zoom included, in logical
    /// pixels, so an application can render it sharp enough.
    pub fn drawn_size(&self, index: usize) -> Option<Size<Pixels>> {
        let image = self.images.get(index)?;
        if self.strip() {
            return self.strip_sizes().get(index).copied();
        }
        let fit = self.fitted_for(image);
        let zoom = if index == self.index { self.zoom } else { 1. };
        Some(size(fit.x * zoom, fit.y * zoom))
    }

    /// How far a strip is scrolled down from its top.
    pub fn scroll(&self) -> Pixels {
        self.scroll
    }

    /// Scrolls a strip down by `delta` (up when negative), within its
    /// length.
    pub fn scroll_by(&mut self, delta: Pixels, cx: &mut Context<Self>) {
        self.scroll += delta;
        self.moved(cx);
    }

    /// The reader moved the strip: the image most in view is the one
    /// shown from now on, and the place follows.
    fn moved(&mut self, cx: &mut Context<Self>) {
        self.shown = None;
        self.sync_strip(cx);
        self.place = self.place_at(self.scroll);
        cx.notify();
    }

    /// The place (see `place`) of the stage's top edge at `scroll`.
    fn place_at(&self, scroll: Pixels) -> (usize, f32) {
        let sizes = self.strip_sizes();
        let (tops, _) = Self::strip_tops(&sizes);
        let Some(at) = tops.iter().rposition(|top| *top - STRIP_GAP <= scroll) else {
            return (0, 0.);
        };
        let span = (sizes[at].height + STRIP_GAP).max(px(1.));
        (at, ((scroll - (tops[at] - STRIP_GAP)) / span).clamp(0., 1.))
    }

    /// Scrolls the strip back to the reader's place, as laid out now: at
    /// a zoom that follows the stage, the zoom for this stage first.
    fn scroll_to_place(&mut self) {
        self.zoom = match self.strip_fit {
            StripFit::Open => self.width_zoom().min(STRIP_OPEN_MAX),
            StripFit::Width => self.width_zoom(),
            StripFit::Chosen => self.zoom,
        };
        let sizes = self.strip_sizes();
        let (tops, _) = Self::strip_tops(&sizes);
        let (at, fraction) = self.place;
        if let (Some(top), Some(image)) = (tops.get(at), sizes.get(at)) {
            self.scroll = *top - STRIP_GAP + (image.height + STRIP_GAP) * fraction;
        }
        self.laid_out = self.stage;
    }

    /// Each image's size in a strip at the current zoom: its natural size
    /// times the zoom. An image of unknown size is a square as wide as the
    /// widest image, or [`UNKNOWN_SIDE`] when no size is known.
    fn strip_sizes(&self) -> Vec<Size<Pixels>> {
        let widest = self.widest_natural();
        let zoom = self.zoom;
        self.images
            .iter()
            .map(|image| {
                let natural = image.size.unwrap_or(size(widest, widest));
                size(natural.width * zoom, natural.height * zoom)
            })
            .collect()
    }

    /// The widest natural width of a strip's images, or [`UNKNOWN_SIDE`]
    /// when no size is known.
    fn widest_natural(&self) -> Pixels {
        let widest = self
            .images
            .iter()
            .filter_map(|image| image.size)
            .map(|natural| natural.width)
            .fold(px(0.), |a, b| a.max(b));
        if widest > px(0.) {
            widest
        } else {
            UNKNOWN_SIDE
        }
    }

    /// The zoom at which the image a strip's fit is for fills the stage's
    /// width inside its margin.
    fn width_zoom(&self) -> f32 {
        let width = self
            .images
            .get(self.fit_to)
            .and_then(|image| image.size)
            .map(|natural| natural.width)
            .filter(|width| *width > px(0.));
        self.zoom_for_width(width.unwrap_or_else(|| self.widest_natural()))
    }

    /// The zoom at which an image `natural` wide fills the stage's width
    /// inside a strip's margin.
    fn zoom_for_width(&self, natural: Pixels) -> f32 {
        let area = (self.stage.x - STRIP_MARGIN * 2.).max(px(1.));
        area / natural
    }

    /// Where each image of a strip starts, from the strip's top, and the
    /// strip's whole length.
    fn strip_tops(sizes: &[Size<Pixels>]) -> (Vec<Pixels>, Pixels) {
        let mut top = STRIP_GAP;
        let tops = sizes
            .iter()
            .map(|image| {
                let at = top;
                top += image.height + STRIP_GAP;
                at
            })
            .collect();
        (tops, top)
    }

    /// Keeps a strip's scroll and pan within its edges, and works out what
    /// is on screen and which image is most in view, which becomes the one
    /// shown.
    fn sync_strip(&mut self, cx: &mut Context<Self>) {
        let most = self.settle_strip();
        // The image `show` asked for stays the one shown while it is on
        // screen.
        let index = match self.shown {
            Some(shown) if self.visible.contains(&shown) => Some(shown),
            _ => most,
        };
        if let Some(index) = index {
            self.set_strip_index(index, cx);
        }
    }

    /// [`sync_strip`](Self::sync_strip) without changing the image shown:
    /// returns the image most in view.
    fn settle_strip(&mut self) -> Option<usize> {
        let sizes = self.strip_sizes();
        let (tops, length) = Self::strip_tops(&sizes);
        let most = (length - self.stage.y).max(px(0.));
        self.scroll = self.scroll.clamp(px(0.), most);
        let widest = sizes
            .iter()
            .map(|image| image.width)
            .fold(px(0.), |a, b| a.max(b));
        let limit = ((widest + STRIP_MARGIN * 2. - self.stage.x) / 2.).max(px(0.));
        self.pan = point(self.pan.x.clamp(-limit, limit), px(0.));
        let (top, bottom) = (self.scroll, self.scroll + self.stage.y);
        let mut first = None;
        let mut last = 0;
        let mut most_seen = (0, px(-1.));
        for (index, (&start, image)) in tops.iter().zip(&sizes).enumerate() {
            let end = start + image.height;
            if start >= bottom {
                break;
            }
            if end > top {
                first.get_or_insert(index);
                last = index;
                let seen = end.min(bottom) - start.max(top);
                if seen > most_seen.1 {
                    most_seen = (index, seen);
                }
            }
        }
        self.visible = first.map_or(0..0, |first| first..last + 1);
        first.map(|_| most_seen.0)
    }

    fn set_strip_index(&mut self, index: usize, cx: &mut Context<Self>) {
        if index == self.index {
            return;
        }
        self.index = index;
        if let Some(menu) = &self.context_menu {
            menu.state.update(cx, |state, cx| state.set_items([], cx));
        }
        cx.emit(LightboxEvent::Change(index));
    }

    /// Zooms a strip to `zoom`, keeping the point of the image under
    /// `anchor` (in the stage) where it is.
    /// The reader's zoom from then on, whatever the stage.
    fn zoom_strip_at(&mut self, zoom: f32, anchor: Point<Pixels>, cx: &mut Context<Self>) {
        // Fitting the stage's width is always in range, for the image the
        // fit is for and for the widest, however wide or narrow they are.
        let fit = self.width_zoom();
        let least = self.zoom_for_width(self.widest_natural()).min(fit);
        let zoom = zoom.clamp(MIN_STRIP_ZOOM.min(least), MAX_STRIP_ZOOM.max(fit));
        self.strip_fit = StripFit::Chosen;
        let sizes = self.strip_sizes();
        let (tops, _) = Self::strip_tops(&sizes);
        let y = self.scroll + anchor.y;
        let Some(at) = tops
            .iter()
            .rposition(|top| *top <= y)
            .or((!tops.is_empty()).then_some(0))
        else {
            self.zoom = zoom;
            return cx.notify();
        };
        let image = sizes[at];
        let left = (self.stage.x - image.width) / 2. + self.pan.x;
        let (fx, fy) = (
            (anchor.x - left) / image.width.max(px(1.)),
            (y - tops[at]) / image.height.max(px(1.)),
        );
        self.zoom = zoom;
        let sizes = self.strip_sizes();
        let (tops, _) = Self::strip_tops(&sizes);
        let image = sizes[at];
        self.scroll = tops[at] + image.height * fy - anchor.y;
        self.pan.x = anchor.x - image.width * fx - (self.stage.x - image.width) / 2.;
        self.moved(cx);
    }

    /// The middle of the stage, where the zoom buttons and keys zoom.
    fn stage_center(&self) -> Point<Pixels> {
        point(self.stage.x / 2., self.stage.y / 2.)
    }

    /// Replaces the images and shows `index`, for example the images of the
    /// post that was clicked.
    pub fn set_images(
        &mut self,
        images: impl IntoIterator<Item = LightboxImage>,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        self.images = images.into_iter().collect();
        if self.strip() {
            // Another document starts over, as a single image does.
            self.strip_fit = StripFit::Open;
            self.fit_to = index.min(self.images.len().saturating_sub(1));
            self.pan = Point::default();
        }
        self.show(index, cx);
    }

    /// Opens a menu on a right-click on the image, with the entries `items`
    /// returns for it, such as Copy image or Save image as. `items` gets the
    /// image's index and the image; an empty list shows no menu. A
    /// right-click never closes the viewer or counts as a click beside the
    /// image.
    pub fn set_context_menu(
        &mut self,
        items: impl Fn(usize, &LightboxImage, &mut Window, &mut App) -> Vec<MenuItem> + 'static,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = Some(ContextMenu {
            state: cx.new(|cx| MenuState::new([], cx)),
            items: std::rc::Rc::new(items),
        });
    }

    /// Fills the context menu with the application's entries for the
    /// image shown, just before it opens from the pointer or the keyboard.
    /// The application's callback runs outside the lightbox's update, so it
    /// may read the lightbox.
    fn fill_context_menu(lightbox: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let this = lightbox.read(cx);
        let (Some(menu), Some(image)) = (&this.context_menu, this.current()) else {
            return;
        };
        let (state, items, index, image) = (
            menu.state.clone(),
            menu.items.clone(),
            this.index,
            image.clone(),
        );
        let items = items(index, &image, window, cx);
        state.update(cx, |state, cx| state.set_items(items, cx));
    }

    /// The image's right-click menu, when [`set_context_menu`](Self::set_context_menu)
    /// gave one.
    pub fn context_menu_state(&self) -> Option<&Entity<MenuState>> {
        self.context_menu.as_ref().map(|menu| &menu.state)
    }

    /// The images.
    pub fn images(&self) -> &[LightboxImage] {
        &self.images
    }

    /// The index of the showing image.
    pub fn index(&self) -> usize {
        self.index
    }

    /// The showing image.
    pub fn current(&self) -> Option<&LightboxImage> {
        self.images.get(self.index)
    }

    /// Shows image `index` at the fitted size; a strip scrolls to its top
    /// at the zoom it has.
    pub fn show(&mut self, index: usize, cx: &mut Context<Self>) {
        let index = index.min(self.images.len().saturating_sub(1));
        if self.strip() {
            // Kept as a place, not pixels: before the first render the
            // stage is a guess, and the render lays it out again.
            self.place = (index, 0.);
            self.scroll_to_place();
            self.settle_strip();
            // The image asked for is the one shown, even at the strip's end
            // where it can't scroll to the top.
            self.shown = Some(index);
            self.set_strip_index(index, cx);
            return cx.notify();
        }
        let changed = index != self.index;
        self.index = index;
        if changed && let Some(menu) = &self.context_menu {
            // The last image's entries never act on this one.
            menu.state.update(cx, |state, cx| state.set_items([], cx));
        }
        self.reset_zoom(cx);
        if changed {
            cx.emit(LightboxEvent::Change(index));
        }
    }

    /// Shows the next image, wrapping to the first; a strip stops at its
    /// last.
    pub fn next(&mut self, cx: &mut Context<Self>) {
        if self.strip() {
            return self.show(self.index + 1, cx);
        }
        if !self.images.is_empty() {
            self.show((self.index + 1) % self.images.len(), cx);
        }
    }

    /// Shows the previous image, wrapping to the last; a strip stops at
    /// its first.
    pub fn previous(&mut self, cx: &mut Context<Self>) {
        if self.strip() {
            return self.show(self.index.saturating_sub(1), cx);
        }
        if !self.images.is_empty() {
            self.show((self.index + self.images.len() - 1) % self.images.len(), cx);
        }
    }

    /// The zoom: the drawn size over the natural size, so 1 (100%) is one
    /// image pixel to one logical pixel, as in a browser. A large picture
    /// fitted to the window is below 1; a small one fits at 1. For an image
    /// whose size isn't known yet (not given, and not decoded), it is the
    /// drawn size over the fitted size until it is.
    pub fn zoom(&self) -> f32 {
        if self.strip() {
            return self.zoom;
        }
        self.zoom * self.fit_scale().unwrap_or(1.)
    }

    /// The zoom, when the size it is measured against is known: what the
    /// bar shows.
    fn known_zoom(&self) -> Option<f32> {
        if self.strip() {
            return Some(self.zoom);
        }
        self.fit_scale().map(|scale| self.zoom * scale)
    }

    /// One image's fitted size over its natural size, when that is known:
    /// 1 for a picture that fits, less for one shrunk to the window.
    fn fit_scale(&self) -> Option<f32> {
        let natural = self.current()?.size?;
        Some(self.fit.x / natural.width.max(px(1.)))
    }

    /// Sets the zoom, as a multiple of the natural size (see
    /// [`zoom`](Self::zoom)). One image: from its fitted size up to
    /// [`MAX_IMAGE_ZOOM`], or [`MAX_ZOOM`] times its fitted size if more,
    /// keeping the middle in place. A strip: from [`MIN_STRIP_ZOOM`] to
    /// [`MAX_STRIP_ZOOM`] (or as far as fitting the stage's width needs),
    /// keeping the middle of the stage in place. Either stays at that zoom
    /// as the window resizes.
    pub fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        if self.strip() {
            let center = self.stage_center();
            return self.zoom_strip_at(zoom, center, cx);
        }
        let relative = zoom / self.fit_scale().unwrap_or(1.);
        self.set_fitted_zoom(relative, cx);
    }

    /// Sets one image's zoom as a multiple of its fitted size, from 1 to
    /// as far as [`set_zoom`](Self::set_zoom) goes.
    fn set_fitted_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        let previous = self.zoom;
        self.zoom = zoom.clamp(1., self.max_fitted_zoom());
        // Keep the same point of the image at the center.
        self.pan *= self.zoom / previous;
        self.clamp_pan();
        cx.notify();
    }

    /// How far one image zooms in, as a multiple of its fitted size.
    fn max_fitted_zoom(&self) -> f32 {
        match self.fit_scale() {
            Some(scale) => (MAX_IMAGE_ZOOM / scale.max(1e-3)).max(MAX_ZOOM),
            None => MAX_ZOOM,
        }
    }

    /// Zooms in one step, to the next round zoom (110%, 125%, 150%…) above
    /// where it is; an image of unknown size by a quarter.
    pub fn zoom_in(&mut self, cx: &mut Context<Self>) {
        if let Some(zoom) = self.known_zoom() {
            let next = ZOOM_STEPS.iter().copied().find(|step| *step > zoom * 1.001);
            return self.set_zoom(next.unwrap_or(zoom), cx);
        }
        self.set_fitted_zoom(self.zoom * ZOOM_STEP, cx);
    }

    /// Zooms out one step, to the next round zoom below where it is, and
    /// no smaller than an image's fitted size.
    pub fn zoom_out(&mut self, cx: &mut Context<Self>) {
        if let Some(zoom) = self.known_zoom() {
            let next = ZOOM_STEPS
                .iter()
                .rev()
                .copied()
                .find(|step| *step < zoom / 1.001);
            return self.set_zoom(next.unwrap_or(zoom), cx);
        }
        self.set_fitted_zoom(self.zoom / ZOOM_STEP, cx);
    }

    /// Shows the images at their natural size: zoom 1, 100%. One image
    /// already fitted at 100% or less stays fitted.
    pub fn actual_size(&mut self, cx: &mut Context<Self>) {
        self.set_zoom(1., cx);
    }

    /// Fits the image a strip shows to the stage's width, however large,
    /// and keeps fitting it as the window resizes until the reader zooms.
    pub fn fit_width(&mut self, cx: &mut Context<Self>) {
        self.fit_to = self.index;
        let (fit, center) = (self.width_zoom(), self.stage_center());
        self.zoom_strip_at(fit, center, cx);
        self.strip_fit = StripFit::Width;
    }

    /// What the percentage does: at 100% it fits a strip to the stage's
    /// width and one image to the window, and anywhere else it goes to
    /// 100%.
    pub fn toggle_actual_size(&mut self, cx: &mut Context<Self>) {
        match (self.at_actual_size(), self.strip()) {
            (true, true) => self.fit_width(cx),
            (true, false) => self.reset_zoom(cx),
            (false, _) => self.actual_size(cx),
        }
    }

    /// Whether the images show at their natural size, as the percentage
    /// rounds it.
    fn at_actual_size(&self) -> bool {
        self.known_zoom()
            .is_some_and(|zoom| (zoom - 1.).abs() < 0.005)
    }

    /// Whether one image fits the window smaller than its natural size, so
    /// fitted and 100% are two different zooms to go between.
    fn shrunk_to_fit(&self) -> bool {
        self.fit_scale().is_some_and(|scale| scale < 0.995)
    }

    /// Fits the image to the window again; a strip goes back to how it
    /// opened, fitting the image shown to the stage's width up to
    /// [`STRIP_OPEN_MAX`].
    pub fn reset_zoom(&mut self, cx: &mut Context<Self>) {
        if self.strip() {
            self.fit_to = self.index;
            let (open, center) = (self.width_zoom().min(STRIP_OPEN_MAX), self.stage_center());
            self.zoom_strip_at(open, center, cx);
            self.strip_fit = StripFit::Open;
            return;
        }
        self.zoom = 1.;
        self.pan = Point::default();
        self.drag = None;
        cx.notify();
    }

    /// How far the image is moved from the center.
    pub fn pan(&self) -> Point<Pixels> {
        self.pan
    }

    /// Moves the image by `delta`, within its zoomed edges; a strip moves
    /// sideways and scrolls.
    pub fn pan_by(&mut self, delta: Point<Pixels>, cx: &mut Context<Self>) {
        if self.strip() {
            self.pan.x += delta.x;
            return self.scroll_by(-delta.y, cx);
        }
        self.pan += delta;
        self.clamp_pan();
        cx.notify();
    }

    fn clamp_pan(&mut self) {
        // The zoomed image moves until its edge meets the stage's.
        let limit = |fit: Pixels, stage: Pixels| ((fit * self.zoom - stage) / 2.).max(px(0.));
        let (x, y) = (
            limit(self.fit.x, self.stage.x),
            limit(self.fit.y, self.stage.y),
        );
        self.pan.x = self.pan.x.clamp(-x, x);
        self.pan.y = self.pan.y.clamp(-y, y);
    }

    /// The image's size at zoom 1: its natural size scaled down to fit the
    /// stage inside a margin, never up; that whole area when the size is
    /// unknown. The side margin keeps a fitted image clear of the previous
    /// and next buttons.
    fn fitted(&self) -> Point<Pixels> {
        match self.current() {
            Some(image) => self.fitted_for(image),
            None => self.fitted_area(),
        }
    }

    fn fitted_area(&self) -> Point<Pixels> {
        point(
            (self.stage.x - MARGIN_X * 2.).max(px(0.)),
            (self.stage.y - MARGIN_Y * 2.).max(px(0.)),
        )
    }

    /// [`fitted`](Self::fitted) for any of the images.
    fn fitted_for(&self, image: &LightboxImage) -> Point<Pixels> {
        let area = self.fitted_area();
        match image.size {
            Some(natural) => {
                let scale = (area.x / natural.width)
                    .min(area.y / natural.height)
                    .min(1.);
                point(natural.width * scale, natural.height * scale)
            }
            None => area,
        }
    }

    /// Whether a click at the end of this press should close the viewer:
    /// it started on the backdrop around the image and didn't drag. A drag
    /// from the backdrop pans a zoomed image instead.
    fn take_backdrop_click(&mut self) -> bool {
        self.press_origin = None;
        std::mem::take(&mut self.backdrop_press) && !std::mem::take(&mut self.dragged)
    }

    /// Starts a press at `position`, on the backdrop unless the image or a
    /// control marked it first; a zoomed image starts panning from there.
    fn press(&mut self, position: Point<Pixels>) {
        self.backdrop_press = !std::mem::take(&mut self.press_inside);
        self.press_origin = Some(position);
        self.dragged = false;
        // A strip drags like a hand tool at any zoom.
        if self.zoom > 1. || self.strip() {
            self.drag = Some(position);
        }
    }

    /// Follows the pointer while the button is held: pans a zoomed image,
    /// and turns the press into a drag once it moves past the click slop.
    fn drag_to(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(origin) = self.press_origin {
            let moved = position - origin;
            if moved.x.abs().max(moved.y.abs()) > CLICK_SLOP {
                self.dragged = true;
            }
        }
        if let Some(last) = self.drag {
            self.drag = Some(position);
            self.pan_by(position - last, cx);
        }
    }

    /// Handles a key press: Left and Right change images, `+`, `-` and `0`
    /// zoom, and arrow keys with Shift pan a zoomed image. Returns whether it
    /// was handled.
    pub fn handle_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform {
            return false;
        }
        let pan = KEY_STEP;
        // Panning follows the arrow on screen; previous and next follow the
        // reading direction.
        let direction = UiTheme::read(cx).direction;
        let key = keystroke.key.as_str();
        let logical = direction.logical_key(key);
        if self.strip() {
            let page = (self.stage.y - KEY_STEP).max(KEY_STEP);
            match (key, modifiers.shift) {
                ("left", true) => self.pan_by(point(pan, px(0.)), cx),
                ("right", true) => self.pan_by(point(-pan, px(0.)), cx),
                ("left" | "right", false) if logical == "left" => self.previous(cx),
                ("left" | "right", false) => self.next(cx),
                ("up", _) => self.scroll_by(-KEY_STEP, cx),
                ("down", _) => self.scroll_by(KEY_STEP, cx),
                ("pageup", _) => self.scroll_by(-page, cx),
                ("pagedown", _) => self.scroll_by(page, cx),
                ("home", _) => self.scroll_by(-self.scroll, cx),
                ("end", _) => self.scroll_by(Pixels::MAX, cx),
                ("+" | "=", _) => self.zoom_in(cx),
                ("-", false) => self.zoom_out(cx),
                ("0", false) => self.actual_size(cx),
                _ => return false,
            }
            return true;
        }
        match (key, modifiers.shift) {
            ("left", true) => self.pan_by(point(pan, px(0.)), cx),
            ("right", true) => self.pan_by(point(-pan, px(0.)), cx),
            ("up", true) => self.pan_by(point(px(0.), pan), cx),
            ("down", true) => self.pan_by(point(px(0.), -pan), cx),
            ("left" | "right", false) if logical == "left" => self.previous(cx),
            ("left" | "right", false) => self.next(cx),
            ("+" | "=", _) => self.zoom_in(cx),
            ("-", false) => self.zoom_out(cx),
            ("0", false) => self.actual_size(cx),
            _ => return false,
        }
        true
    }
}

impl LightboxState {
    /// A strip's images on screen, laid out down the stage.
    fn render_strip(&self, cx: &mut Context<Self>) -> AnyElement {
        let sizes = self.strip_sizes();
        let (tops, _) = Self::strip_tops(&sizes);
        let widest = sizes
            .iter()
            .map(|image| image.width)
            .fold(px(0.), |a, b| a.max(b));
        let column = (
            (self.stage.x - widest) / 2. + self.pan.x,
            (self.stage.x + widest) / 2. + self.pan.x,
        );
        let origin = self.stage_origin;
        let pages = div()
            .size_full()
            .relative()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui_kit::MouseDownEvent, _, _| {
                    // The column of images, gaps included, is the picture:
                    // only a press beside it is on the backdrop.
                    let x = event.position.x - origin.x;
                    if x >= column.0 && x <= column.1 {
                        this.press_inside = true;
                    }
                }),
            )
            .children(self.visible.clone().filter_map(|index| {
                let (image, at) = (self.images.get(index)?, sizes.get(index)?);
                Some(
                    div()
                        .absolute()
                        .left((self.stage.x - at.width) / 2. + self.pan.x)
                        .top(tops[index] - self.scroll)
                        .w(at.width)
                        .h(at.height)
                        .child(
                            super::theme::primitives::image(image.source.clone())
                                .size_full()
                                .object_fit(ObjectFit::Contain),
                        ),
                )
            }));
        let name = self
            .current()
            .map(|image| image.name.clone())
            .unwrap_or_default();
        match &self.context_menu {
            Some(menu) => Menu::new(&menu.state, name)
                .context_area(pages)
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(self.stage.x)
                .h(self.stage.y)
                .into_any_element(),
            None => pages.into_any_element(),
        }
    }
}

impl Render for LightboxState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let id = ElementId::from(("lightbox", cx.entity_id()));
        // The window's content, which is less than its surface where the
        // window draws its own shadow and border.
        let content = window_content(window);
        let bar = theme.space(BAR);
        self.stage = point(content.size.width, (content.size.height - bar).max(px(0.)));
        self.stage_origin = point(content.origin.x, content.origin.y + bar);
        let strip = self.strip();
        if strip {
            // A stage of another size (the first render, or a resized
            // window) lays the images out again at the reader's place.
            if self.stage != self.laid_out {
                self.scroll_to_place();
            }
            self.sync_strip(cx);
        } else {
            // An image of unknown size takes its decoded picture's, once
            // loaded: its fit, and the zoom measured against it.
            if let Some(image) = self.images.get_mut(self.index)
                && image.size.is_none()
            {
                image.size = decoded_size(&image.source, window, cx);
            }
            // Fitted, an image stays fitted to the window's new size;
            // zoomed, it keeps its percentage.
            let chosen = (self.zoom > 1.).then(|| self.known_zoom()).flatten();
            let fit = self.fitted();
            if fit != self.fit {
                let previous = self.zoom;
                self.fit = fit;
                if let Some(zoom) = chosen
                    && let Some(scale) = self.fit_scale()
                {
                    self.zoom = (zoom / scale).clamp(1., self.max_fitted_zoom());
                    self.pan *= self.zoom / previous;
                }
            }
            self.clamp_pan();
        }
        let strip_pages = strip.then(|| self.render_strip(cx));
        let white = hsla(0., 0., 1., 1.);
        let count = self.images.len();
        let current = self.current().cloned();
        let zoom = self.zoom;
        let dir = theme.direction;
        let previous_label = locale::text(cx, UiText::PreviousImage);
        let next_label = locale::text(cx, UiText::NextImage);
        let icon_button = |id: ElementId, label: SharedString, icon: LucideIcon| {
            Button::new(id)
                .size(ButtonSize::Icon)
                .variant(ButtonVariant::Ghost)
                .aria_label(label)
                .child(lucide(icon).size(theme.space(4.5)).text_color(white))
        };
        let side = |button: Button| {
            div()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, _| this.press_inside = true),
                )
                .absolute()
                .top_1_2()
                .mt(-theme.space(5.))
                .size(theme.space(10.))
                .rounded_full()
                .bg(hsla(0., 0., 0., 0.5))
                .flex()
                .items_center()
                .justify_center()
                .child(button)
        };

        div()
            .id((id.clone(), "stage"))
            .relative()
            .capture_any_mouse_down({
                let lightbox = cx.entity();
                move |event, window, cx| {
                    super::theme::primitives::press::reset(cx);
                    // Before the picture's context area opens its menu.
                    if event.button == MouseButton::Right {
                        Self::fill_context_menu(&lightbox, window, cx);
                    }
                }
            })
            // Shift+F10 on the focused picture opens the menu too: fill it
            // first, for the image shown now.
            .capture_key_down({
                let lightbox = cx.entity();
                move |event, window, cx| {
                    let keystroke = &event.keystroke;
                    if keystroke.key == "f10" && keystroke.modifiers.shift {
                        Self::fill_context_menu(&lightbox, window, cx);
                    }
                }
            })
            .w(self.stage.x)
            .h(self.stage.y)
            .overflow_hidden()
            .when(zoom > 1. && !strip, |stage| {
                stage.cursor(if self.drag.is_some() {
                    gpui_kit::CursorStyle::ClosedHand
                } else {
                    gpui_kit::CursorStyle::OpenHand
                })
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui_kit::MouseDownEvent, _, cx| {
                    // The image and the controls mark their presses first.
                    this.press(event.position);
                    if this.drag.is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(
                cx.listener(|this, event: &gpui_kit::MouseMoveEvent, _, cx| {
                    if this.press_origin.is_none() && this.drag.is_none() {
                        return;
                    }
                    if event.pressed_button != Some(MouseButton::Left) {
                        this.press_origin = None;
                        if this.drag.take().is_some() {
                            cx.notify();
                        }
                        return;
                    }
                    this.drag_to(event.position, cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.drag = None;
                    cx.notify();
                }),
            )
            .on_scroll(
                cx.listener(|this, event: &gpui_kit::ScrollEvent, window, cx| {
                    cx.stop_propagation();
                    let zooms = |delta: Pixels| (1. + f32::from(delta) * 0.004).clamp(0.5, 2.);
                    if !this.strip() {
                        let delta = event.delta.pixel_delta(px(16.)).y;
                        return this.set_fitted_zoom(this.zoom * zooms(delta), cx);
                    }
                    // A strip scrolls as any document does; Ctrl or Cmd
                    // with the wheel zooms at the pointer.
                    if event.modifiers.control || event.modifiers.platform {
                        let delta = event.delta.pixel_delta(px(16.)).y;
                        let anchor = event.position - this.stage_origin;
                        return this.zoom_strip_at(this.zoom * zooms(delta), anchor, cx);
                    }
                    let delta = event.delta.pixel_delta(window.line_height());
                    this.pan.x += delta.x;
                    this.scroll_by(-delta.y, cx);
                }),
            )
            .on_click(
                cx.listener(|this, event: &gpui_kit::ClickEvent, window, cx| {
                    // A click on a control, such as a double-click on Next
                    // to go two images on, is the control's alone: it
                    // neither closes the viewer nor zooms.
                    if super::theme::primitives::press::claimed(cx) {
                        this.backdrop_press = false;
                        return;
                    }
                    // A click on the dark area around the image closes the
                    // viewer, as in every image viewer, zoomed or not.
                    if this.take_backdrop_click() {
                        if let Some(dialog) = this.dialog.clone() {
                            dialog.close(window, cx);
                        }
                        return;
                    }
                    // Double-click goes between fitted and 100% for a
                    // picture shrunk to fit, and between fitted and 2×
                    // for one that fits.
                    if event.click_count() == 2 && !this.strip() {
                        if this.zoom > 1. {
                            this.reset_zoom(cx);
                        } else if this.shrunk_to_fit() {
                            this.actual_size(cx);
                        } else {
                            this.set_fitted_zoom(2., cx);
                        }
                    }
                }),
            )
            .children(strip_pages)
            .when_some(current.clone().filter(|_| !strip), |stage, image| {
                let width = self.fit.x * zoom;
                let height = self.fit.y * zoom;
                let (left, top) = (
                    (self.stage.x - width) / 2. + self.pan.x,
                    (self.stage.y - height) / 2. + self.pan.y,
                );
                let picture = div()
                    .size_full()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| this.press_inside = true),
                    )
                    .child(
                        super::theme::primitives::image(image.source.clone())
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    );
                match &self.context_menu {
                    // The menu's area is the picture; the stage fills it for
                    // the image shown just before it opens.
                    Some(menu) => stage.child(
                        Menu::new(&menu.state, image.name.clone())
                            .context_area(picture)
                            .absolute()
                            .left(left)
                            .top(top)
                            .w(width)
                            .h(height),
                    ),
                    None => stage.child(
                        div()
                            .absolute()
                            .left(left)
                            .top(top)
                            .w(width)
                            .h(height)
                            .child(picture),
                    ),
                }
            })
            .when(count > 1 && !strip, |stage| {
                stage
                    .child(
                        side(
                            icon_button(
                                (id.clone(), "previous").into(),
                                previous_label,
                                dir.icon(false, LucideIcon::ChevronLeft, LucideIcon::ChevronRight),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.previous(cx))),
                        )
                        .inset_start(dir, theme.space(4.)),
                    )
                    .child(
                        side(
                            icon_button(
                                (id.clone(), "next").into(),
                                next_label,
                                dir.icon(true, LucideIcon::ChevronLeft, LucideIcon::ChevronRight),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.next(cx))),
                        )
                        .inset_end(dir, theme.space(4.)),
                    )
            })
    }
}

/// The size of an image's decoded picture, in image pixels, once it is
/// loaded: what an image given no size is measured against.
fn decoded_size(source: &ImageSource, window: &mut Window, cx: &mut App) -> Option<Size<Pixels>> {
    let data = match source {
        ImageSource::Render(data) => data.clone(),
        ImageSource::Resource(resource) => window
            .use_asset::<gpui_kit::ImgResourceLoader>(resource, cx)?
            .ok()?,
        ImageSource::Custom(load) => load(window, cx)?.ok()?,
        // Decoded inside GPUI, out of reach: shown fitted, with no
        // percentage.
        ImageSource::Image(_) => return None,
    };
    let pixels = data.size(0);
    (pixels.width.0 > 0 && pixels.height.0 > 0)
        .then(|| size(px(pixels.width.0 as f32), px(pixels.height.0 as f32)))
}

/// What the zoom percentage in the bar switches to.
#[derive(Clone, Copy)]
enum ZoomToggle {
    /// Nothing: one image that fits at 100% or less. It is a status.
    None,
    /// A strip, between 100% and the stage's width; whether it is at 100%.
    Width(bool),
    /// One image shrunk to fit, between fitted and 100%; whether at 100%.
    Window(bool),
}

/// The zoom in the bar: its percentage, as a status, or a button that
/// switches between 100% and fitting (see [`ZoomToggle`]). An image whose
/// size isn't known yet shows no percentage rather than a wrong one.
fn zoom_label(
    id: ElementId,
    zoom: Option<f32>,
    toggle: ZoomToggle,
    state: &Entity<LightboxState>,
    theme: &UiTheme,
    cx: &App,
) -> AnyElement {
    let Some(zoom) = zoom else {
        return div().w(theme.space(12.)).into_any_element();
    };
    let percent = (zoom * 100.).round() as u32;
    let (name, tip) = match toggle {
        ZoomToggle::None => {
            return div()
                .id(id)
                .role(Role::Status)
                .aria_label(locale::text(cx, UiText::Zoom(percent)))
                .w(theme.space(12.))
                .text_center()
                .text_size(theme.text(13.))
                .child(format!("{percent}%"))
                .into_any_element();
        }
        ZoomToggle::Width(true) => (UiText::ZoomFitWidth(percent), UiText::FitWidth),
        ZoomToggle::Window(true) => (UiText::ZoomFitWindow(percent), UiText::FitWindow),
        ZoomToggle::Width(false) | ZoomToggle::Window(false) => {
            (UiText::ZoomActualSize(percent), UiText::ActualSize)
        }
    };
    let tip = locale::text(cx, tip);
    let state = state.clone();
    div()
        .flex_none()
        .anchored_tooltip(move |_, cx| text_tooltip(tip.clone(), cx))
        .child(
            Button::new(id)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .aria_label(locale::text(cx, name))
                .style_with({
                    let width = theme.space(14.);
                    let size = theme.text(13.);
                    move |base| {
                        base.min_w(width)
                            .justify_center()
                            .text_size(size)
                            .text_color(hsla(0., 0., 1., 1.))
                    }
                })
                .child(format!("{percent}%"))
                .on_click(move |_, _, cx| {
                    state.update(cx, |state, cx| state.toggle_actual_size(cx))
                }),
        )
        .into_any_element()
}

/// A full-window lightbox opened and closed with `handle`.
///
/// Keep it mounted while closed, like `dialog`. Toolbar `actions` render
/// before the close button, such as a download or open-in-browser button.
/// Escape, the close button and a click on the dark area around the image
/// close it; focus returns to where it was. Opening it focuses the picture
/// when it has a context menu, so Shift+F10 opens that menu at once; Tab
/// stays inside the viewer.
pub fn lightbox(
    id: impl Into<ElementId>,
    handle: &DialogHandle,
    state: &Entity<LightboxState>,
    actions: impl IntoIterator<Item = AnyElement>,
    window: &mut Window,
    cx: &mut App,
) -> Dialog {
    let id = id.into();
    let theme = UiTheme::read(cx).clone();
    let open = handle.is_open();
    let focus = modal_focus::prepare(id.clone(), open, window, cx);
    let scope = modal_focus::ModalFocus::new(id.clone());
    // A newly opened viewer puts focus on the picture, inside the popup, so
    // closing it still returns focus to where it was.
    let picture = state.update(cx, |state, cx| {
        let opened = open && !state.open;
        state.open = open;
        opened
            .then_some(state.context_menu.as_ref())
            .flatten()
            .map(|menu| menu.state.read(cx).trigger_focus())
    });
    if let Some(picture) = picture {
        picture.focus(window, cx);
    }
    let name = state
        .read(cx)
        .current()
        .map(|image| image.name.clone())
        .unwrap_or_else(|| locale::text(cx, UiText::Image));
    let dir = theme.direction;
    let position = locale::text(
        cx,
        UiText::Position {
            index: state.read(cx).index() + 1,
            count: state.read(cx).images().len(),
        },
    );
    let close = handle.clone();
    let escape = handle.clone();
    state.update(cx, |state, _| state.dialog = Some(handle.clone()));
    let (current, count, zoom, toggle) = {
        let state = state.read(cx);
        let actual = state.at_actual_size();
        let toggle = if state.strip() {
            ZoomToggle::Width(actual)
        } else if state.shrunk_to_fit() || !actual {
            // One that fits at 100% has somewhere to go once it is zoomed.
            ZoomToggle::Window(actual)
        } else {
            ZoomToggle::None
        };
        (
            state.current().cloned(),
            state.images().len(),
            state.known_zoom(),
            toggle,
        )
    };
    let white = hsla(0., 0., 1., 1.);
    let dim = hsla(0., 0., 1., 0.7);
    let icon_button = |id: ElementId, label: SharedString, icon: LucideIcon| {
        Button::new(id)
            .size(ButtonSize::Icon)
            .variant(ButtonVariant::Ghost)
            .aria_label(label)
            .child(lucide(icon).size(theme.space(4.5)).text_color(white))
    };
    let zoom_out_label = locale::text(cx, UiText::ZoomOut);
    let zoom_in_label = locale::text(cx, UiText::ZoomIn);
    let close_label = locale::text(cx, UiText::Close);
    let viewer_label = locale::text(cx, UiText::ImageViewer(name.clone()));
    let zoom_out = state.clone();
    let zoom_in = state.clone();
    let top = div()
        .id((id.clone(), "bar"))
        .flex_none()
        .h(theme.space(BAR))
        .flex_row_in(dir)
        .items_center()
        .gap(theme.space(2.))
        .px(theme.space(4.))
        // Clear of macOS's traffic lights, which sit over the window's
        // top left whatever covers it.
        .pl(theme.space(4.) + traffic_light_inset(window))
        .text_color(white)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .when_some(current, |title, image| {
                    title
                        .child(
                            div()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .child(image.name),
                        )
                        .children(image.caption.map(|caption| {
                            div()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .text_size(theme.text(12.))
                                .text_color(dim)
                                .child(caption)
                        }))
                }),
        )
        .when(count > 1, |top| {
            top.child(
                div()
                    .text_color(dim)
                    .text_size(theme.text(13.))
                    .margin_end(dir, theme.space(2.))
                    .child(position),
            )
        })
        .child(
            icon_button(
                (id.clone(), "zoom-out").into(),
                zoom_out_label,
                LucideIcon::ZoomOut,
            )
            .on_click(move |_, _, cx| zoom_out.update(cx, |state, cx| state.zoom_out(cx))),
        )
        .child(zoom_label(
            (id.clone(), "zoom").into(),
            zoom,
            toggle,
            state,
            &theme,
            cx,
        ))
        .child(
            icon_button(
                (id.clone(), "zoom-in").into(),
                zoom_in_label,
                LucideIcon::ZoomIn,
            )
            .on_click(move |_, _, cx| zoom_in.update(cx, |state, cx| state.zoom_in(cx))),
        )
        .children(actions)
        .child(
            icon_button((id.clone(), "close").into(), close_label, LucideIcon::X)
                .on_click(move |_, window, cx| close.close(window, cx)),
        );
    // The bar moves the window as a title bar does: the viewer covers the
    // window's own title area.
    let top = window_drag_area((id.clone(), "drag"), top, window, cx);
    let content = window_content(window);
    let corners = gpui_kit::component::window_corner_radii(window, cx);
    let key_state = state.clone();
    // Escape is an action in the lightbox's own key context, so an app's
    // Escape shortcut around it doesn't swallow the key.
    let popup = dismiss::on_escape(scope.trap(div(), true), move |window, cx| {
        escape.close(window, cx);
        true
    })
    .id(id.clone())
    .role(Role::Dialog)
    .aria_label(viewer_label)
    .track_focus(&focus)
    // Over the window's content, not its shadow: a client-decorated
    // window's frame would cut off what lies in it.
    .absolute()
    .left(content.origin.x)
    .top(content.origin.y)
    .w(content.size.width)
    .h(content.size.height)
    .occlude()
    .on_key_down(move |event, _, cx| {
        if key_state.update(cx, |state, cx| state.handle_key(event, cx)) {
            cx.stop_propagation();
        }
    })
    .flex()
    .flex_col()
    .font_family(theme.fonts.body.clone())
    .text_size(theme.text(14.))
    .child(scope.boundary(false))
    .child(scope.boundary(true))
    .child(top)
    .child(state.clone());
    Dialog::new(cx)
        .handle(handle.clone())
        .close_on_escape(false)
        .close_on_backdrop_press(false)
        .backdrop(
            div()
                .absolute()
                .left(content.origin.x)
                .top(content.origin.y)
                .w(content.size.width)
                .h(content.size.height)
                // Rounded as the window's frame is.
                .rounded_tl(corners.top_left)
                .rounded_tr(corners.top_right)
                .rounded_bl(corners.bottom_left)
                .rounded_br(corners.bottom_right)
                .bg(hsla(0., 0., 0., 0.92))
                .occlude(),
        )
        .popup(popup)
}

#[cfg(test)]
mod tests {
    use super::{LightboxImage, LightboxState, MAX_ZOOM};
    use gpui_kit::{AppContext as _, Point, TestAppContext, point, px};

    #[gpui_kit::test]
    fn zoom_and_pan_stay_within_the_image(cx: &mut TestAppContext) {
        let state = cx.new(|_| {
            LightboxState::new([
                LightboxImage::new("a.png", "a.png"),
                LightboxImage::new("b.png", "b.png"),
            ])
        });
        state.update(cx, |state, cx| {
            // At the fitted size the image cannot move.
            state.pan_by(point(px(100.), px(0.)), cx);
            assert_eq!(state.pan(), point(px(0.), px(0.)));
            state.set_zoom(2., cx);
            // The default stage is 800×600, so a 2× image moves 400×300 at most.
            state.pan_by(point(px(1000.), px(-50.)), cx);
            assert_eq!(state.pan(), point(px(400.), px(-50.)));
            state.set_zoom(100., cx);
            assert_eq!(state.zoom(), MAX_ZOOM);
            state.next(cx);
            assert_eq!((state.index(), state.zoom()), (1, 1.));
            state.next(cx);
            assert_eq!(state.index(), 0);
            state.previous(cx);
            assert_eq!(state.index(), 1);
        });
    }

    gpui_kit::actions!(lightbox_test, [MarkRead]);

    struct App {
        handle: super::DialogHandle,
        state: gpui_kit::Entity<LightboxState>,
        marked: bool,
    }

    impl gpui_kit::Render for App {
        fn render(
            &mut self,
            window: &mut gpui_kit::Window,
            cx: &mut gpui_kit::Context<Self>,
        ) -> impl gpui_kit::IntoElement {
            use gpui_kit::{InteractiveElement as _, ParentElement as _, Styled as _};
            gpui_kit::div()
                .key_context("App")
                .size_full()
                .on_action(cx.listener(|this, _: &MarkRead, _, _| this.marked = true))
                .child(super::lightbox(
                    "viewer",
                    &self.handle,
                    &self.state,
                    [],
                    window,
                    cx,
                ))
        }
    }

    #[gpui_kit::test]
    fn escape_closes_it_inside_an_app_escape_shortcut(cx: &mut TestAppContext) {
        cx.update(|cx| {
            super::super::theme::init(cx);
            // An app shortcut on Escape around the viewer, like "mark read".
            cx.bind_keys([gpui_kit::KeyBinding::new("escape", MarkRead, Some("App"))]);
        });
        let (app, cx) = cx.add_window_view(|_, cx| App {
            handle: super::DialogHandle::new(false),
            state: cx.new(|_| LightboxState::new([LightboxImage::new("a.png", "a.png")])),
            marked: false,
        });
        cx.update(|window, cx| {
            window.activate_window();
            window.draw(cx).clear(cx);
            let handle = app.read(cx).handle.clone();
            handle.open(window, cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(app.read_with(cx, |app, _| app.handle.is_open()));
        cx.simulate_keystrokes("escape");
        cx.update(|window, cx| window.draw(cx).clear(cx));
        app.read_with(cx, |app, _| {
            assert!(!app.handle.is_open(), "Escape closes the viewer");
            assert!(!app.marked, "the app's shortcut doesn't run");
        });
    }

    #[gpui_kit::test]
    fn small_images_keep_their_natural_size(cx: &mut TestAppContext) {
        let state = cx.new(|_| {
            LightboxState::new([
                LightboxImage::new("small.png", "small.png").dimensions(400, 200),
                LightboxImage::new("large.png", "large.png").dimensions(3200, 1200),
                LightboxImage::new("unknown.png", "unknown.png"),
            ])
        });
        state.update(cx, |state, cx| {
            // The default stage is 800×600.
            assert_eq!(state.fitted(), point(px(400.), px(200.)));
            // A large one fits inside the margin: 656×552 of the stage.
            state.next(cx);
            assert_eq!(state.fitted(), point(px(656.), px(246.)));
            state.next(cx);
            assert_eq!(state.fitted(), point(px(656.), px(552.)));
        });
    }

    #[gpui_kit::test]
    fn a_press_on_the_backdrop_closes_unless_it_drags(cx: &mut TestAppContext) {
        let state = cx.new(|_| LightboxState::new([LightboxImage::new("a.png", "a.png")]));
        state.update(cx, |state, cx| {
            state.press(point(px(10.), px(10.)));
            assert!(state.take_backdrop_click());
            // A click without a new backdrop press doesn't close.
            assert!(!state.take_backdrop_click());
            // Zoomed, a click beside the image still closes.
            state.set_zoom(2., cx);
            state.press(point(px(10.), px(10.)));
            state.drag_to(point(px(12.), px(11.)), cx);
            assert!(state.take_backdrop_click());
            // A drag from there pans instead.
            state.press(point(px(10.), px(10.)));
            state.drag_to(point(px(40.), px(10.)), cx);
            assert!(!state.take_backdrop_click());
            // A press on the image never closes.
            state.press_inside = true;
            state.press(point(px(400.), px(300.)));
            assert!(!state.take_backdrop_click());
        });
    }

    /// Presses `label` twice within the double-click interval, as a
    /// platform reports them: the second press and release say so.
    fn double_click(cx: &mut gpui_kit::VisualTestContext, label: &str) {
        use gpui_kit::{
            Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, test::TestQueryExt as _,
        };
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let at = cx
            .update(|window, _| window.find_by_label(label))
            .bounds()
            .center();
        for click_count in [1, 2] {
            cx.simulate_event(MouseDownEvent {
                position: at,
                modifiers: Modifiers::none(),
                button: MouseButton::Left,
                click_count,
                first_mouse: false,
            });
            cx.simulate_event(MouseUpEvent {
                position: at,
                modifiers: Modifiers::none(),
                button: MouseButton::Left,
                click_count,
            });
        }
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// The application's menu opens on a right-click on the image and, from
    /// the keyboard, on Shift+F10 as soon as the viewer opens, always
    /// filled for the image shown: a right-click doesn't close the viewer or
    /// count as a click beside the image, and after a right-click on one
    /// image, the next image's Shift+F10 offers and runs that image's
    /// entries. Tab goes round the viewer's controls and back to the picture
    /// without leaving the viewer.
    #[gpui_kit::test]
    fn the_apps_menu_opens_for_the_image_shown_from_pointer_and_keyboard(cx: &mut TestAppContext) {
        use gpui_kit::{
            Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, test::TestQueryExt as _,
        };
        use std::{cell::RefCell, rc::Rc};
        cx.update(super::super::theme::init);
        let (app, cx) = cx.add_window_view(|_, cx| App {
            handle: super::DialogHandle::new(false),
            state: cx.new(|_| {
                LightboxState::new(
                    ["a.png", "b.png"]
                        .map(|name| LightboxImage::new(name, name).dimensions(100, 100)),
                )
            }),
            marked: false,
        });
        let copied: Rc<RefCell<Vec<String>>> = Rc::default();
        let state = app.read_with(cx, |app, _| app.state.clone());
        {
            let copied = copied.clone();
            state.update(cx, move |state, cx| {
                state.set_context_menu(
                    move |index, image, _, _| {
                        let (copied, name) = (copied.clone(), image.name.to_string());
                        vec![
                            super::MenuItem::new(("copy", index), format!("Copy {name}"))
                                .on_click(move |_, _, _| copied.borrow_mut().push(name.clone())),
                        ]
                    },
                    cx,
                )
            });
        }
        cx.update(|window, cx| {
            window.activate_window();
            window.draw(cx).clear(cx);
            let handle = app.read(cx).handle.clone();
            handle.open(window, cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let menu = state.read_with(cx, |state, _| state.context_menu_state().cloned().unwrap());
        let is_open =
            |cx: &mut gpui_kit::VisualTestContext| menu.read_with(cx, |menu, _| menu.is_open());
        let shown = |cx: &mut gpui_kit::VisualTestContext, label: &str| {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.update(|window, _| window.find_all_by_label(label).len()) > 0
        };
        let picture = menu.read_with(cx, |menu, _| menu.trigger_focus());
        let on_picture = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|window, _| picture.is_focused(window))
        };
        assert!(on_picture(cx), "opening the viewer focuses the picture");

        // Shift+F10 right after opening: the menu has a's entries.
        cx.simulate_keystrokes("shift-f10");
        assert!(
            is_open(cx) && shown(cx, "Copy a.png"),
            "Shift+F10 opens a's menu"
        );
        cx.simulate_keystrokes("escape");
        assert!(!is_open(cx));
        assert!(
            app.read_with(cx, |app, _| app.handle.is_open()),
            "Escape closes the menu, not the viewer"
        );
        assert!(on_picture(cx), "focus is back on the picture");

        // Tab goes round the controls (zoom out, zoom in, close, the
        // picture, previous, next) and comes back to the picture.
        for _ in 0..6 {
            cx.simulate_keystrokes("tab");
            cx.update(|window, cx| window.draw(cx).clear(cx));
            assert!(
                cx.update(|window, cx| window.focused(cx).is_some()),
                "Tab stays in the viewer"
            );
        }
        assert!(on_picture(cx), "Tab comes back round to the picture");

        // A right-click on a: its menu, and the viewer stays open.
        let viewport = cx.update(|window, _| window.viewport_size());
        let center = point(viewport.width / 2., viewport.height / 2.);
        cx.simulate_event(MouseDownEvent {
            position: center,
            modifiers: Modifiers::none(),
            button: MouseButton::Right,
            click_count: 1,
            first_mouse: false,
        });
        cx.simulate_event(MouseUpEvent {
            position: center,
            modifiers: Modifiers::none(),
            button: MouseButton::Right,
            click_count: 1,
        });
        assert!(
            is_open(cx) && shown(cx, "Copy a.png"),
            "the right-click opens a's menu"
        );
        assert!(
            app.read_with(cx, |app, _| app.handle.is_open()),
            "a right-click doesn't close the viewer"
        );
        cx.simulate_keystrokes("escape");
        assert!(!is_open(cx));

        // On to b with the arrow key: the picture keeps focus, and Shift+F10
        // offers b's entries, not a's, and runs them on b.
        assert!(on_picture(cx));
        cx.simulate_keystrokes("right");
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(state.read_with(cx, |state, _| state.index()), 1);
        assert!(on_picture(cx), "the next image keeps the picture focused");
        cx.simulate_keystrokes("shift-f10");
        assert!(is_open(cx), "Shift+F10 opens b's menu");
        assert!(shown(cx, "Copy b.png") && !shown(cx, "Copy a.png"));
        let entry = cx
            .update(|window, _| window.find_by_label("Copy b.png"))
            .bounds()
            .center();
        cx.simulate_click(entry, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(*copied.borrow(), ["b.png"], "the entry ran for b");
        assert!(app.read_with(cx, |app, _| app.handle.is_open()));
    }

    #[gpui_kit::test]
    fn a_double_click_on_a_control_is_two_clicks_of_it(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let (app, cx) = cx.add_window_view(|_, cx| App {
            handle: super::DialogHandle::new(false),
            state: cx.new(|_| {
                LightboxState::new(
                    ["a.png", "b.png", "c.png", "d.png"]
                        .map(|name| LightboxImage::new(name, name).dimensions(100, 100)),
                )
            }),
            marked: false,
        });
        cx.update(|window, cx| {
            window.activate_window();
            window.draw(cx).clear(cx);
            let handle = app.read(cx).handle.clone();
            handle.open(window, cx);
        });
        cx.run_until_parked();
        let state = app.read_with(cx, |app, _| app.state.clone());
        let read = |cx: &mut gpui_kit::VisualTestContext| {
            state.read_with(cx, |state, _| (state.index(), state.zoom()))
        };
        double_click(cx, "Next image");
        assert_eq!(read(cx), (2, 1.), "Next twice, and no zoom");
        double_click(cx, "Previous image");
        assert_eq!(read(cx), (0, 1.), "Previous twice, and no zoom");
        double_click(cx, "Zoom in");
        assert_eq!(read(cx), (0, 1.25), "Zoom in twice: 110%, then 125%");
        double_click(cx, "Zoom out");
        assert_eq!(read(cx), (0, 1.), "Zoom out twice");
        assert!(
            app.read_with(cx, |app, _| app.handle.is_open()),
            "no control's click closed the viewer"
        );
        let height = cx.update(|window, _| window.viewport_size().height);
        cx.simulate_click(
            point(px(20.), height - px(20.)),
            gpui_kit::Modifiers::none(),
        );
        cx.run_until_parked();
        assert!(!app.read_with(cx, |app, _| app.handle.is_open()));
    }

    /// A strip of `count` letter-sized pages, open in a test window.
    fn open_strip(
        cx: &mut TestAppContext,
        count: usize,
    ) -> (
        gpui_kit::Entity<LightboxState>,
        &mut gpui_kit::VisualTestContext,
    ) {
        cx.update(super::super::theme::init);
        let (app, cx) = cx.add_window_view(|_, cx| App {
            handle: super::DialogHandle::new(false),
            state: cx.new(|cx| {
                let mut state = LightboxState::new((0..count).map(|page| {
                    LightboxImage::new(format!("page-{page}.png"), "notes.pdf")
                        .dimensions(816, 1056)
                }));
                state.set_layout(super::LightboxLayout::Strip, cx);
                state
            }),
            marked: false,
        });
        cx.update(|window, cx| {
            window.activate_window();
            window.draw(cx).clear(cx);
            let handle = app.read(cx).handle.clone();
            handle.open(window, cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let state = app.read_with(cx, |app, _| app.state.clone());
        (state, cx)
    }

    fn wheel(
        cx: &mut gpui_kit::VisualTestContext,
        delta: gpui_kit::ScrollDelta,
        modifiers: gpui_kit::Modifiers,
    ) {
        let viewport = cx.update(|window, _| window.viewport_size());
        cx.simulate_event(gpui_kit::ScrollEvent {
            position: point(viewport.width / 2., viewport.height / 2.),
            delta,
            modifiers,
            ..Default::default()
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// The wheel and the trackpad scroll a strip by what they report, a
    /// line or a few pixels, never a whole page, and never zoom.
    #[gpui_kit::test]
    fn a_strip_scrolls_by_the_wheels_own_amount(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, ScrollDelta};
        let (state, cx) = open_strip(cx, 5);
        let read = |cx: &mut gpui_kit::VisualTestContext| {
            state.read_with(cx, |state, _| (state.scroll(), state.zoom(), state.index()))
        };
        // A wide test window: the strip opens at its most, 125%.
        assert_eq!(read(cx), (px(0.), super::STRIP_OPEN_MAX, 0));
        let page = state.read_with(cx, |state, _| state.drawn_size(0).unwrap().height);
        wheel(
            cx,
            ScrollDelta::Pixels(point(px(0.), px(-40.))),
            Modifiers::none(),
        );
        assert_eq!(
            read(cx),
            (px(40.), super::STRIP_OPEN_MAX, 0),
            "a trackpad's 40 px scroll 40 px"
        );
        let line = cx.update(|window, _| window.line_height());
        wheel(cx, ScrollDelta::Lines(point(0., -1.)), Modifiers::none());
        assert_eq!(
            read(cx),
            (px(40.) + line, super::STRIP_OPEN_MAX, 0),
            "a wheel's line scrolls a line"
        );
        assert!(line < page / 4., "a line is far less than a page");
        wheel(
            cx,
            ScrollDelta::Pixels(point(px(0.), px(100.))),
            Modifiers::none(),
        );
        assert_eq!(read(cx).0, px(0.), "it stops at the top");
    }

    /// Ctrl with the wheel zooms a strip at the pointer: the point of the
    /// page under it stays there.
    #[gpui_kit::test]
    fn ctrl_and_the_wheel_zoom_a_strip_at_the_pointer(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, ScrollDelta};
        let (state, cx) = open_strip(cx, 5);
        wheel(
            cx,
            ScrollDelta::Pixels(point(px(0.), px(-300.))),
            Modifiers::none(),
        );
        // The strip's point under the pointer (the middle of the stage), as
        // page and fraction of its height.
        let under = |cx: &mut gpui_kit::VisualTestContext| {
            state.read_with(cx, |state, _| {
                let sizes = state.strip_sizes();
                let (tops, _) = LightboxState::strip_tops(&sizes);
                let y = state.scroll() + state.stage_center().y;
                let page = tops.iter().rposition(|top| *top <= y).unwrap();
                (page, (y - tops[page]) / sizes[page].height)
            })
        };
        let before = under(cx);
        let opened = state.read_with(cx, |state, _| state.zoom());
        wheel(
            cx,
            ScrollDelta::Pixels(point(px(0.), px(40.))),
            Modifiers::control(),
        );
        let zoom = state.read_with(cx, |state, _| state.zoom());
        assert!(zoom > opened, "Ctrl and the wheel zoom in, to {zoom}");
        // Smoothly: not to one of the buttons' round steps.
        assert!(
            !super::ZOOM_STEPS
                .iter()
                .any(|step| (step - zoom).abs() < 0.001),
            "{zoom}"
        );
        let after = under(cx);
        assert_eq!(before.0, after.0, "the same page stays under the pointer");
        assert!((before.1 - after.1).abs() < 0.01, "at the same place on it");
        let command = Modifiers {
            platform: true,
            ..Modifiers::none()
        };
        wheel(cx, ScrollDelta::Pixels(point(px(0.), px(-50.))), command);
        assert!(
            state.read_with(cx, |state, _| state.zoom()) < zoom,
            "and out"
        );
    }

    /// Right goes to the top of the next page and Left back, and "N of M"
    /// follows the page most in view as the strip scrolls.
    #[gpui_kit::test]
    fn right_goes_to_the_next_pages_top_and_the_count_follows(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, ScrollDelta};
        let (state, cx) = open_strip(cx, 5);
        let top_of = |cx: &mut gpui_kit::VisualTestContext, page: usize| {
            state.read_with(cx, |state, _| {
                LightboxState::strip_tops(&state.strip_sizes()).0[page] - super::STRIP_GAP
            })
        };
        let read = |cx: &mut gpui_kit::VisualTestContext| {
            state.read_with(cx, |state, _| (state.index(), state.scroll()))
        };
        cx.simulate_keystrokes("right");
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(read(cx), (1, top_of(cx, 1)), "Right: page 2's top");
        cx.simulate_keystrokes("right");
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(read(cx), (2, top_of(cx, 2)));
        cx.simulate_keystrokes("left");
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(read(cx), (1, top_of(cx, 1)), "Left: back to page 2's top");

        // Scrolling up most of a page shows page 1 most: the count says so.
        let page = state.read_with(cx, |state, _| state.drawn_size(0).unwrap().height);
        wheel(
            cx,
            ScrollDelta::Pixels(point(px(0.), page * 0.8)),
            Modifiers::none(),
        );
        assert_eq!(read(cx).0, 0, "page 1 is the one most in view");
        let visible = state.read_with(cx, |state, _| state.visible());
        assert_eq!(visible.start, 0, "page 1 is on screen");
        // Zoomed out, several pages are on screen at once.
        state.update(cx, |state, cx| state.set_zoom(super::MIN_STRIP_ZOOM, cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let visible = state.read_with(cx, |state, _| state.visible());
        assert!(visible.len() >= 2, "zoomed out, {visible:?} are on screen");
        state.update(cx, |state, cx| state.reset_zoom(cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        // Down scrolls a step, End goes to the end.
        let before = read(cx).1;
        cx.simulate_keystrokes("down");
        assert_eq!(read(cx).1, before + super::KEY_STEP);
        cx.simulate_keystrokes("end");
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(read(cx).0, 4, "End shows the last page");
    }

    /// One picture in a lightbox, open in a test window, after `setup`
    /// has had the window (for its decorations).
    fn open_picture(
        cx: &mut TestAppContext,
        setup: impl FnOnce(&mut gpui_kit::Window),
    ) -> (
        gpui_kit::Entity<LightboxState>,
        &mut gpui_kit::VisualTestContext,
    ) {
        cx.update(super::super::theme::init);
        let (app, cx) = cx.add_window_view(|_, cx| App {
            handle: super::DialogHandle::new(false),
            state: cx.new(|_| {
                LightboxState::new([LightboxImage::new("a.png", "a.png").dimensions(400, 300)])
            }),
            marked: false,
        });
        cx.update(|window, cx| {
            setup(window);
            window.activate_window();
            window.draw(cx).clear(cx);
            let handle = app.read(cx).handle.clone();
            handle.open(window, cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let state = app.read_with(cx, |app, _| app.state.clone());
        (state, cx)
    }

    /// A window that draws its own shadow and border (client-side
    /// decorations on Linux, floating) has its content inside them: the
    /// viewer lays its bar and stage there, not over the shadow, where the
    /// frame cut its title off. A window with none keeps the whole surface.
    #[gpui_kit::test]
    fn the_viewer_lies_inside_the_windows_own_frame(cx: &mut TestAppContext) {
        use gpui_kit::test::TestQueryExt as _;
        let inset = px(10.);
        let (state, cx) = open_picture(cx, |window| {
            window.set_client_inset(inset);
        });
        let handle = cx.update(|window, _| window.window_handle());
        cx.simulate_window_decorations_change(
            handle,
            gpui_kit::Decorations::Client {
                tiling: gpui_kit::Tiling::default(),
            },
        );
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        let viewport = cx.update(|window, _| window.viewport_size());
        let bar = cx.update(|_, cx| super::UiTheme::read(cx).space(super::BAR));
        // The shadow and the 1px border on every side.
        let edge = inset + px(1.);
        let (stage, origin) = state.read_with(cx, |state, _| (state.stage, state.stage_origin));
        assert_eq!(
            stage,
            point(
                viewport.width - edge * 2.,
                viewport.height - edge * 2. - bar
            )
        );
        assert_eq!(origin, point(edge, edge + bar));
        let close = cx.update(|window, _| window.find_by_label("Close").bounds());
        // The viewer's Close is the bar's last button, at its usual end
        // padding: the window's own controls, which client decorations
        // draw in the header, don't join it (a second ✕ would quit).
        let end = cx.update(|_, cx| super::UiTheme::read(cx).space(4.));
        assert_eq!(close.right(), viewport.width - edge - end, "{close:?}");
        assert!(
            close.top() >= edge,
            "the bar is inside the frame: {close:?}"
        );

        // Server-decorated, the content is the whole surface.
        cx.simulate_window_decorations_change(handle, gpui_kit::Decorations::Server);
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        let (stage, origin) = state.read_with(cx, |state, _| (state.stage, state.stage_origin));
        assert_eq!(stage, point(viewport.width, viewport.height - bar));
        assert_eq!(origin, point(px(0.), bar));
    }

    /// The viewer covers the window's title area, so its bar moves the
    /// window as a title bar does. The test window panics on the move.
    #[gpui_kit::test]
    #[should_panic(expected = "not implemented")]
    fn dragging_the_bar_moves_the_window(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, MouseButton};
        let (_, cx) = open_picture(cx, |_| {});
        let viewport = cx.update(|window, _| window.viewport_size());
        // The bar's empty middle, between the title and the buttons.
        let at = point(viewport.width / 2., px(20.));
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(
            at + point(px(40.), px(10.)),
            Some(MouseButton::Left),
            Modifiers::none(),
        );
    }

    /// A press on the bar that doesn't move, or a press on its buttons,
    /// stays a click: the viewer stays open and Close still closes it.
    #[gpui_kit::test]
    fn the_bars_buttons_still_click(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, test::TestQueryExt as _};
        let (_, cx) = open_picture(cx, |_| {});
        let viewport = cx.update(|window, _| window.viewport_size());
        cx.simulate_click(point(viewport.width / 2., px(20.)), Modifiers::none());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let close = cx.update(|window, _| window.find_by_label("Close").bounds().center());
        let zoom_in = cx.update(|window, _| window.find_by_label("Zoom in").bounds().center());
        cx.simulate_click(zoom_in, Modifiers::none());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_click(close, Modifiers::none());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.update(|window, _| window.try_find_by_label("Close").is_none()),
            "Close closed the viewer"
        );
    }

    fn letter_pages(count: usize) -> Vec<LightboxImage> {
        (0..count)
            .map(|page| {
                LightboxImage::new(format!("page-{page}.png"), "notes.pdf").dimensions(816, 1056)
            })
            .collect()
    }

    /// Opening a strip at page 4 before it has ever drawn lands on page
    /// 4's top once the real stage is known, and says nothing more: no
    /// `Change` from the first render.
    #[gpui_kit::test]
    fn a_strip_opened_at_a_page_lands_on_it(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};
        cx.update(super::super::theme::init);
        let (app, cx) = cx.add_window_view(|_, cx| App {
            handle: super::DialogHandle::new(false),
            state: cx.new(|cx| {
                let mut state = LightboxState::new([]);
                state.set_layout(super::LightboxLayout::Strip, cx);
                state.set_images(letter_pages(5), 3, cx);
                state
            }),
            marked: false,
        });
        let state = app.read_with(cx, |app, _| app.state.clone());
        let changes: Rc<RefCell<Vec<usize>>> = Rc::default();
        cx.update(|_, cx| {
            let changes = changes.clone();
            cx.subscribe(&state, move |_, event: &super::LightboxEvent, _| {
                let super::LightboxEvent::Change(index) = event;
                changes.borrow_mut().push(*index);
            })
            .detach();
        });
        cx.update(|window, cx| {
            window.activate_window();
            window.draw(cx).clear(cx);
            let handle = app.read(cx).handle.clone();
            handle.open(window, cx);
        });
        for _ in 0..2 {
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
        state.read_with(cx, |state, _| {
            assert_ne!(state.stage, point(px(800.), px(600.)), "the real stage");
            let top = LightboxState::strip_tops(&state.strip_sizes()).0[3] - super::STRIP_GAP;
            assert_eq!((state.index(), state.scroll()), (3, top), "page 4's top");
        });
        assert!(
            changes.borrow().is_empty(),
            "no Change: {:?}",
            changes.borrow()
        );
    }

    /// A resized window keeps the reader on the same image, at the same
    /// place on it.
    #[gpui_kit::test]
    fn resizing_keeps_the_readers_place(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, ScrollDelta};
        let (state, cx) = open_strip(cx, 5);
        let page = state.read_with(cx, |state, _| state.drawn_size(0).unwrap().height);
        // Into page 2, a third of the way down it.
        wheel(
            cx,
            ScrollDelta::Pixels(point(px(0.), -(page * 1.33))),
            Modifiers::none(),
        );
        let before = state.read_with(cx, |state, _| (state.index(), state.place));
        assert_eq!(before.0, 1);
        cx.simulate_resize(gpui_kit::size(px(900.), px(700.)));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        state.read_with(cx, |state, _| {
            let narrower = state.drawn_size(0).unwrap().height;
            assert!(narrower < page, "the pages are smaller now");
            assert_eq!(state.index(), before.0, "the same page");
            let (at, fraction) = state.place_at(state.scroll());
            assert_eq!(at, before.1.0);
            assert!(
                (fraction - before.1.1).abs() < 0.001,
                "the same place on it"
            );
        });
    }

    /// One image at a time, open over `images` in a window `width` by
    /// `height`.
    fn open_single(
        cx: &mut TestAppContext,
        images: Vec<LightboxImage>,
        width: f32,
        height: f32,
    ) -> (
        gpui_kit::Entity<LightboxState>,
        &mut gpui_kit::VisualTestContext,
    ) {
        let (state, cx) = open_picture(cx, |_| {});
        state.update(cx, |state, cx| state.set_images(images, 0, cx));
        resize(cx, width, height);
        (state, cx)
    }

    /// A decoded picture of `width` by `height`, given to the viewer with
    /// no size, as a linked image is.
    fn decoded(width: u32, height: u32) -> LightboxImage {
        let frame = image::Frame::new(image::RgbaImage::new(width, height));
        let render = std::sync::Arc::new(gpui_kit::RenderImage::new([frame]));
        LightboxImage::new(gpui_kit::ImageSource::Render(render), "linked.png")
    }

    fn redraw(cx: &mut gpui_kit::VisualTestContext) {
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

    fn click_label(cx: &mut gpui_kit::VisualTestContext, label: &str) {
        use gpui_kit::test::TestQueryExt as _;
        let at = cx.update(|window, _| window.find_by_label(label).bounds().center());
        cx.simulate_click(at, gpui_kit::Modifiers::none());
        redraw(cx);
    }

    fn has_label(cx: &mut gpui_kit::VisualTestContext, label: &str) -> bool {
        use gpui_kit::test::TestQueryExt as _;
        cx.update(|window, _| window.try_find_by_label(label).is_some())
    }

    /// The stage of a window `width` by `height`, and the fitted scale of
    /// a picture `natural` in it, inside the margins.
    fn fit_scale(
        cx: &mut gpui_kit::VisualTestContext,
        width: f32,
        height: f32,
        natural: (f32, f32),
    ) -> f32 {
        let bar = f32::from(cx.update(|_, cx| super::UiTheme::read(cx).space(super::BAR)));
        let area = (
            width - f32::from(super::MARGIN_X) * 2.,
            height - bar - f32::from(super::MARGIN_Y) * 2.,
        );
        (area.0 / natural.0).min(area.1 / natural.1).min(1.)
    }

    /// A large photo shrunk to the window says its real percentage, and
    /// its percentage, double-click and `0` go between fitted and 100%.
    /// Larger than its fit it pans, at any percentage; at its fit it
    /// doesn't.
    #[gpui_kit::test]
    fn a_large_photo_says_its_real_percentage(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, MouseButton};
        let photo = LightboxImage::new("photo.jpg", "photo.jpg").dimensions(4000, 3000);
        let (state, cx) = open_single(cx, vec![photo], 1200., 800.);
        let fit = fit_scale(cx, 1200., 800., (4000., 3000.));
        let zoom =
            |cx: &mut gpui_kit::VisualTestContext| state.read_with(cx, |state, _| state.zoom());
        assert!((zoom(cx) - fit).abs() < 1e-4, "{} {fit}", zoom(cx));
        let percent = (fit * 100.).round() as u32;
        click_label(cx, &format!("Zoom {percent}%, show at actual size"));
        assert_eq!(zoom(cx), 1.);
        let drawn = state.read_with(cx, |state, _| state.drawn_size(0)).unwrap();
        assert!(
            (drawn.width - px(4000.)).abs() < px(0.01)
                && (drawn.height - px(3000.)).abs() < px(0.01),
            "one picture pixel per logical pixel: {drawn:?}"
        );
        click_label(cx, "Zoom 100%, fit to window");
        assert!((zoom(cx) - fit).abs() < 1e-4);

        // At 60% it is larger than its fit (about 20%), so it pans.
        state.update(cx, |state, cx| state.set_zoom(0.6, cx));
        state.update(cx, |state, cx| state.pan_by(point(px(50.), px(0.)), cx));
        assert_eq!(state.read_with(cx, |state, _| state.pan().x), px(50.));
        state.update(cx, |state, cx| state.reset_zoom(cx));
        state.update(cx, |state, cx| state.pan_by(point(px(50.), px(0.)), cx));
        assert_eq!(
            state.read_with(cx, |state, _| state.pan()),
            Point::default()
        );

        // A double-click on the picture: 100%, then fitted again.
        let middle = cx.update(|window, _| {
            let size = window.viewport_size();
            point(size.width / 2., size.height / 2.)
        });
        let double = |cx: &mut gpui_kit::VisualTestContext| {
            for click_count in [1, 2] {
                cx.simulate_event(gpui_kit::MouseDownEvent {
                    position: middle,
                    modifiers: Modifiers::none(),
                    button: MouseButton::Left,
                    click_count,
                    first_mouse: false,
                });
                cx.simulate_event(gpui_kit::MouseUpEvent {
                    position: middle,
                    modifiers: Modifiers::none(),
                    button: MouseButton::Left,
                    click_count,
                });
            }
            redraw(cx);
        };
        double(cx);
        assert_eq!(zoom(cx), 1., "a double-click shows it at 100%");
        double(cx);
        assert!((zoom(cx) - fit).abs() < 1e-4, "and another fits it again");
        double(cx);
        cx.simulate_keystrokes("+");
        assert_eq!(zoom(cx), 1.1);
        cx.simulate_keystrokes("0");
        assert_eq!(zoom(cx), 1., "0 is 100%, as in a strip");
        cx.simulate_keystrokes("- - - - - - - - - -");
        assert!((zoom(cx) - fit).abs() < 1e-4, "never below its fit");
        // Up to 500% of its natural size.
        for _ in 0..30 {
            cx.simulate_keystrokes("+");
        }
        assert_eq!(zoom(cx), super::MAX_IMAGE_ZOOM);
    }

    /// A small icon fits at 100%: its percentage is a status, not a button
    /// (fitted and 100% are the same), a double-click goes to 2×, and it
    /// zooms to 800% as before.
    #[gpui_kit::test]
    fn a_small_icon_fits_at_100_percent(cx: &mut TestAppContext) {
        let icon = LightboxImage::new("icon.png", "icon.png").dimensions(64, 64);
        let (state, cx) = open_single(cx, vec![icon], 1200., 800.);
        let zoom =
            |cx: &mut gpui_kit::VisualTestContext| state.read_with(cx, |state, _| state.zoom());
        assert_eq!(zoom(cx), 1.);
        assert!(!state.read_with(cx, |state, _| state.shrunk_to_fit()));
        assert!(!has_label(cx, "Zoom 100%, fit to window"));
        assert!(!has_label(cx, "Zoom 100%, show at actual size"));
        cx.simulate_keystrokes("-");
        assert_eq!(zoom(cx), 1., "nothing below its fit");
        for _ in 0..30 {
            cx.simulate_keystrokes("+");
        }
        assert_eq!(zoom(cx), super::MAX_ZOOM, "8× its fitted size");
        cx.simulate_keystrokes("0");
        assert_eq!(zoom(cx), 1.);
        // Zoomed, its percentage goes back to 100%, and is a status again.
        cx.simulate_keystrokes("+ + +");
        redraw(cx);
        click_label(cx, "Zoom 150%, show at actual size");
        assert_eq!(zoom(cx), 1.);
        redraw(cx);
        assert!(!has_label(cx, "Zoom 100%, fit to window"));
    }

    /// A tall picture fits by its height, and steps from there.
    #[gpui_kit::test]
    fn a_tall_picture_fits_by_its_height(cx: &mut TestAppContext) {
        let tall = LightboxImage::new("tall.png", "tall.png").dimensions(600, 3000);
        let (state, cx) = open_single(cx, vec![tall], 1200., 800.);
        let fit = fit_scale(cx, 1200., 800., (600., 3000.));
        let zoom =
            |cx: &mut gpui_kit::VisualTestContext| state.read_with(cx, |state, _| state.zoom());
        assert!((zoom(cx) - fit).abs() < 1e-4);
        let next = super::ZOOM_STEPS
            .iter()
            .copied()
            .find(|step| *step > fit * 1.001)
            .unwrap();
        cx.simulate_keystrokes("+");
        assert_eq!(zoom(cx), next);
    }

    /// Fitted, a picture stays fitted as the window resizes; zoomed, it
    /// keeps its percentage.
    #[gpui_kit::test]
    fn resizing_keeps_fitted_fitted_and_zoomed_at_its_percentage(cx: &mut TestAppContext) {
        let photo = LightboxImage::new("photo.jpg", "photo.jpg").dimensions(4000, 3000);
        let (state, cx) = open_single(cx, vec![photo], 1200., 800.);
        let zoom =
            |cx: &mut gpui_kit::VisualTestContext| state.read_with(cx, |state, _| state.zoom());
        resize(cx, 2560., 1380.);
        let fit = fit_scale(cx, 2560., 1380., (4000., 3000.));
        assert!((zoom(cx) - fit).abs() < 1e-4, "{} {fit}", zoom(cx));
        state.update(cx, |state, cx| state.set_zoom(0.75, cx));
        resize(cx, 1200., 800.);
        assert!((zoom(cx) - 0.75).abs() < 1e-4, "{}", zoom(cx));
        assert!(has_label(cx, "Zoom 75%, show at actual size"));
    }

    /// An image given no size takes its decoded picture's: it fits at that
    /// size, not stretched to the window, and says 100%. One not decoded
    /// shows no percentage rather than a wrong one.
    #[gpui_kit::test]
    fn an_image_of_unknown_size_takes_its_decoded_size(cx: &mut TestAppContext) {
        let (state, cx) = open_single(cx, vec![decoded(300, 200)], 1200., 800.);
        redraw(cx);
        state.read_with(cx, |state, _| {
            assert_eq!(state.zoom(), 1.);
            assert_eq!(
                state.drawn_size(0),
                Some(gpui_kit::size(px(300.), px(200.)))
            );
        });
        assert_eq!(state.read_with(cx, |state, _| state.known_zoom()), Some(1.));
        state.update(cx, |state, cx| {
            state.set_images([LightboxImage::new("missing.png", "missing.png")], 0, cx)
        });
        redraw(cx);
        assert_eq!(
            state.read_with(cx, |state, _| state.known_zoom()),
            None,
            "no percentage for an unknown size"
        );
    }

    /// Swapping the full-size picture in for its preview keeps what is on
    /// screen, and the percentage comes from the size given.
    #[gpui_kit::test]
    fn replacing_a_preview_keeps_the_zoom_and_place(cx: &mut TestAppContext) {
        let photo = LightboxImage::new("preview.jpg", "photo.jpg").dimensions(4000, 3000);
        let (state, cx) = open_single(cx, vec![photo], 1200., 800.);
        state.update(cx, |state, cx| state.set_zoom(0.5, cx));
        state.update(cx, |state, cx| state.pan_by(point(px(120.), px(-40.)), cx));
        let before = state.read_with(cx, |state, _| (state.zoom(), state.pan()));
        state.update(cx, |state, cx| {
            state.replace_images(
                [LightboxImage::new("original.jpg", "photo.jpg").dimensions(4000, 3000)],
                cx,
            )
        });
        redraw(cx);
        assert_eq!(
            state.read_with(cx, |state, _| (state.zoom(), state.pan())),
            before
        );
    }

    /// A strip opened in a window `width` wide and 800 high, over `pages`.
    fn open_strip_in(
        cx: &mut TestAppContext,
        width: f32,
        pages: Vec<LightboxImage>,
    ) -> (
        gpui_kit::Entity<LightboxState>,
        &mut gpui_kit::VisualTestContext,
    ) {
        let (state, cx) = open_strip(cx, 1);
        state.update(cx, |state, cx| state.set_images(pages, 0, cx));
        resize(cx, width, 800.);
        (state, cx)
    }

    fn resize(cx: &mut gpui_kit::VisualTestContext, width: f32, height: f32) {
        cx.simulate_resize(gpui_kit::size(px(width), px(height)));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// The zoom at which one of a strip's images, `widest` pixels wide,
    /// fills a stage `width` wide inside its margins.
    fn width_zoom(width: f32, widest: f32) -> f32 {
        (width - f32::from(super::STRIP_MARGIN) * 2.) / widest
    }

    /// In a strip, 100% is each image's natural size, whatever the window,
    /// so pages of different sizes keep their real proportions.
    #[gpui_kit::test]
    fn at_100_percent_a_strips_images_are_their_natural_size(cx: &mut TestAppContext) {
        let mut pages = letter_pages(2);
        pages.push(LightboxImage::new("wide.png", "notes.pdf").dimensions(1056, 816));
        let (state, cx) = open_strip_in(cx, 2560., pages);
        state.update(cx, |state, cx| state.set_zoom(1., cx));
        state.read_with(cx, |state, _| {
            assert_eq!(
                state.drawn_size(0),
                Some(gpui_kit::size(px(816.), px(1056.)))
            );
            assert_eq!(
                state.drawn_size(2),
                Some(gpui_kit::size(px(1056.), px(816.)))
            );
        });
        state.update(cx, |state, cx| state.set_zoom(2., cx));
        resize(cx, 1200., 800.);
        state.read_with(cx, |state, _| {
            assert_eq!(
                state.zoom(),
                2.,
                "the reader's zoom stays as the window resizes"
            );
            assert_eq!(
                state.drawn_size(0),
                Some(gpui_kit::size(px(1632.), px(2112.)))
            );
        });
    }

    /// A strip opens fitting its first page to the stage's width, but
    /// no larger than 125%, and keeps fitting it as the window resizes
    /// until the reader zooms.
    #[gpui_kit::test]
    fn a_strip_opens_fitted_to_the_width_up_to_125_percent(cx: &mut TestAppContext) {
        let (state, cx) = open_strip_in(cx, 700., letter_pages(3));
        let zoom =
            |cx: &mut gpui_kit::VisualTestContext| state.read_with(cx, |state, _| state.zoom());
        let narrow = width_zoom(700., 816.);
        assert!((zoom(cx) - narrow).abs() < 1e-4, "{} {narrow}", zoom(cx));
        resize(cx, 2560., 1380.);
        assert_eq!(zoom(cx), super::STRIP_OPEN_MAX, "never larger than 125%");
        resize(cx, 900., 800.);
        assert!((zoom(cx) - width_zoom(900., 816.)).abs() < 1e-4);
        state.update(cx, |state, cx| state.zoom_in(cx));
        let chosen = zoom(cx);
        resize(cx, 1400., 800.);
        assert_eq!(zoom(cx), chosen, "once zoomed, the zoom stays");
        // Back to how it opened, and following the window again.
        state.update(cx, |state, cx| state.reset_zoom(cx));
        resize(cx, 1000., 800.);
        assert!((zoom(cx) - width_zoom(1000., 816.)).abs() < 1e-4);
    }

    /// One page much wider than the rest doesn't shrink the others: a strip
    /// opens fitting the page it opens at, and the percentage fits the page
    /// shown.
    #[gpui_kit::test]
    fn a_wide_page_among_others_leaves_their_fit_alone(cx: &mut TestAppContext) {
        let mut pages = letter_pages(2);
        pages.push(LightboxImage::new("banner.png", "notes.pdf").dimensions(5760, 800));
        let (state, cx) = open_strip_in(cx, 700., pages.clone());
        let zoom =
            |cx: &mut gpui_kit::VisualTestContext| state.read_with(cx, |state, _| state.zoom());
        assert!((zoom(cx) - width_zoom(700., 816.)).abs() < 1e-4);
        // Scrolled to the banner, a resize still fits the page it opened at.
        state.update(cx, |state, cx| state.show(2, cx));
        resize(cx, 800., 800.);
        assert!((zoom(cx) - width_zoom(800., 816.)).abs() < 1e-4);
        state.update(cx, |state, cx| state.fit_width(cx));
        assert!((zoom(cx) - width_zoom(800., 5760.)).abs() < 1e-4);
        // Opened at the banner, it fits the banner.
        state.update(cx, |state, cx| state.set_images(pages, 2, cx));
        resize(cx, 900., 800.);
        assert!((zoom(cx) - width_zoom(900., 5760.)).abs() < 1e-4);
    }

    /// A page far wider than the window still fits its width, below the
    /// smallest zoom, and zooming out from there doesn't zoom in.
    #[gpui_kit::test]
    fn a_very_wide_page_still_fits(cx: &mut TestAppContext) {
        let mut pages = letter_pages(1);
        pages.push(LightboxImage::new("poster.png", "notes.pdf").dimensions(12000, 800));
        let (state, cx) = open_strip_in(cx, 700., pages);
        state.update(cx, |state, cx| {
            state.show(1, cx);
            state.reset_zoom(cx);
        });
        let fit = width_zoom(700., 12000.);
        assert!(fit < super::MIN_STRIP_ZOOM);
        let zoom =
            |cx: &mut gpui_kit::VisualTestContext| state.read_with(cx, |state, _| state.zoom());
        assert!((zoom(cx) - fit).abs() < 1e-5);
        state.update(cx, |state, cx| state.zoom_out(cx));
        assert!((zoom(cx) - fit).abs() < 1e-5, "nothing smaller to go to");
        state.update(cx, |state, cx| state.zoom_in(cx));
        assert_eq!(zoom(cx), super::MIN_STRIP_ZOOM);
    }

    /// The zoom buttons and keys go through round zooms from wherever the
    /// strip is; `0` goes to 100%.
    #[gpui_kit::test]
    fn the_zoom_buttons_and_keys_step_through_round_zooms(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, test::TestQueryExt as _};
        let (state, cx) = open_strip_in(cx, 760., letter_pages(3));
        let zoom = |cx: &mut gpui_kit::VisualTestContext| {
            (state.read_with(cx, |state, _| state.zoom()) * 100.).round() as u32
        };
        // 712 / 816: 87%.
        assert_eq!(zoom(cx), 87);
        let zoom_in = cx.update(|window, _| window.find_by_label("Zoom in").bounds().center());
        let zoom_out = cx.update(|window, _| window.find_by_label("Zoom out").bounds().center());
        let mut seen = vec![];
        for _ in 0..3 {
            cx.simulate_click(zoom_in, Modifiers::none());
            cx.update(|window, cx| window.draw(cx).clear(cx));
            seen.push(zoom(cx));
        }
        assert_eq!(seen, [90, 100, 110]);
        cx.simulate_keystrokes("+ -");
        assert_eq!(zoom(cx), 110);
        cx.simulate_click(zoom_out, Modifiers::none());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(zoom(cx), 100);
        cx.simulate_keystrokes("- - -");
        assert_eq!(zoom(cx), 67);
        cx.simulate_keystrokes("0");
        assert_eq!(zoom(cx), 100);
        // As far as the steps go, and no further.
        for _ in 0..20 {
            cx.simulate_keystrokes("+");
        }
        assert_eq!(zoom(cx), 500);
        for _ in 0..30 {
            cx.simulate_keystrokes("-");
        }
        assert_eq!(zoom(cx), 10);
    }

    /// The strip's percentage is a button: from anywhere it shows 100%,
    /// and at 100% it fits the stage's width, past 125%, and keeps fitting
    /// it as the window resizes.
    #[gpui_kit::test]
    fn the_percentage_switches_between_100_and_the_width(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, test::TestQueryExt as _};
        let (state, cx) = open_strip_in(cx, 2560., letter_pages(3));
        let zoom =
            |cx: &mut gpui_kit::VisualTestContext| state.read_with(cx, |state, _| state.zoom());
        let click = |cx: &mut gpui_kit::VisualTestContext, label: &str| {
            let at = cx.update(|window, _| window.find_by_label(label).bounds().center());
            cx.simulate_click(at, Modifiers::none());
            cx.update(|window, cx| window.draw(cx).clear(cx));
        };
        click(cx, "Zoom 125%, show at actual size");
        assert_eq!(zoom(cx), 1.);
        click(cx, "Zoom 100%, fit to width");
        let wide = width_zoom(2560., 816.);
        assert!((zoom(cx) - wide).abs() < 1e-4, "{} {wide}", zoom(cx));
        resize(cx, 1600., 800.);
        assert!((zoom(cx) - width_zoom(1600., 816.)).abs() < 1e-4);
        click(cx, "Zoom 190%, show at actual size");
        assert_eq!(zoom(cx), 1.);
    }

    /// An image whose size isn't known is square, as wide as the widest.
    #[gpui_kit::test]
    fn an_unknown_size_is_square_in_a_strip(cx: &mut TestAppContext) {
        let state = cx.new(|cx| {
            let mut state = LightboxState::new([
                LightboxImage::new("a.png", "a").dimensions(816, 1056),
                LightboxImage::new("b.png", "b"),
            ]);
            state.set_layout(super::LightboxLayout::Strip, cx);
            state
        });
        state.read_with(cx, |state, _| {
            let sizes = state.strip_sizes();
            assert_eq!(sizes[1].width, sizes[0].width);
            assert_eq!(sizes[1].height, sizes[1].width, "{:?}", sizes[1]);
        });
    }

    /// Another document in a strip starts over: fitted, centred, at its
    /// first image.
    #[gpui_kit::test]
    fn set_images_starts_a_strip_over(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, ScrollDelta};
        let (state, cx) = open_strip(cx, 5);
        state.update(cx, |state, cx| state.set_zoom(3., cx));
        wheel(
            cx,
            ScrollDelta::Pixels(point(px(-200.), px(-300.))),
            Modifiers::none(),
        );
        assert!(state.read_with(cx, |state, _| state.pan().x != px(0.)));
        state.update(cx, |state, cx| state.set_images(letter_pages(3), 0, cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        state.read_with(cx, |state, _| {
            assert_eq!(
                (state.zoom(), state.pan(), state.scroll(), state.index()),
                (super::STRIP_OPEN_MAX, Point::default(), px(0.), 0)
            );
        });
    }

    /// A page rendered sharper swaps in without moving the reader.
    #[gpui_kit::test]
    fn replacing_images_keeps_the_place(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, ScrollDelta};
        let (state, cx) = open_strip(cx, 5);
        wheel(
            cx,
            ScrollDelta::Pixels(point(px(0.), px(-500.))),
            Modifiers::none(),
        );
        state.update(cx, |state, cx| state.set_zoom(2., cx));
        let read = |cx: &mut gpui_kit::VisualTestContext| {
            state.read_with(cx, |state, _| {
                (state.index(), state.zoom(), state.scroll(), state.pan())
            })
        };
        let before = read(cx);
        state.update(cx, |state, cx| {
            let sharper: Vec<LightboxImage> = (0..5)
                .map(|page| {
                    LightboxImage::new(format!("page-{page}@2x.png"), "notes.pdf")
                        .dimensions(816, 1056)
                })
                .collect();
            state.replace_images(sharper, cx);
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(read(cx), before);
        // A single image's zoom stays too.
        let single = cx.new(|_| LightboxState::new([LightboxImage::new("a.png", "a.png")]));
        single.update(cx, |state, cx| {
            state.set_zoom(3., cx);
            state.replace_images([LightboxImage::new("a@2x.png", "a.png")], cx);
            assert_eq!(state.zoom(), 3.);
        });
    }

    #[gpui_kit::test]
    fn clicking_beside_a_zoomed_image_closes_it(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, MouseButton};
        cx.update(super::super::theme::init);
        let (app, cx) = cx.add_window_view(|_, cx| App {
            handle: super::DialogHandle::new(false),
            state: cx.new(|_| {
                LightboxState::new([LightboxImage::new("a.png", "a.png").dimensions(100, 100)])
            }),
            marked: false,
        });
        cx.update(|window, cx| {
            window.activate_window();
            window.draw(cx).clear(cx);
            let handle = app.read(cx).handle.clone();
            handle.open(window, cx);
        });
        cx.run_until_parked();
        let state = app.read_with(cx, |app, _| app.state.clone());
        state.update(cx, |state, cx| state.set_zoom(2., cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let viewport = cx.update(|window, _| window.viewport_size());
        let open = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            app.read_with(cx, |app, _| app.handle.is_open())
        };
        // The zoomed image is 200 px square in the middle of the stage.
        let center = point(viewport.width / 2., viewport.height / 2.);
        let beside = point(px(20.), viewport.height - px(20.));
        cx.simulate_click(center, Modifiers::none());
        assert!(open(cx), "a click on the image keeps it open");
        cx.simulate_mouse_down(beside, MouseButton::Left, Modifiers::none());
        let moved = beside + point(px(60.), px(0.));
        cx.simulate_mouse_move(moved, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(moved, MouseButton::Left, Modifiers::none());
        assert!(open(cx), "a drag beside the image keeps it open");
        cx.simulate_click(beside, Modifiers::none());
        assert!(!open(cx), "a click beside the zoomed image closes it");
    }
}
