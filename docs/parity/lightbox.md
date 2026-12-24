# Lightbox parity

shadcn/ui has no image viewer. Implementation:
`crates/ui/registry/lightbox/lightbox.rs`, using GPUI Kit 0.8.1's dialog host
for the modal layer and focus return.

`lightbox(id, &handle, &state, actions, window, cx)` mounts a full-window
viewer over a near-black backdrop, opened and closed with a `DialogHandle`
like `dialog`. Keep it mounted while closed. A top bar shows the file name, an
optional caption, "N of M", zoom out, the zoom percentage, zoom in, the
caller's `actions` (such as Download) and Close. With more than one image,
round previous and next buttons sit at the sides.

`LightboxState` holds `LightboxImage`s with an `ImageSource` the application
has already resolved, such as a cached file or an authenticated URL; the
viewer never fetches. Call `show(index)` for the clicked image before opening.
Each image starts fitted to the window. Zoom runs from 1× to 8×, and the image
pans only as far as its zoomed edges, so it never leaves the window.

Keyboard: Left and Right show the previous and next image, wrapping; `+` and
`-` zoom, `0` fits again, Shift with an arrow pans a zoomed image, and Escape
closes and returns focus to where it was. Mouse: the wheel zooms, dragging
pans a zoomed image, and a double-click toggles between fitted and 2×.
`LightboxEvent::Change` reports the index after paging.

`LightboxState::set_layout(LightboxLayout::Strip)` lays the images out as one
column instead, like the pages of a document: the widest is fitted to the
stage's width inside a 24 px margin at zoom 1, the others keep their size
relative to it, and 12 px separate them. The wheel and the trackpad scroll the
column by what they report (a wheel's line is the window's line height), never
by a page, and never zoom; Ctrl or Cmd with the wheel zooms at the pointer,
from 0.25× to 8×, keeping the point under it in place, and the zoom buttons and
`+`, `-` and `0` zoom around the middle of the stage. Left and Right go to the
top of the previous and next image without wrapping, Up and Down scroll 48 px,
Page Up and Page Down a stage less 48 px, Home and End to either end, and
dragging moves the column like a hand tool. "N of M" and
`LightboxEvent::Change` follow the image most in view. The previous and next
buttons are hidden. Only the images on screen are laid out, so a long strip
stays cheap; `visible()` lists them and `drawn_size(index)` gives the size each
is drawn at, for an application that renders pages lazily and sharper as it
zooms. `replace_images` swaps in such renders without moving the reader. The
reader's place is kept as an image and a fraction of it, not in pixels, so
`show` before the first render, a resized window or images of new sizes all
keep the same spot on the same image. An image of unknown size is a square as
wide as the widest image. `set_images` starts a strip over at zoom 1.

The viewer covers the window, title area included, so its bar works as a title
bar: dragging it moves the window, a double-click zooms it, and on
client-decorated Linux a right-click opens the window menu, through
`title_bar::window_drag_area`; the bar's buttons keep their clicks. The bar
starts clear of macOS's traffic lights (`traffic_light_inset`). It doesn't
show the window's own controls where the app draws them (Windows, Linux under
client-side decorations): the viewer's Close stays the only ✕ in the bar, so it
can't be mistaken for the window's. In a window that draws its own shadow and border, the popup,
the backdrop (rounded as the frame), the stage and its zoom anchor all use the
window's content area (`primitives::window_content`), not the whole surface.
