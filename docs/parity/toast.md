# Toast parity

Visual reference: shadcn/ui 4.19.0, Neutral Nova. Implementation:
`crates/ui/registry/toast/toast.rs`, using GPUI Kit 0.6.4.

A retained ToastState owns Kit notification entries and expiry tasks. The application pushes or dismisses notifications by ID. gpuicn renders Nova titles, descriptions and dismissal controls; a timeout is optional.

`Notice::on_dismiss` reports why a notification left (`NoticeDismissal`:
Action, Cancel, Close, Timeout, Dismissed or Replaced; `by_reader` is true for
Cancel and Close), and `ToastState::contains(id)` says whether one is still
queued or on screen. `set_placement` moves the stack to a corner or edge
(bottom left by default) and `set_inset` sets its distance from the window
edges, such as to clear a composer.

`Notice::placement` shows one notification at a position of its own, and
`set_placement_inset` sets that position's distance from the edges. Sonner has
one position per toast too; there each is a list of its own, and here each is a
stack with its own hover, keyboard focus and timeouts. An ID is one
notification wherever it shows: pushing it with another position moves it.
Where two positions on one edge would overlap, as on a phone, they follow one
another, the named position at the edge. In tab order the top comes before the
bottom. `Notice::media` puts an element before the title; it is part of the
alert, so give an avatar beside the person's name no more words than that.

The Rust source and Usage example define the supported API. Browser DOM/CSS behavior,
exact exit animations and cross-platform screen-reader parity are not implied by
the native component.
