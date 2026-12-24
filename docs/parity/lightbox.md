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
Zoom, in both layouts, is the drawn size over the image's natural size: 100%
is one image pixel to one logical pixel, as in a browser, and `zoom()`,
`set_zoom()` and the percentage in the bar all mean that. Give each image its
`dimensions`; one without is measured by its decoded picture once it is loaded
(a `Render`, `Resource` or `Custom` source), and until then the bar shows no
percentage. Each image starts fitted to the window inside a margin, never above
its natural size, so a 4000 px photo in a 1200 px window says 23% and a small
icon 100%. Fitted, it stays fitted as the window resizes; zoomed, it keeps its
percentage. It zooms from its fitted size up to 500% of its natural size, or 8×
its fitted size if more, and pans only as far as its zoomed edges, so it never
leaves the window: past its fitted size it pans and shows the hand, at any
percentage. For a picture shrunk to fit, the percentage is a button ("Actual
size" or "Fit to window") that goes between fitted and 100%. One that fits at
100% has it only while it is zoomed, to go back; at 100% it is a status.

Keyboard: Left and Right show the previous and next image, wrapping, each
fitted; `+` and `-` step through round zooms (as in a strip, below), no lower
than the fitted size, `0` shows 100% and fits again a picture that fits at
100%, Shift with an arrow pans a zoomed image, and Escape closes and returns
focus to where it was. Mouse: the wheel zooms smoothly, dragging pans a zoomed
image, and a double-click goes between fitted and 100% for a picture shrunk to
fit, and between fitted and 2× for one that fits.
`LightboxEvent::Change` reports the index after paging.

`LightboxState::set_layout(LightboxLayout::Strip)` lays the images out as one
column instead, like the pages of a document, 12 px apart. Zoom 1 (100%) is
each image's natural size, as a PDF viewer's actual size, so images of
different sizes keep their real proportions. It opens as a PDF viewer's
automatic zoom: the image it opens at fitted to the stage's width inside a 24
px margin, but no larger than 125% (`STRIP_OPEN_MAX`), so one page much wider
than the rest doesn't shrink them, and it keeps fitting as the window resizes
until the reader zooms; from then the zoom stays and the reader's place is
kept. The percentage is a button ("Actual size" or "Fit to width" as its
tooltip): anywhere but 100% it shows 100%, and at 100% it fits the image shown
to the stage's width, past 125%, and keeps fitting it. `reset_zoom` goes back
to how the strip opened. The wheel and the trackpad scroll the column by what
they report (a wheel's line is the window's line height), never by a page, and
never zoom; Ctrl or Cmd with the wheel zooms smoothly at the pointer, from 10%
to 500% (or as far as fitting the width needs, for an image much wider or
narrower than the window), keeping the point under it in place. The zoom
buttons, `+` and `-` step through round zooms from wherever it is (10, 25, 33,
50, 67, 75, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500, 600, 800%)
around the middle of the stage, and `0` goes to 100%. Left and Right go to the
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
wide as the widest image, or 800 px when no size is known; give `dimensions`
for a true 100%. `set_images` starts a strip over as it opened.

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
