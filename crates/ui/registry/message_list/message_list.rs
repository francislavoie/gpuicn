//! Nova virtualized message transcript built on GPUI Kit's `MessageScroller`.

use gpui_icons::{LucideIcon, lucide};
use gpui_kit::base::ScrollbarHandle;
use gpui_kit::component::message_scroller::MessageScroller;
use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, Entity, FocusHandle, GlobalElementId,
    InspectorElementId, InteractiveElement as _, IntoElement, KeyDownEvent, LayoutId, ListOffset,
    ParentElement as _, Pixels, Point, RenderOnce, SharedString, Size, StyleRefinement, Styled,
    Task, Window, div, point, prelude::FluentBuilder as _, px, size,
};

pub use gpui_kit::component::message_scroller::MessageScrollerState as MessageListState;

use super::button::{Button, ButtonSize, ButtonVariant};
use super::theme::{UiTheme, apply_style};

type RowRenderer = Box<dyn FnMut(usize, &mut Window, &mut App) -> gpui_kit::AnyElement>;
type SelectHandler = Rc<dyn Fn(&Option<usize>, &mut Window, &mut App) + 'static>;
type KeyHandler = Rc<dyn Fn(&KeyDownEvent, Option<usize>, &mut Window, &mut App) -> bool + 'static>;
type SelectableRow = Rc<dyn Fn(usize, &App) -> bool + 'static>;
type JumpHandler = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// A variable-height, virtualized chat transcript that follows new messages.
///
/// Rows are rendered on demand by index, so the application keeps its messages
/// and tells the retained `MessageListState` about appends, prepends and edits.
/// While the reader is scrolled up, a "Jump to latest" pill returns to the end.
#[derive(IntoElement)]
pub struct MessageList {
    id: ElementId,
    state: Entity<MessageListState>,
    renderer: RowRenderer,
    unseen: usize,
    jump_label: Option<SharedString>,
    on_jump: Option<JumpHandler>,
    show_jump: bool,
    focus: Option<FocusHandle>,
    selected: Option<usize>,
    on_select: Option<SelectHandler>,
    on_key: Option<KeyHandler>,
    selectable: Option<SelectableRow>,
    scrollbar: Option<MessageListScrollbar>,
    style: StyleRefinement,
}

impl MessageList {
    /// Creates a transcript bound to retained state, rendering row `index` on demand.
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        state: &Entity<MessageListState>,
        mut row: impl FnMut(usize, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            renderer: Box::new(move |index, window, cx| row(index, window, cx).into_any_element()),
            unseen: 0,
            jump_label: None,
            on_jump: None,
            show_jump: false,
            focus: None,
            selected: None,
            on_select: None,
            on_key: None,
            selectable: None,
            scrollbar: None,
            style: StyleRefinement::default(),
        }
    }

    /// Shares the scrollbar's position model with the application, which can
    /// read the estimated offset and content height from it. Without this the
    /// transcript keeps one per element id.
    pub fn scrollbar_handle(mut self, handle: &MessageListScrollbar) -> Self {
        self.scrollbar = Some(handle.clone());
        self
    }

    /// Counts messages that arrived while the reader was scrolled up; the jump
    /// pill then reads "N new messages".
    pub fn unseen(mut self, count: usize) -> Self {
        self.unseen = count;
        self
    }

    /// Sets the jump pill's label when there are no unseen messages.
    pub fn jump_label(mut self, label: impl Into<SharedString>) -> Self {
        self.jump_label = Some(label.into());
        self
    }

    /// Runs when the reader presses the jump pill, instead of scrolling to the
    /// loaded end. Use it when the loaded rows may not reach the newest message,
    /// for example after jumping to a search result: the application scrolls
    /// with `MessageListState::scroll_to_end` when the newest message is
    /// loaded, and otherwise fetches the latest page and resets the list.
    pub fn on_jump(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_jump = Some(Rc::new(handler));
        self
    }

    /// Shows the jump pill even when the reader is at the loaded end, for a
    /// transcript whose loaded rows stop short of the newest message.
    pub fn show_jump(mut self, show: bool) -> Self {
        self.show_jump = show;
        self
    }

    /// Makes the transcript focusable for keyboard selection mode. A click
    /// focuses it; while it has focus, Up and Down move the selection and
    /// Escape clears it.
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// Sets the selected row, which the application renders with
    /// `MessageHighlight::Selected`. The transcript scrolls it into view.
    pub fn selected(mut self, index: Option<usize>) -> Self {
        self.selected = index;
        self
    }

    /// Runs when Up, Down or Escape changes the selection.
    pub fn on_select(
        mut self,
        handler: impl Fn(&Option<usize>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }

    /// Sees every key press before the selection keys, with the selected row.
    /// Return `true` to claim it, for example E to edit or R to reply.
    pub fn on_key(
        mut self,
        handler: impl Fn(&KeyDownEvent, Option<usize>, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.on_key = Some(Rc::new(handler));
        self
    }

    /// Limits keyboard selection to rows that pass, skipping dividers.
    pub fn selectable(mut self, selectable: impl Fn(usize, &App) -> bool + 'static) -> Self {
        self.selectable = Some(Rc::new(selectable));
        self
    }
}

/// Where a scrollbar drag asked the transcript to go, applied on the next render.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ScrollTarget {
    Offset(ListOffset),
    End,
}

struct HeightNode {
    index: usize,
    height: f32,
    sub_count: usize,
    sub_sum: f64,
    avl_height: u8,
    left: Option<Box<HeightNode>>,
    right: Option<Box<HeightNode>>,
}

impl HeightNode {
    fn new(index: usize, height: f32) -> Box<Self> {
        Box::new(Self {
            index,
            height,
            sub_count: 1,
            sub_sum: f64::from(height),
            avl_height: 1,
            left: None,
            right: None,
        })
    }

    fn count(node: Option<&HeightNode>) -> usize {
        node.map_or(0, |n| n.sub_count)
    }

    fn sum(node: Option<&HeightNode>) -> f64 {
        node.map_or(0., |n| n.sub_sum)
    }

    fn avl_h(node: Option<&HeightNode>) -> i32 {
        node.map_or(0, |n| i32::from(n.avl_height))
    }

    fn update(&mut self) {
        self.sub_count = 1 + Self::count(self.left.as_deref()) + Self::count(self.right.as_deref());
        self.sub_sum = f64::from(self.height)
            + Self::sum(self.left.as_deref())
            + Self::sum(self.right.as_deref());
        self.avl_height =
            (Self::avl_h(self.left.as_deref()).max(Self::avl_h(self.right.as_deref())) + 1) as u8;
    }

    fn balance_factor(&self) -> i32 {
        Self::avl_h(self.left.as_deref()) - Self::avl_h(self.right.as_deref())
    }

    fn rotate_right(mut y: Box<Self>) -> Box<Self> {
        let Some(mut x) = y.left.take() else {
            return y;
        };
        y.left = x.right.take();
        y.update();
        x.right = Some(y);
        x.update();
        x
    }

    fn rotate_left(mut x: Box<Self>) -> Box<Self> {
        let Some(mut y) = x.right.take() else {
            return x;
        };
        x.right = y.left.take();
        x.update();
        y.left = Some(x);
        y.update();
        y
    }

    fn rebalance(mut node: Box<Self>) -> Box<Self> {
        node.update();
        let balance = node.balance_factor();
        if balance > 1 {
            if let Some(left) = node.left.take() {
                node.left = Some(if left.balance_factor() < 0 {
                    Self::rotate_left(left)
                } else {
                    left
                });
            }
            Self::rotate_right(node)
        } else if balance < -1 {
            if let Some(right) = node.right.take() {
                node.right = Some(if right.balance_factor() > 0 {
                    Self::rotate_right(right)
                } else {
                    right
                });
            }
            Self::rotate_left(node)
        } else {
            node
        }
    }

    fn insert(node: Option<Box<Self>>, index: usize, height: f32) -> Box<Self> {
        let Some(mut cur) = node else {
            return Self::new(index, height);
        };
        match index.cmp(&cur.index) {
            std::cmp::Ordering::Less => {
                cur.left = Some(Self::insert(cur.left.take(), index, height))
            }
            std::cmp::Ordering::Greater => {
                cur.right = Some(Self::insert(cur.right.take(), index, height))
            }
            std::cmp::Ordering::Equal => {
                cur.height = height;
                cur.update();
                return cur;
            }
        }
        Self::rebalance(cur)
    }

    /// Pushes the `(index, height)` of every node below `limit`, in order.
    fn collect_lt(node: Option<Box<Self>>, limit: usize, out: &mut Vec<(usize, f32)>) {
        let Some(mut cur) = node else {
            return;
        };
        Self::collect_lt(cur.left.take(), limit, out);
        if cur.index < limit {
            out.push((cur.index, cur.height));
            Self::collect_lt(cur.right.take(), limit, out);
        }
    }

    /// A balanced tree of `sorted`, which is in index order.
    fn build(sorted: &[(usize, f32)]) -> Option<Box<Self>> {
        if sorted.is_empty() {
            return None;
        }
        let mid = sorted.len() / 2;
        let (index, height) = sorted[mid];
        let mut node = Self::new(index, height);
        node.left = Self::build(&sorted[..mid]);
        node.right = Self::build(&sorted[mid + 1..]);
        node.update();
        Some(node)
    }

    /// The nodes below `limit`, rebuilt balanced. Cutting a subtree off
    /// can unbalance a node by more than one rotation fixes, and prunes are
    /// rare (the row count shrank), so this rebuilds in O(n).
    fn split_lt(node: Option<Box<Self>>, limit: usize) -> Option<Box<Self>> {
        let mut kept = Vec::with_capacity(Self::count(node.as_deref()));
        Self::collect_lt(node, limit, &mut kept);
        Self::build(&kept)
    }
}

#[derive(Default)]
struct HeightTree {
    root: Option<Box<HeightNode>>,
}

impl HeightTree {
    fn len(&self) -> usize {
        HeightNode::count(self.root.as_deref())
    }

    fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    fn sum(&self) -> f64 {
        HeightNode::sum(self.root.as_deref())
    }

    fn clear(&mut self) {
        self.root = None;
    }

    fn insert(&mut self, index: usize, height: Pixels) {
        self.root = Some(HeightNode::insert(
            self.root.take(),
            index,
            f32::from(height),
        ));
    }

    fn get(&self, index: usize) -> Option<Pixels> {
        let mut cur = self.root.as_deref();
        while let Some(node) = cur {
            match index.cmp(&node.index) {
                std::cmp::Ordering::Less => cur = node.left.as_deref(),
                std::cmp::Ordering::Greater => cur = node.right.as_deref(),
                std::cmp::Ordering::Equal => return Some(px(node.height)),
            }
        }
        None
    }

    fn max_index(&self) -> Option<usize> {
        let mut cur = self.root.as_deref()?;
        while let Some(right) = cur.right.as_deref() {
            cur = right;
        }
        Some(cur.index)
    }

    fn prefix(&self, end: usize) -> (usize, f64) {
        let mut measured = 0usize;
        let mut sum = 0.0f64;
        let mut cur = self.root.as_deref();
        while let Some(node) = cur {
            if node.index < end {
                measured += HeightNode::count(node.left.as_deref()) + 1;
                sum += HeightNode::sum(node.left.as_deref()) + f64::from(node.height);
                cur = node.right.as_deref();
            } else {
                cur = node.left.as_deref();
            }
        }
        (measured, sum)
    }

    fn prune(&mut self, count: usize) {
        if self.max_index().is_some_and(|max| max >= count) {
            self.root = HeightNode::split_lt(self.root.take(), count);
        }
    }

    fn offset_at(&self, scrolled: f64, count: usize, average: f64) -> ListOffset {
        let last = count.saturating_sub(1);
        let mut base_ix = 0usize;
        let mut base_top = 0.0f64;
        let mut cur = self.root.as_deref();
        while let Some(node) = cur {
            if node.index >= count {
                cur = node.left.as_deref();
                continue;
            }
            let left_measured = HeightNode::count(node.left.as_deref());
            let left_sum = HeightNode::sum(node.left.as_deref());
            let left_height = left_sum + average * ((node.index - base_ix) - left_measured) as f64;
            if scrolled < base_top + left_height {
                cur = node.left.as_deref();
                continue;
            }
            let node_top = base_top + left_height;
            let node_height = f64::from(node.height);
            if scrolled < node_top + node_height {
                return ListOffset {
                    item_ix: node.index,
                    offset_in_item: px((scrolled - node_top) as f32),
                };
            }
            base_ix = node.index + 1;
            base_top = node_top + node_height;
            cur = node.right.as_deref();
        }
        if base_ix > last {
            let height = self.get(last).map_or(average, f64::from);
            return ListOffset {
                item_ix: last,
                offset_in_item: px(height.min(scrolled - (base_top - height)).max(0.) as f32),
            };
        }
        let rows = ((scrolled - base_top) / average).max(0.).floor() as usize;
        let item_ix = (base_ix + rows).min(last);
        ListOffset {
            item_ix,
            offset_in_item: px(
                (scrolled - base_top - average * (item_ix - base_ix) as f64).max(0.) as f32,
            ),
        }
    }
}

#[derive(Default)]
struct ScrollbarModel {
    viewport: Bounds<Pixels>,
    /// Row heights measured so far, by index. Prepends shift the indices, so
    /// after one a measured height may stand for a neighbouring row until the
    /// rows are measured again; the tree is not rekeyed. Heights at or past
    /// the item count are dropped when the list shrinks, so a list that
    /// empties and refills measures its rows again.
    heights: HeightTree,
    /// The list's padding above the first row and below the last.
    inset: Pixels,
    count: usize,
    top: ListOffset,
    at_end: bool,
    dragging: bool,
    /// The content height when the drag started. Rows measured during the
    /// drag change the estimate, which would move the thumb away from the
    /// pointer and change how far each pixel of the track scrolls.
    drag_height: Option<Pixels>,
    /// Where the drag last took the transcript, and the thumb then. Each move
    /// of the thumb moves the content from there by as far, so a row measured
    /// during the drag at other than the estimate moves neither.
    drag_at: Option<(ListOffset, Pixels)>,
    requested: Option<Pixels>,
    pending: Option<ScrollTarget>,
    /// The rows laid out this frame, to measure once the list has laid
    /// them out ([`MeasureRow`]).
    laid_out: Vec<(usize, LayoutId)>,
}

impl ScrollbarModel {
    fn record(&mut self, index: usize, height: Pixels) {
        self.heights.insert(index, height);
    }

    fn prune(&mut self, count: usize) {
        self.heights.prune(count);
    }

    fn average_row_height(&self) -> Option<Pixels> {
        (!self.heights.is_empty())
            .then(|| px((self.heights.sum() / self.heights.len() as f64) as f32))
    }

    /// The estimated height of rows `0..end`: measured rows at their height,
    /// the others at the average.
    fn height_before(&self, end: usize, average: Pixels) -> Pixels {
        let (measured, sum) = self.heights.prefix(end);
        px((sum + f64::from(average) * (end - measured) as f64) as f32)
    }

    fn content_height(&self) -> Pixels {
        if let Some(height) = self.drag_height {
            return height;
        }
        match self.average_row_height() {
            Some(average) if self.count > 0 => {
                let rows_height = if self
                    .heights
                    .max_index()
                    .is_none_or(|last| last < self.count)
                {
                    px((self.heights.sum()
                        + f64::from(average) * (self.count - self.heights.len()) as f64)
                        as f32)
                } else {
                    self.height_before(self.count, average)
                };
                (rows_height + self.inset * 2.).max(self.viewport.size.height)
            }
            _ => self.viewport.size.height,
        }
    }

    fn max_offset(&self) -> Pixels {
        (self.content_height() - self.viewport.size.height).max(px(0.))
    }

    /// Scrolled distance from the top: where a drag put the thumb, or else
    /// [`Self::position`].
    fn scrolled(&self) -> Pixels {
        match self.requested.filter(|_| self.dragging) {
            Some(requested) => requested,
            None => self.position(),
        }
    }

    /// Scrolled distance from the top, estimated from the row under the
    /// viewport's top edge.
    fn position(&self) -> Pixels {
        if self.at_end {
            return self.max_offset();
        }
        let Some(average) = self.average_row_height() else {
            return px(0.);
        };
        (self.inset + self.height_before(self.top.item_ix, average) + self.top.offset_in_item)
            .clamp(px(0.), self.max_offset())
    }

    /// The row `scrolled` pixels down the estimated content, and how far into
    /// it: exact through measured rows, at the average through the others.
    fn offset_at(&self, scrolled: Pixels, average: Pixels) -> ListOffset {
        self.heights
            .offset_at(f64::from(scrolled), self.count, f64::from(average))
    }

    /// `from` moved by `distance` pixels: exact through measured rows, which
    /// are all the rows the list has laid out (those just above and below
    /// the viewport too), at the average through the others.
    fn moved(&self, from: ListOffset, distance: Pixels, average: Pixels) -> ListOffset {
        let last = self.count.saturating_sub(1);
        let mut item_ix = from.item_ix.min(last);
        let mut into = from.offset_in_item + distance;
        while into < px(0.) && item_ix > 0 {
            item_ix -= 1;
            into += self.row_height(item_ix, average);
        }
        while item_ix < last && into >= self.row_height(item_ix, average) {
            into -= self.row_height(item_ix, average);
            item_ix += 1;
        }
        ListOffset {
            item_ix,
            offset_in_item: into.max(px(0.)),
        }
    }

    /// Row `index`'s measured height, or `average` for a row not measured.
    fn row_height(&self, index: usize, average: Pixels) -> Pixels {
        self.heights.get(index).unwrap_or(average)
    }

    /// Asks for the position `scrolled` pixels down the estimated content. A
    /// drag moves the content as far as the thumb, pixel for pixel through
    /// measured rows, rather than to the row at that fraction of the
    /// estimate; a click on the track goes to that fraction.
    fn request(&mut self, scrolled: Pixels) {
        let max = self.max_offset();
        let scrolled = scrolled.clamp(px(0.), max);
        self.requested = Some(scrolled);
        self.pending = Some(match self.average_row_height() {
            Some(average) if scrolled < max - px(0.5) && average > px(0.) && self.count > 0 => {
                let from = self.drag_at.unwrap_or_else(|| (self.top, self.position()));
                let target = match from {
                    (from, thumb)
                        if self.dragging && from.item_ix < self.count && scrolled > px(0.) =>
                    {
                        self.moved(from, scrolled - thumb, average)
                    }
                    _ => self.offset_at((scrolled - self.inset).max(px(0.)), average),
                };
                if self.dragging {
                    self.drag_at = Some((target, scrolled));
                }
                ScrollTarget::Offset(target)
            }
            _ => {
                self.drag_at = None;
                ScrollTarget::End
            }
        });
    }
}

/// The transcript's scrollbar position, estimated from measured rows.
///
/// GPUI's `list` counts a row it has never laid out as 0px, so a scrollbar
/// fed by it describes only the rows the reader has passed: the thumb jumps
/// as rows are measured and resets when a width change drops the cache. This
/// handle instead measures every row the transcript lays out, estimates the
/// content height from the measured rows and the average for the others, and
/// places the thumb from the row under the viewport's top edge and how far
/// into it the transcript is scrolled. Dragging the thumb scrolls the content
/// with the pointer, pixel for pixel through measured rows; dragging to the
/// bottom resumes following the tail.
#[derive(Clone, Default)]
pub struct MessageListScrollbar(Rc<RefCell<ScrollbarModel>>);

impl MessageListScrollbar {
    /// Creates a handle to share between a `MessageList` and the application.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of distinct rows measured so far.
    pub fn measured_rows(&self) -> usize {
        self.0.borrow().heights.len()
    }

    /// Estimated distance scrolled from the top of the transcript, in pixels.
    pub fn scrolled(&self) -> Pixels {
        self.0.borrow().scrolled()
    }

    /// Estimated height of the whole transcript, never less than the viewport.
    pub fn content_height(&self) -> Pixels {
        self.0.borrow().content_height()
    }

    fn measure(&self, index: usize, height: Pixels) {
        self.0.borrow_mut().record(index, height);
    }

    fn capture(
        &self,
        viewport: Bounds<Pixels>,
        inset: Pixels,
        state: &MessageListState,
        window: &mut Window,
    ) {
        let laid_out = {
            let mut model = self.0.borrow_mut();
            if model.viewport.size.width != viewport.size.width {
                // Rows reflow at a new width; measure them again.
                model.heights.clear();
            }
            std::mem::take(&mut model.laid_out)
        };
        for (index, layout) in laid_out {
            let height = window.layout_bounds(layout).size.height;
            self.measure(index, height);
        }
        let mut model = self.0.borrow_mut();
        model.inset = inset;
        model.viewport = viewport;
        let count = state.item_count();
        model.count = count;
        model.prune(count);
        model.top = state.logical_scroll_top();
        model.at_end = !state.is_scrolled_up();
        // A drag goes on from where the list really is, as it laid out the
        // offset asked for, rather than from the offset asked for.
        let top = model.top;
        if model.dragging
            && top.item_ix < model.count
            && let Some((at, _)) = model.drag_at.as_mut()
        {
            *at = top;
        }
    }

    fn take_pending(&self) -> Option<ScrollTarget> {
        let mut model = self.0.borrow_mut();
        let pending = model.pending.take();
        if !model.dragging {
            model.requested = None;
        }
        pending
    }
}

impl ScrollbarHandle for MessageListScrollbar {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.0.borrow().viewport
    }

    fn offset(&self) -> Point<Pixels> {
        point(px(0.), -self.scrolled())
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        self.0.borrow_mut().request(-offset.y);
    }

    fn content_size(&self) -> Size<Pixels> {
        let model = self.0.borrow();
        size(model.viewport.size.width, model.content_height())
    }

    fn start_drag(&self) {
        let mut model = self.0.borrow_mut();
        model.drag_height = Some(model.content_height());
        model.drag_at = None;
        model.dragging = true;
    }

    fn end_drag(&self) {
        let mut model = self.0.borrow_mut();
        model.dragging = false;
        model.drag_height = None;
        model.drag_at = None;
        model.requested = None;
    }
}

/// The row a selection key moves to, or `None` to leave the selection alone.
/// Up from no selection starts at the newest selectable row.
#[doc(hidden)]
pub fn next_selection(
    key: &str,
    selected: Option<usize>,
    count: usize,
    selectable: impl Fn(usize) -> bool,
) -> Option<Option<usize>> {
    match key {
        "escape" => selected.map(|_| None),
        "up" => {
            let start = selected.unwrap_or(count);
            (0..start).rev().find(|&index| selectable(index)).map(Some)
        }
        "down" => {
            let start = selected? + 1;
            (start..count).find(|&index| selectable(index)).map(Some)
        }
        _ => None,
    }
}

impl Styled for MessageList {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// A row of the transcript that notes its layout for the scrollbar. The
/// list lays out the rows just above and below the viewport to measure them
/// but never prepaints them, so only their layout tells their height; a drag
/// that reaches one then moves the content by its real height, not the
/// average, which moved it too far up into a tall row and back down past a
/// short one.
struct MeasureRow {
    index: usize,
    scrollbar: MessageListScrollbar,
    child: AnyElement,
}

impl Element for MeasureRow {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let layout = self.child.request_layout(window, cx);
        self.scrollbar
            .0
            .borrow_mut()
            .laid_out
            .push((self.index, layout));
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

/// How long the transcript must keep still before the row under the
/// pointer is hovered again: a little more than the gap between a wheel's
/// notches when it is spun, or between a touchpad's momentum steps, so a
/// scroll does not flash hover between steps.
const HOVER_SETTLE: Duration = Duration::from_millis(80);

/// How long a held scrollbar pauses row hover for at most: it is let go
/// long before, and that ends the pause.
const HELD_PAUSE: Duration = Duration::from_secs(3600);

/// Pauses the hover of the rows (`Message`) while the transcript scrolls,
/// by whatever moved it (wheel, touchpad, scrollbar, keys), until it has
/// kept still for [`HOVER_SETTLE`]. A one-shot timer then draws again, so
/// the row under the pointer is hovered at once, without a pointer move.
/// Clicks still reach the rows, and moving the pointer ends the pause. While
/// the scrollbar's thumb or track is held, rows show no hover at all, until
/// it is let go.
#[derive(Default)]
struct HoverSettle {
    top: Option<(ListOffset, bool)>,
    /// The scrollbar's thumb or track is held: rows show no hover until it
    /// is let go, wherever the pointer passes.
    held: bool,
    /// Where the pointer was when the list last moved.
    pointer: Option<Point<Pixels>>,
    settle: Option<Task<()>>,
}

fn hover_settle(
    id: &ElementId,
    state: &Entity<MessageListState>,
    held: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<HoverSettle> {
    let settle = window.use_keyed_state((id.clone(), "hover-settle"), cx, |_, _| {
        HoverSettle::default()
    });
    let top = {
        let state = state.read(cx);
        (state.logical_scroll_top(), !state.is_scrolled_up())
    };
    {
        let current = settle.read(cx);
        if current.top == Some(top) && current.held == held {
            return settle;
        }
    }
    let (moved, released) = settle.update(cx, |settle, _| {
        // Following the newest message as one comes in is not a scroll.
        let moved = settle
            .top
            .is_some_and(|(was, at_end)| was != top.0 && !(at_end && top.1));
        settle.top = Some(top);
        let released = settle.held && !held;
        settle.held = held;
        if held || released {
            settle.settle = None;
        }
        (moved, released)
    });
    if held {
        // Until let go: the scrollbar draws again when it is.
        let now = cx.background_executor().now();
        super::theme::primitives::pause_row_hover(window, now + HELD_PAUSE, cx);
        return settle;
    }
    if released {
        // Let go: the row under the pointer shows its hover at once.
        let now = cx.background_executor().now();
        super::theme::primitives::pause_row_hover(window, now, cx);
        return settle;
    }
    if !moved {
        return settle;
    }
    let now = cx.background_executor().now();
    super::theme::primitives::pause_row_hover(window, now + HOVER_SETTLE, cx);
    let pointer = window.mouse_position();
    settle.update(cx, |settle, cx| {
        settle.pointer = Some(pointer);
        settle.settle = Some(cx.spawn(async move |settle, cx| {
            cx.background_executor().timer(HOVER_SETTLE).await;
            settle
                .update(cx, |settle, cx| {
                    settle.settle = None;
                    cx.notify();
                })
                .ok();
        }));
    });
    settle
}

/// Ends the hover pause when the pointer moves: the reader is pointing at a
/// row, not watching the list go by.
fn resume_hover_on_move(
    settle: &Entity<HoverSettle>,
    position: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    if !super::theme::primitives::row_hover_paused(window, cx)
        || settle.read(cx).held
        || settle.read(cx).pointer == Some(position)
    {
        return;
    }
    let now = cx.background_executor().now();
    super::theme::primitives::pause_row_hover(window, now, cx);
    settle.update(cx, |settle, cx| {
        settle.settle = None;
        cx.notify();
    });
}

impl RenderOnce for MessageList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let scrollbar = match self.scrollbar {
            Some(handle) => handle,
            None => window
                .use_keyed_state((self.id.clone(), "scrollbar-model"), cx, |_, _| {
                    MessageListScrollbar::new()
                })
                .read(cx)
                .clone(),
        };
        scrollbar.0.borrow_mut().laid_out.clear();
        // A thumb drag lands here, before the list lays out this frame.
        if let Some(target) = scrollbar.take_pending() {
            self.state.update(cx, |state, cx| match target {
                ScrollTarget::Offset(offset) => {
                    state.scroll_to_offset(offset, cx);
                }
                ScrollTarget::End => state.scroll_to_end(cx),
            });
        }
        let held = scrollbar.0.borrow().dragging;
        let settle = hover_settle(&self.id, &self.state, held, window, cx);
        let show_jump = self.show_jump;
        let mut renderer = self.renderer;
        let measure = scrollbar.clone();
        // Rows own their spacing and gutters, so the Kit row wrapper adds none.
        let row_style = StyleRefinement::default().px_0().pb_0();
        let inset = theme.space(2.);
        let list_style = StyleRefinement::default().py(inset);
        let scroller = MessageScroller::new(
            self.id.clone(),
            self.state.clone(),
            move |index, window, cx| MeasureRow {
                index,
                scrollbar: measure.clone(),
                child: div()
                    .w_full()
                    .child(renderer(index, window, cx))
                    .into_any_element(),
            },
        )
        .jump_button(false)
        .scrollbar(false)
        .with_row_style(row_style)
        .with_list_style(list_style)
        .with_bottom_fade(theme.colors.background)
        .size_full();
        let capture = scrollbar.clone();
        let capture_state = self.state.clone();
        let viewport = div()
            .size_full()
            .min_h_0()
            .child(scroller)
            .on_children_prepainted(move |bounds, window, cx| {
                if let Some(bounds) = bounds.first() {
                    capture.capture(*bounds, inset, capture_state.read(cx), window);
                }
            });
        let label: SharedString = match self.unseen {
            0 => self.jump_label.clone().unwrap_or_else(|| {
                super::theme::locale::text(cx, super::theme::UiText::JumpToLatest)
            }),
            count => super::theme::locale::text(cx, super::theme::UiText::NewMessages(count)),
        };
        let state = self.state.clone();
        let on_jump = self.on_jump.clone();
        let keys_state = self.state.clone();
        let selected = self.selected;
        let on_select = self.on_select.clone();
        let on_key = self.on_key.clone();
        let selectable = self.selectable.clone();
        let root = div()
            .key_context("MessageList")
            .on_mouse_move(move |event, window, cx| {
                resume_hover_on_move(&settle, event.position, window, cx)
            })
            .when_some(self.focus.clone(), |root, focus| {
                let target = focus.clone();
                root.track_focus(&focus).on_mouse_down(
                    gpui_kit::MouseButton::Left,
                    move |_, window, cx| {
                        if !target.contains_focused(window, cx) {
                            window.focus(&target, cx);
                        }
                    },
                )
            })
            .on_key_down(move |event, window, cx| {
                if let Some(handler) = &on_key
                    && handler(event, selected, window, cx)
                {
                    cx.stop_propagation();
                    return;
                }
                let modifiers = event.keystroke.modifiers;
                if modifiers.control || modifiers.alt || modifiers.platform || modifiers.shift {
                    return;
                }
                let count = keys_state.read(cx).item_count();
                let next = next_selection(&event.keystroke.key, selected, count, |index| {
                    selectable.as_ref().is_none_or(|matches| matches(index, cx))
                });
                let Some(next) = next else {
                    return;
                };
                cx.stop_propagation();
                if let Some(index) = next {
                    keys_state.update(cx, |state, cx| {
                        state.scroll_to_item(index, cx);
                    });
                }
                if let Some(handler) = &on_select {
                    handler(&next, window, cx);
                }
            })
            .relative()
            .size_full()
            .min_h_0()
            .bg(theme.colors.background)
            .child(viewport)
            .child(super::scroll_area::scroll_area_scrollbar_for(
                (self.id.clone(), "scrollbar"),
                &scrollbar,
                cx,
            ))
            .child({
                // Whether the reader is scrolled up is known once the rows
                // have laid out, after this renders: a list opened away from
                // its end, or scrolled there this frame, shows the pill in
                // the same frame.
                let scrolled = self.state.clone();
                PaintWhen::new(
                    move |cx| show_jump || scrolled.read(cx).is_scrolled_up(),
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(theme.space(3.))
                        .flex()
                        .justify_center()
                        .child(
                            // The rows under the pill must not take its
                            // clicks too; the wheel still scrolls them.
                            div().block_mouse_except_scroll().child(
                                Button::new((self.id, "jump-to-latest"))
                                    .variant(if self.unseen > 0 {
                                        ButtonVariant::Default
                                    } else {
                                        ButtonVariant::Secondary
                                    })
                                    .size(ButtonSize::Sm)
                                    .rounded_full()
                                    .shadow(theme.shadows.md.to_vec())
                                    .on_click(move |_, window, cx| match &on_jump {
                                        Some(handler) => handler(window, cx),
                                        None => {
                                            state.update(cx, |state, cx| state.scroll_to_end(cx))
                                        }
                                    })
                                    .child(
                                        lucide(LucideIcon::ArrowDown)
                                            .size(theme.space(3.5))
                                            .text_color(if self.unseen > 0 {
                                                theme.colors.primary_foreground
                                            } else {
                                                theme.colors.secondary_foreground
                                            }),
                                    )
                                    .label(label),
                            ),
                        ),
                )
            });
        apply_style(root, &self.style)
    }
}

/// `child`, prepainted and painted only if `visible` says so when its turn
/// comes, after the elements before it have laid out. It always takes its
/// layout, so `child` must take no room, as an absolute overlay does.
struct PaintWhen {
    visible: Box<dyn Fn(&App) -> bool>,
    child: gpui_kit::AnyElement,
}

impl PaintWhen {
    fn new(visible: impl Fn(&App) -> bool + 'static, child: impl IntoElement) -> Self {
        Self {
            visible: Box::new(visible),
            child: child.into_any_element(),
        }
    }
}

impl gpui_kit::Element for PaintWhen {
    type RequestLayoutState = ();
    type PrepaintState = bool;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&gpui_kit::GlobalElementId>,
        _: Option<&gpui_kit::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (gpui_kit::LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&gpui_kit::GlobalElementId>,
        _: Option<&gpui_kit::InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let visible = (self.visible)(cx);
        if visible {
            self.child.prepaint(window, cx);
        }
        visible
    }

    fn paint(
        &mut self,
        _: Option<&gpui_kit::GlobalElementId>,
        _: Option<&gpui_kit::InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        visible: &mut bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        if *visible {
            self.child.paint(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::StatefulInteractiveElement as _;
    use gpui_kit::{AppContext as _, Context, Render, TestAppContext};

    const ROWS: usize = 400;
    const ROW_HEIGHT: f32 = 40.;

    struct Transcript {
        state: Entity<MessageListState>,
        scrollbar: MessageListScrollbar,
    }
    impl Render for Transcript {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(600.)).h(px(400.)).child(
                MessageList::new("transcript", &self.state, |index, _, _| {
                    div().h(px(ROW_HEIGHT)).child(format!("Row {index}"))
                })
                .scrollbar_handle(&self.scrollbar),
            )
        }
    }

    fn draw(cx: &mut gpui_kit::VisualTestContext) {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }

    /// Rows with a hover action bar, noting which rows built theirs in the
    /// last frame.
    struct Hovered {
        state: Entity<MessageListState>,
        bars: Rc<RefCell<Vec<usize>>>,
    }
    impl Render for Hovered {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let bars = self.bars.clone();
            div().w(px(600.)).h(px(400.)).child(MessageList::new(
                "transcript",
                &self.state,
                move |index, _, _| {
                    let bars = bars.clone();
                    super::super::message::Message::new(("row", index))
                        .author("Arya")
                        .child(format!("Row {index}"))
                        .actions_with(move |_, _| {
                            bars.borrow_mut().push(index);
                            div().size(px(20.)).into_any_element()
                        })
                        .into_any_element()
                },
            ))
        }
    }

    /// While the transcript scrolls, the rows passing under the pointer show
    /// no hover; once it keeps still, the one under the pointer does, at
    /// once and without a pointer move.
    #[gpui_kit::test]
    fn rows_show_no_hover_while_the_transcript_scrolls(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let bars = Rc::new(RefCell::new(Vec::new()));
        let noted = bars.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| Hovered {
            state: cx.new(|cx| MessageListState::new(ROWS, cx)),
            bars: noted,
        });
        view.update(cx, |view, cx| {
            view.state
                .update(cx, |state, cx| state.scroll_to_item(ROWS / 2, cx));
        });
        draw(cx);
        cx.executor().advance_clock(HOVER_SETTLE);
        draw(cx);
        let pointer = point(px(300.), px(200.));
        cx.simulate_mouse_move(pointer, None, gpui_kit::Modifiers::none());
        bars.borrow_mut().clear();
        draw(cx);
        let before = *bars
            .borrow()
            .last()
            .expect("the row under the pointer shows its bar");

        for _ in 0..5 {
            cx.simulate_event(gpui_kit::ScrollEvent {
                position: pointer,
                delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-30.))),
                ..Default::default()
            });
            bars.borrow_mut().clear();
            draw(cx);
            assert!(bars.borrow().is_empty(), "a bar shows mid-scroll");
            cx.executor().advance_clock(HOVER_SETTLE / 4);
        }
        // A wheel notch's gap, not long enough to settle.
        cx.executor().advance_clock(HOVER_SETTLE / 2);
        draw(cx);
        assert!(bars.borrow().is_empty());
        // Nor does an event that leaves the pointer where it was.
        cx.simulate_mouse_move(pointer, None, gpui_kit::Modifiers::none());
        draw(cx);
        assert!(bars.borrow().is_empty());

        cx.executor().advance_clock(HOVER_SETTLE);
        draw(cx);
        let after = *bars.borrow().last().expect("hover is back once still");
        assert!(
            after > before,
            "the row now under the pointer: {after} after {before}"
        );

        // Moving the pointer during a scroll's pause ends it at once.
        cx.simulate_event(gpui_kit::ScrollEvent {
            position: pointer,
            delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-30.))),
            ..Default::default()
        });
        bars.borrow_mut().clear();
        draw(cx);
        assert!(bars.borrow().is_empty());
        cx.simulate_mouse_move(
            pointer + point(px(5.), px(0.)),
            None,
            gpui_kit::Modifiers::none(),
        );
        bars.borrow_mut().clear();
        draw(cx);
        assert!(!bars.borrow().is_empty(), "a pointer move shows hover");
    }

    /// While the scrollbar is held, the rows under the pointer show no
    /// hover, however long it is held; let go, the row under the pointer
    /// shows it at once, without a pointer move.
    #[gpui_kit::test]
    fn rows_show_no_hover_while_the_scrollbar_is_held(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let bars = Rc::new(RefCell::new(Vec::new()));
        let noted = bars.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| Hovered {
            state: cx.new(|cx| MessageListState::new(ROWS, cx)),
            bars: noted,
        });
        view.update(cx, |view, cx| {
            view.state
                .update(cx, |state, cx| state.scroll_to_item(ROWS / 2, cx));
        });
        draw(cx);
        cx.executor().advance_clock(HOVER_SETTLE);
        draw(cx);
        // The scrollbar runs down the rows' right edge.
        let track = point(px(595.), px(200.));
        cx.simulate_mouse_move(track, None, gpui_kit::Modifiers::none());
        draw(cx);
        assert!(
            !bars.borrow().is_empty(),
            "the row under the pointer is hovered"
        );

        cx.simulate_mouse_down(
            track,
            gpui_kit::MouseButton::Left,
            gpui_kit::Modifiers::none(),
        );
        for step in 1..=6 {
            cx.simulate_mouse_move(
                track - point(px(0.), px(step as f32 * 15.)),
                Some(gpui_kit::MouseButton::Left),
                gpui_kit::Modifiers::none(),
            );
            bars.borrow_mut().clear();
            draw(cx);
            assert!(
                bars.borrow().is_empty(),
                "a bar shows while the scrollbar is held"
            );
        }
        // Held still for longer than a scroll takes to settle.
        cx.executor().advance_clock(HOVER_SETTLE * 4);
        bars.borrow_mut().clear();
        draw(cx);
        assert!(
            bars.borrow().is_empty(),
            "a bar shows while the scrollbar is held"
        );

        cx.simulate_mouse_up(
            track - point(px(0.), px(90.)),
            gpui_kit::MouseButton::Left,
            gpui_kit::Modifiers::none(),
        );
        bars.borrow_mut().clear();
        draw(cx);
        assert!(!bars.borrow().is_empty(), "hover is back once let go");
    }

    #[test]
    fn selection_keys_skip_unselectable_rows() {
        let selectable = |index: usize| index % 2 == 1;
        assert_eq!(next_selection("up", None, 6, selectable), Some(Some(5)));
        assert_eq!(next_selection("up", Some(5), 6, selectable), Some(Some(3)));
        assert_eq!(next_selection("up", Some(1), 6, selectable), None);
        assert_eq!(next_selection("down", None, 6, selectable), None);
        assert_eq!(
            next_selection("down", Some(3), 6, selectable),
            Some(Some(5))
        );
        assert_eq!(next_selection("escape", Some(3), 6, selectable), Some(None));
        assert_eq!(next_selection("escape", None, 6, selectable), None);
    }

    /// The thumb describes the whole transcript, not only the rows GPUI has
    /// measured (karyalabs/gpuicn#83).
    #[gpui_kit::test]
    fn the_scrollbar_tracks_position_through_unmeasured_rows(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let scrollbar = MessageListScrollbar::new();
        let handle = scrollbar.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| Transcript {
            state: cx.new(|cx| MessageListState::new(ROWS, cx)),
            scrollbar: handle,
        });
        draw(cx);
        draw(cx);
        let viewport = scrollbar.viewport_bounds().size.height;
        assert!(viewport > px(300.), "viewport measured: {viewport:?}");
        // Only a screen of rows is measured, yet the content height covers all of them.
        assert!(scrollbar.measured_rows() < ROWS / 4);
        let content = scrollbar.content_height();
        let expected = px(ROW_HEIGHT * ROWS as f32);
        assert!(
            (content - expected).abs() < px(ROW_HEIGHT * 2.),
            "content {content:?}, expected about {expected:?}"
        );
        // Following the tail puts the thumb at the end of the track.
        assert_eq!(scrollbar.scrolled(), content - viewport);

        // Jump to the middle: the thumb sits at half the track.
        view.update(cx, |view, cx| {
            view.state.update(cx, |state, cx| {
                state.scroll_to_item(ROWS / 2, cx);
            })
        });
        draw(cx);
        let scrolled = scrolled_px(&scrollbar);
        assert!(
            (scrolled - px(ROW_HEIGHT * (ROWS / 2) as f32)).abs() < px(ROW_HEIGHT),
            "scrolled {scrolled:?}"
        );
        assert!(scrollbar.measured_rows() < ROWS / 2);

        // Dragging the thumb to a quarter of the track lands on that row.
        scrollbar.start_drag();
        scrollbar.set_offset(point(px(0.), -px(ROW_HEIGHT * 100.)));
        assert_eq!(scrolled_px(&scrollbar), px(ROW_HEIGHT * 100.));
        scrollbar.end_drag();
        draw(cx);
        let top = cx.update(|_, cx| view.read(cx).state.read(cx).logical_scroll_top());
        assert!(
            (99..=101).contains(&top.item_ix),
            "scrolled to row {}",
            top.item_ix
        );

        // Dragging to the bottom of the track resumes following the tail.
        scrollbar.start_drag();
        scrollbar.set_offset(point(px(0.), -px(ROW_HEIGHT * ROWS as f32)));
        scrollbar.end_drag();
        draw(cx);
        draw(cx);
        assert!(cx.update(|_, cx| view.read(cx).state.read(cx).is_following_tail()));
        assert_eq!(scrollbar.scrolled(), scrollbar.content_height() - viewport);
    }

    struct Mixed {
        state: Entity<MessageListState>,
        scrollbar: MessageListScrollbar,
    }
    impl Render for Mixed {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(600.)).h(px(400.)).child(
                MessageList::new("mixed", &self.state, |index, _, _| {
                    div()
                        .h(px(mixed_height(index)))
                        .child(format!("Row {index}"))
                })
                .scrollbar_handle(&self.scrollbar),
            )
        }
    }

    /// Short rows in the first half, tall ones in the second, so the average
    /// changes as the reader moves from one to the other.
    fn mixed_height(index: usize) -> f32 {
        if index < ROWS / 2 {
            ROW_HEIGHT
        } else {
            ROW_HEIGHT * 3.
        }
    }

    /// The transcript's distance from its top in pixels, from its own rows.
    fn content_top(cx: &mut gpui_kit::VisualTestContext, view: &Entity<Mixed>) -> f32 {
        let top = cx.update(|_, cx| view.read(cx).state.read(cx).logical_scroll_top());
        (0..top.item_ix).map(mixed_height).sum::<f32>() + f32::from(top.offset_in_item)
    }

    /// Dragging the thumb a few pixels scrolls the content a few pixels, in
    /// short rows and tall ones alike, rather than a whole row at a time.
    #[gpui_kit::test]
    fn dragging_the_thumb_scrolls_by_pixels_not_rows(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let scrollbar = MessageListScrollbar::new();
        let handle = scrollbar.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| Mixed {
            state: cx.new(|cx| MessageListState::new(ROWS, cx)),
            scrollbar: handle,
        });
        draw(cx);
        draw(cx);
        let track = scrollbar.content_height();
        scrollbar.start_drag();
        let mut grabbed = scrolled_px(&scrollbar);
        // Up through the tall rows into the short ones, a few pixels at a time.
        let mut before = content_top(cx, &view);
        let mut moved = Vec::new();
        for _ in 0..400 {
            grabbed -= px(7.);
            scrollbar.set_offset(point(px(0.), -grabbed));
            draw(cx);
            let now = content_top(cx, &view);
            moved.push(before - now);
            before = now;
        }
        // The estimate held still while rows were measured under the drag.
        assert_eq!(track, scrollbar.content_height());
        scrollbar.end_drag();
        // Through rows already measured, the content moves with the pointer.
        assert_eq!(moved[..5], [7.; 5]);
        assert!(
            moved.iter().all(|step| *step >= 0.),
            "the content moved against the pointer: {moved:?}"
        );
        // No step is a jump to the next row: each is the pointer's move
        // scaled to the row it is in, never more than a tall row's share.
        let largest = moved.iter().copied().fold(0., f32::max);
        assert!(largest < ROW_HEIGHT, "largest step {largest}px");
        assert!(moved.iter().filter(|step| **step > 0.).count() > 350);
    }

    /// Rows of the heights a transcript has: one-line messages, long ones,
    /// images, day dividers, in no order the average describes.
    fn varied_height(index: usize) -> f32 {
        [44., 280., 24., 120., 44., 36., 200., 64., 30., 160.][index % 10]
    }

    struct Varied {
        state: Entity<MessageListState>,
        scrollbar: MessageListScrollbar,
    }
    impl Render for Varied {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(600.)).h(px(400.)).child(
                MessageList::new("varied", &self.state, |index, _, _| {
                    div()
                        .h(px(varied_height(index)))
                        .child(format!("Row {index}"))
                })
                .scrollbar_handle(&self.scrollbar),
            )
        }
    }

    /// Dragging the thumb up a few pixels at a time through rows never laid
    /// out before moves the content up with it, step by step: never back
    /// down, and never by a row's worth at once. Guessing a row's height from
    /// the average moved it too far up into a tall row and back down past a
    /// short one.
    #[gpui_kit::test]
    fn dragging_up_through_rows_of_any_height_never_moves_back(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let scrollbar = MessageListScrollbar::new();
        let handle = scrollbar.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| Varied {
            state: cx.new(|cx| MessageListState::new(ROWS, cx)),
            scrollbar: handle,
        });
        draw(cx);
        draw(cx);
        let content_top = |cx: &mut gpui_kit::VisualTestContext| {
            let top = cx.update(|_, cx| view.read(cx).state.read(cx).logical_scroll_top());
            (0..top.item_ix).map(varied_height).sum::<f32>() + f32::from(top.offset_in_item)
        };
        scrollbar.start_drag();
        let mut grabbed = scrolled_px(&scrollbar);
        let mut before = content_top(cx);
        let mut moved = Vec::new();
        for _ in 0..300 {
            grabbed -= px(7.);
            scrollbar.set_offset(point(px(0.), -grabbed));
            draw(cx);
            let now = content_top(cx);
            moved.push(before - now);
            before = now;
        }
        scrollbar.end_drag();
        assert!(
            moved.iter().all(|step| *step >= 0.),
            "the content moved back down: {moved:?}"
        );
        let largest = moved.iter().copied().fold(0., f32::max);
        assert!(largest <= 7.5, "largest step {largest}px: {moved:?}");
    }

    /// Past the end of the measured rows, as when a drag's frozen estimate
    /// is taller than the rows turned out to be, the position is the end of
    /// the last row.
    #[test]
    fn a_position_past_the_last_row_is_the_end_of_it() {
        let mut model = ScrollbarModel {
            count: 3,
            ..ScrollbarModel::default()
        };
        for (index, height) in [(0, px(40.)), (1, px(60.)), (2, px(30.))] {
            model.record(index, height);
        }
        let average = model.average_row_height().unwrap();
        for scrolled in [px(130.), px(131.), px(500.)] {
            assert_eq!(
                model.offset_at(scrolled, average),
                ListOffset {
                    item_ix: 2,
                    offset_in_item: px(30.),
                },
                "{scrolled:?}"
            );
        }
        // Within the rows it is as before.
        assert_eq!(
            model.offset_at(px(50.), average),
            ListOffset {
                item_ix: 1,
                offset_in_item: px(10.),
            }
        );
    }

    struct Bottom {
        state: Entity<MessageListState>,
        scrollbar: MessageListScrollbar,
    }
    impl Render for Bottom {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(600.)).h(px(400.)).child(
                MessageList::new("bottom", &self.state, |index, _, _| {
                    div()
                        .h(px(varied_height(index)))
                        .child(format!("Row {index}"))
                })
                .scrollbar_handle(&self.scrollbar),
            )
        }
    }

    /// In a bottom-aligned list, a thumb dragged up through short rows, back
    /// to the tail and a little up again without letting go lands on a row,
    /// though the estimate it froze at the start is taller than the rows.
    #[gpui_kit::test]
    fn reversing_a_drag_at_the_tail_lands_on_a_row(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let scrollbar = MessageListScrollbar::new();
        let handle = scrollbar.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| Bottom {
            state: cx.new(|cx| {
                MessageListState::new(ROWS, cx).with_alignment(gpui_kit::ListAlignment::Bottom)
            }),
            scrollbar: handle,
        });
        draw(cx);
        draw(cx);
        scrollbar.start_drag();
        let tail = scrolled_px(&scrollbar);
        let mut grabbed = tail;
        for _ in 0..60 {
            grabbed -= px(7.);
            scrollbar.set_offset(point(px(0.), -grabbed));
            draw(cx);
        }
        // Back to the tail, past it, then a little up, still held.
        for offset in [tail, tail + px(40.), tail - px(3.), tail - px(9.)] {
            scrollbar.set_offset(point(px(0.), -offset));
            draw(cx);
            let top = cx.update(|_, cx| view.read(cx).state.read(cx).logical_scroll_top());
            assert!(top.item_ix <= ROWS, "{top:?}");
        }
        scrollbar.end_drag();
        draw(cx);
    }

    struct Detached {
        state: Entity<MessageListState>,
        jumps: Rc<RefCell<usize>>,
        row_clicks: Rc<RefCell<usize>>,
    }
    impl Render for Detached {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let jumps = self.jumps.clone();
            let row_clicks = self.row_clicks.clone();
            div().w(px(600.)).h(px(400.)).child(
                MessageList::new("detached", &self.state, move |index, _, _| {
                    let row_clicks = row_clicks.clone();
                    div()
                        .id(("row", index))
                        .h(px(ROW_HEIGHT))
                        .on_click(move |_, _, _| *row_clicks.borrow_mut() += 1)
                        .child(format!("Row {index}"))
                })
                .show_jump(true)
                .on_jump(move |_, _| *jumps.borrow_mut() += 1),
            )
        }
    }

    /// With `on_jump`, the pill hands the jump to the application, which may
    /// need to load the newest page first (karyalabs/gpuicn#97). The row under
    /// the pill doesn't get the click as well.
    #[gpui_kit::test]
    fn the_jump_pill_runs_on_jump_instead_of_scrolling(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let jumps = Rc::new(RefCell::new(0));
        let row_clicks = Rc::new(RefCell::new(0));
        let (count, row_count) = (jumps.clone(), row_clicks.clone());
        let (view, cx) = cx.add_window_view(move |_, cx| Detached {
            state: cx.new(|cx| MessageListState::new(ROWS, cx)),
            jumps: count,
            row_clicks: row_count,
        });
        draw(cx);
        draw(cx);
        // At the loaded end, `show_jump` still shows the pill.
        assert!(cx.update(|_, cx| view.read(cx).state.read(cx).is_following_tail()));
        cx.simulate_click(point(px(300.), px(372.)), gpui_kit::Modifiers::default());
        draw(cx);
        assert_eq!(*jumps.borrow(), 1);
        assert_eq!(*row_clicks.borrow(), 0, "the row under the pill");
        cx.simulate_click(point(px(100.), px(372.)), gpui_kit::Modifiers::default());
        assert_eq!(
            *row_clicks.borrow(),
            1,
            "beside the pill, the row is clicked"
        );
    }

    /// A transcript that opens away from its end, as a channel opened at its
    /// first unread message does. After the list, in every frame, it notes
    /// how many jump pills the frame has: the test window draws again by
    /// itself whenever something asks it to, so only these notes tell what
    /// each frame showed.
    struct OpenedAt {
        state: Entity<MessageListState>,
        frames: Rc<RefCell<Vec<usize>>>,
    }
    impl Render for OpenedAt {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            use gpui_kit::test::TestQueryExt as _;
            let frames = self.frames.clone();
            div()
                .w(px(600.))
                .h(px(400.))
                .child(MessageList::new("opened", &self.state, |index, _, _| {
                    div().h(px(ROW_HEIGHT)).child(format!("Row {index}"))
                }))
                .child(
                    gpui_kit::canvas(
                        |_, _, _| {},
                        move |_, _, window, _| {
                            let pills = window.find_all_by_label("Jump to latest").len();
                            frames.borrow_mut().push(pills);
                        },
                    )
                    .absolute()
                    .size(px(1.)),
                )
        }
    }

    /// The pill shows from the first frame of a transcript opened away from
    /// its end, not from a frame later.
    #[gpui_kit::test]
    fn the_jump_pill_shows_in_the_first_frame_away_from_the_end(cx: &mut TestAppContext) {
        cx.update(super::super::theme::init);
        let frames = Rc::new(RefCell::new(Vec::new()));
        let noted = frames.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| OpenedAt {
            state: cx.new(|cx| {
                let mut state = MessageListState::new(ROWS, cx);
                state.scroll_to_item(ROWS / 2, cx);
                state
            }),
            frames: noted,
        });
        cx.run_until_parked();
        let noted = frames.borrow().clone();
        assert!(!noted.is_empty());
        assert!(
            noted.iter().all(|pills| *pills == 1),
            "pills in each frame: {noted:?}"
        );
        // Back at the end, the pill goes.
        view.update(cx, |view, cx| {
            view.state.update(cx, |state, cx| state.scroll_to_end(cx))
        });
        cx.run_until_parked();
        cx.update(|window, _| {
            use gpui_kit::test::TestQueryExt as _;
            assert!(window.find_all_by_label("Jump to latest").is_empty());
        });
    }

    #[gpui_kit::test]
    fn content_height_matches_height_before_and_prunes_shrunk_count(_cx: &mut TestAppContext) {
        let mut model = ScrollbarModel {
            viewport: Bounds::new(point(px(0.), px(0.)), size(px(600.), px(100.))),
            inset: px(12.),
            count: 100,
            ..Default::default()
        };
        for (ix, h) in [(0, 40.), (5, 80.), (50, 120.), (99, 60.)] {
            model.record(ix, px(h));
        }
        let average = model.average_row_height().expect("has heights");
        assert_eq!(
            model.content_height(),
            (model.height_before(model.count, average) + model.inset * 2.)
                .max(model.viewport.size.height)
        );
        // Simulate shrinking count without yet running capture(): fallback stays exact.
        model.count = 40;
        let average = model.average_row_height().expect("has heights");
        assert_eq!(
            model.content_height(),
            (model.height_before(model.count, average) + model.inset * 2.)
                .max(model.viewport.size.height)
        );
        // Pruning as capture() does removes stale entries and restores height_sum.
        model.prune(model.count);
        assert_eq!(model.heights.len(), 2);
        let average = model.average_row_height().expect("has heights");
        assert_eq!(
            model.content_height(),
            (model.height_before(model.count, average) + model.inset * 2.)
                .max(model.viewport.size.height)
        );
    }

    /// Checks every node's cached count, sum and height, and the AVL
    /// balance invariant; returns the subtree's height.
    fn assert_balanced(node: Option<&HeightNode>) -> i32 {
        let Some(node) = node else {
            return 0;
        };
        let left = assert_balanced(node.left.as_deref());
        let right = assert_balanced(node.right.as_deref());
        assert!(
            (left - right).abs() <= 1,
            "node {} unbalanced: {left} vs {right}",
            node.index
        );
        assert_eq!(i32::from(node.avl_height), left.max(right) + 1);
        assert_eq!(
            node.sub_count,
            1 + HeightNode::count(node.left.as_deref()) + HeightNode::count(node.right.as_deref())
        );
        assert!(node.left.as_deref().is_none_or(|l| l.index < node.index));
        assert!(node.right.as_deref().is_none_or(|r| r.index > node.index));
        left.max(right) + 1
    }

    #[test]
    fn height_tree_matches_btreemap_reference() {
        let mut tree = HeightTree::default();
        let mut reference = std::collections::BTreeMap::<usize, f32>::new();
        let mut seed = 0x1234_5678_9abc_def0_u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            seed
        };
        for step in 0..1000 {
            let ix = (next() % 500) as usize;
            let h = 20.0 + ((next() % 180) as f32);
            tree.insert(ix, px(h));
            reference.insert(ix, h);
            if step % 40 == 39 {
                // Mostly small cuts off the top, as when rows go, sometimes
                // deep ones.
                let max = reference.keys().next_back().copied().unwrap_or(0);
                let limit = if next() % 4 == 0 {
                    (next() % 450) as usize
                } else {
                    max.saturating_sub((next() % 40) as usize)
                };
                tree.prune(limit);
                reference.split_off(&limit);
            }
            assert_balanced(tree.root.as_deref());
            assert_eq!(tree.len(), reference.len());
            assert_eq!(tree.max_index(), reference.keys().next_back().copied());
            let ref_sum: f64 = reference.values().map(|&v| f64::from(v)).sum();
            assert!((tree.sum() - ref_sum).abs() < 1e-6);
            if step % 5 == 0 {
                let end = (next() % 550) as usize;
                let ref_prefix = reference
                    .range(..end)
                    .fold((0usize, 0.0f64), |(c, s), (_, &v)| {
                        (c + 1, s + f64::from(v))
                    });
                let got = tree.prefix(end);
                assert_eq!(got.0, ref_prefix.0);
                assert!((got.1 - ref_prefix.1).abs() < 1e-6);

                // Below the largest index too, so rows at or past `count`
                // are skipped.
                let count = 1 + (next() % 550) as usize;
                let avg = if reference.is_empty() {
                    40.0
                } else {
                    ref_sum / reference.len() as f64
                };
                let scrolled = (next() % 40_000) as f64;
                let got_off = tree.offset_at(scrolled, count, avg);
                let mut top = 0.0f64;
                let mut nxt = 0usize;
                let last = count - 1;
                let mut expected = None;
                for (&i, &ht) in reference.range(..count) {
                    let gap = avg * (i - nxt) as f64;
                    if scrolled < top + gap {
                        break;
                    }
                    top += gap;
                    if scrolled < top + f64::from(ht) {
                        expected = Some(ListOffset {
                            item_ix: i,
                            offset_in_item: px((scrolled - top) as f32),
                        });
                        break;
                    }
                    top += f64::from(ht);
                    nxt = i + 1;
                }
                let expected = expected.unwrap_or_else(|| {
                    if nxt > last {
                        let ht = reference.get(&last).map_or(avg, |&v| f64::from(v));
                        ListOffset {
                            item_ix: last,
                            offset_in_item: px(ht.min(scrolled - (top - ht)).max(0.) as f32),
                        }
                    } else {
                        let rows = ((scrolled - top) / avg).max(0.).floor() as usize;
                        let item_ix = (nxt + rows).min(last);
                        ListOffset {
                            item_ix,
                            offset_in_item: px(
                                (scrolled - top - avg * (item_ix - nxt) as f64).max(0.) as f32
                            ),
                        }
                    }
                });
                assert_eq!(got_off.item_ix, expected.item_ix);
                assert!(
                    (f32::from(got_off.offset_in_item) - f32::from(expected.offset_in_item)).abs()
                        < 1e-2
                );
            }
        }
    }

    fn scrolled_px(scrollbar: &MessageListScrollbar) -> Pixels {
        -scrollbar.offset().y
    }
}
