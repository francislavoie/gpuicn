# Changelog

Notable changes to gpuicn. Detailed notes for each release are in
[docs/releases](docs/releases/). Installed source never updates itself; run
`gpuicn diff` after upgrading to see what a release changes in your copy.

## Unreleased

### Added

- Lightbox: the bar moves the window as a title bar does, since the viewer covers the window's own title area: drag it to move the window, double-click to zoom it, and on client-decorated Linux right-click for the window menu. Its buttons keep their clicks. It leaves room for macOS's traffic lights.
- Theme: `primitives::window_insets(window)` and `window_content(window)` give the window's content area inside a client-decorated window's shadow and border, for layers that cover the window.
- Lightbox: the percentage is a button that switches between 100% and fitting (a strip's width, or one image's window), with `actual_size()`, `fit_width()` and `toggle_actual_size()` on `LightboxState`, and the strings `UiText::ActualSize`, `FitWidth`, `FitWindow`, `ZoomActualSize`, `ZoomFitWidth` and `ZoomFitWindow`.

### Changed

- Attachment: the action (`Attachment::action`) is a proper button: on a file card it fills the card's end, 40px wide and the card's height, behind a divider, with the primary color as its fill on hover and keyboard focus and a stronger icon at rest. Its icon and fill keep 3:1 against the card in light, dark and app themes. On an image it is a 32px square.
- Lightbox: zoom is now the drawn size over the image's natural size in both layouts, so 100% is one image pixel per logical pixel, as in a browser; `zoom()`, `set_zoom()` and the percentage change meaning. One image still opens fitted to the window, never above its natural size, and now says so (a 4000 px photo in a 1200 px window says 23%); it stays fitted as the window resizes, and once zoomed keeps its percentage. Its percentage is a button: anywhere but 100% it shows 100%, and at 100% it fits a picture that is larger than the window, `0` shows 100%, a double-click goes between fitted and 100% (2× for a picture that fits), `+` and `-` step through round zooms from its fitted size up to 500% (`MAX_IMAGE_ZOOM`) or 8× its fit if more, and an image given no size is measured by its decoded picture, with no percentage until it is. A strip (`LightboxLayout::Strip`) shows each image at its natural size at 100%, instead of the widest fitted to the window, so pages of different sizes keep their real proportions; give `dimensions` for a true 100%. It opens with the image it opens at fitted to the width, but no larger than 125% (`STRIP_OPEN_MAX`), and follows the window until the reader zooms. Its range is 10% to 500% (`MIN_STRIP_ZOOM`, new `MAX_STRIP_ZOOM`), or as far as fitting the width needs; `0` goes to 100% and `reset_zoom` back to how it opened. Ctrl or Cmd with the wheel stays smooth in a strip.

### Fixed

- Lightbox and Toast: in a window that draws its own shadow and border (Linux under client-side decorations, floating), the viewer and the toasts lie inside the window's content instead of over the shadow, where the window's frame cut off the viewer's title and the toasts' edges.
- Select, Popover and Menu: in a dialog their popups show above it, where they opened underneath and couldn't be seen.
- Select: pressing the trigger of an open list closes it, where the list opened again at once.

## 0.16.3

### Added

- Toast: `Notice::placement(placement)` shows one notification at another corner or edge than the rest, such as one that needs an answer at the top. Each position is a stack of its own, so hovering one pauses only its timeouts, and positions that would overlap in a narrow window follow one another. `ToastState::set_placement_inset(placement, horizontal, vertical, cx)` sets one position's distance from the window's edges, such as to stay below a title bar.
- Toast: `Notice::media(...)` leads a notification with an element, such as an avatar or an icon.
- Avatar Group: `face_tooltips(true)` shows each face's own name on hover, and on the `+N` chip the names it stands for, instead of one tooltip with every name.

### Fixed

- Message List: a click on the jump pill no longer also clicks the message under it, such as a picture that opened.
- OTP Field: pasting a code works in a browser, where it did nothing.

## 0.16.2

### Added

- Menu: the keys an item shows run it while the menu is open, also with modifiers (`shift-r`) and also from inside a closed submenu at any depth. The open level comes first, and a letter that type-ahead uses there still moves the highlight. A shortcut the app's keymap handles runs once, from the keymap.

### Fixed

- Menu: an open menu closes when focus moves elsewhere, such as to a dialog opened by a shortcut; it used to stay lit over the dialog. When the dialog gives focus back, it goes to what had it before the menu.
- Menu: a shortcut given as a lone capital, such as `"R"`, is drawn as that key, not as Shift and the key.

## 0.16.1

### Fixed

- Input group and Number field: a focused field keeps its own fill. The focus ring, painted under the whole box, showed through and filled the field with the ring color, hiding the text. `focus::field_shown` now makes the fill opaque for every text field.

## 0.16.0

### Added

- Message: `Message::copy_source(key)` and `set_copy_sources(cx, ...)`: a selection that takes in a whole message copies the app's source for it, such as its Markdown, after the prefix; part of a message still copies the rendered text. `selection_copy_text(window, cx)` returns what a copy takes, for an app's own Quote or Reply, and `join_copy_prefix` puts a source that starts with a Markdown block on the line below its prefix. A `QuotedMessage` copies as a Markdown quote.

### Changed

- Runtime pins: GPUI Kit `=1.1.0` (was `=1.0.0`), still on GPUI 0.3.0.

### Fixed

- Message: a selection across a transcript highlights each message's author name and time, which it used to skip while still copying them, and a copy prefixes only the messages whose start it took in. A press, double click or triple click on blank space in a message's body selects from the nearest text, as in a browser. Headings and table cells show the text cursor over their text.

## 0.15.8

### Changed

- Composer: the suggestion list is at most about six entries tall instead of nine, so the message being answered stays in sight above it, and Up and Down scroll it to keep the highlighted entry in view (they walked past its edge before). A rule sets each later section apart, so `@here` and `@channel` under their own heading never read as one more person.

## 0.15.7

### Added

- Theme: a small built-in code highlighter for Markdown code blocks in builds without GPUI Kit's `syntect` or `tree-sitter`, such as the web, where those grammars cost megabytes. It colors keywords, strings, comments, numbers, calls, type names and keys in the common languages of chat (Rust, JavaScript and TypeScript, Go, the C family, Java, Kotlin, Swift, Python, Ruby, shell, SQL, JSON, YAML, TOML, CSS, HTML and XML), and tints a diff's added and removed lines. The theme installs it whenever it changes, unless a highlighter is already installed. `theme::highlight::highlight` runs it directly.
- Avatar: `Avatar::initials(name)` shows up to two letters of the name ("Ada Lovelace" is "AL") on a soft color picked from the name, instead of a grey fallback. `UiTheme::identity_colors(seed)` gives the same fill and text pair to other components.
- Markdown: `EntityLinks::highlight_colors(fill, text)` fills highlighted chips with colors of the application's own, for highlights that are not mentions, such as search hits.
- Message: `actions_inset(true)` keeps the hover action bar inside the row's top edge instead of over the row above, for a row under a divider's label or the bottom of a code block.
- Message: `new_messages_day_divider(id, day, label, cx)` draws one line for a day whose first message is also the first unread: the new-messages rule with the date pill in its middle, in place of a day divider right above the new-messages rule.

### Changed

- Input, Textarea, Number Field, Input Group and the time field: focus is one crisp 2px line in the ring color instead of a 1px border inside a 3px translucent halo, which read as a heavy double outline on every click.
- Button: the light-mode `Destructive` fill is 14% instead of 10%, with a hairline border, so it no longer reads as a washed-out pink.
- Avatar: presence dots are smaller (10, 11 and 14px for the Sm, Default and Lg sizes, and at most 12px for other widths) and the larger ones sit 2px past the corner, so they no longer cut into two-letter initials.
- Theme: pictures drawn with `clipped_image` (attachments, embeds, avatars) get a faint hairline edge in dark mode, so a bright picture keeps its edge on a dark page. `ControlColors::image_border` sets it.
- Markdown: a `---` rule is a hairline with about a line of room around it, as in a chat message, instead of two blank lines' worth.

## 0.15.6

### Added

- Lightbox: `LightboxState::set_layout(LightboxLayout::Strip)` shows the images as one scrolling column, as a document viewer shows pages, fitted to the stage's width. The wheel and the trackpad scroll it by their own amounts; Ctrl or Cmd with the wheel zooms at the pointer, and the zoom buttons and keys zoom keeping the place being read. Left and Right go to the top of the previous and next image, Up, Down, Page Up, Page Down, Home and End scroll, and "N of M" follows the image most in view. `visible()` and `drawn_size(index)` tell an application which images to render and how sharp. The reader's place is kept as an image and a fraction of it, so a resized window or `show` before the first render lands on the same spot. The default layout, `Single`, is unchanged.
- Lightbox: `LightboxState::replace_images` swaps in new images, such as a sharper render, keeping the image shown, the zoom, the pan and a strip's scroll.

## 0.15.5

### Changed

- Faster hot paths, with no change to what is drawn: a tooltip that never showed no longer redraws its view on a hover exit, press or scroll; Message List's scrollbar content height is O(1); Markdown tables cache their column widths; Emoji Picker, Command and Select filter without allocating per item, and Emoji Picker finds a name in O(1).
- Message List: the scrollbar forgets the measured heights of rows past the end when the list shrinks, so its thumb follows the rows the list has now. A list that empties and refills measures its rows again.
- Fewer entities and listeners: Message rows, Hover Popover and Show More no longer create an entity each, the sidebar keeps its rows' focus handles from frame to frame, and anchored tooltips share one set of window listeners per view instead of four per trigger. A message row's hover and press, and a hover popover's open state, still live only while the row is drawn: a row or popover that leaves the screen, such as in a channel switched away from by keyboard, comes back unhovered and closed. A popover closed this way doesn't call `on_open_change`, as before.
- Tooltip: a press or scroll on an anchored tooltip's trigger hides the tooltip in the capture phase, so it hides even when a control inside the trigger stops the event. Where triggers cover the very same bounds, the one painted last shows its tooltip.
- Input and Textarea: the element's props (disabled, read-only, label, theme colors, text alignment and the right-click menu) are pushed into the input state only when they change, not on every frame. A change made directly on the state, such as `set_disabled` or `set_editor_style`, now sticks until the element's props change.
- Theme: `primitives::image_id` gives a different id to each kind of `ImageSource` (`gpuicn-image-resource`, `-render`, `-data` and `-custom`) instead of one hashed `gpuicn-image` id. Code that matched on the old id must use the new ones.
- Select: the list of options is virtualized, so a Select, Combobox or Autocomplete with thousands of options opens and filters without building a row for each. Opening it, or moving with the arrow keys, Home or End, scrolls the highlighted option into view. Filtering caches its result until the query or the options change.
- GIF Picker: only the GIFs on or near the screen are drawn, and the grid's layout is kept between frames and extended as more GIFs load. A GIF scrolled off the screen and back starts its animation again.
- Markdown: a table cell or heading holding only plain, bold, italic or struck-through text is drawn as styled text without a nested Markdown view, when the app sets no `MarkdownBlocks::inline` renderer. With one, the renderer still draws every cell and heading.
- Message List: the scrollbar keeps the measured row heights in a balanced tree, so its position and the row under a drag are found in logarithmic time in long transcripts.
- Command: filtering groups the matching items in one pass, and compares ASCII labels without allocating.

### Removed

- Popover: the hidden `HoverPopoverState` type, which only `HoverPopover` used internally. Nothing replaces it; a hover popover's state is private.

## 0.15.4

### Added

- Attachment: `Attachment::action(icon, label, on_click)` adds a small button of the application's own inside the card, at its end, such as Download on a card whose click opens a preview. It is vertically centred on a file card and sits in the top corner of an image beside Remove. `label` is its tooltip and accessible name, Tab reaches it, and its click is its own: the card's `on_click` doesn't run.

### Changed

- Attachment: a file card that cuts its name off with an ellipsis names the file in full in a tooltip on hover, with the usual delay. The card measures the name against the room it got, so a name that fits shows no tooltip, and an image card, which shows no name, never does.

### Fixed

- Drawer: a click while a drawer fades out after closing, such as the first click after Escape, reaches what is under it instead of being swallowed by the fading backdrop. While it closes, the backdrop and panel no longer occlude or take presses; the fade looks the same, and focus still returns once the exit ends.

## 0.15.3

### Added

- Lightbox: `LightboxState::set_context_menu(|index, image, window, cx| items)` opens the app's menu, such as Copy image or Save image as, on a right-click on the image shown. gpuicn adds no entries of its own, an empty list shows no menu, and a right-click never closes the viewer. Without it nothing changes.
- Collapsible: `ShowMore::divider_button()` shows Show more and Show less as Mattermost does, an outlined button with its chevron centred on a rule across the content's width. The whole row, at least 32px tall, takes the click and hovers as one. The default toggle is unchanged.

### Changed

- Collapsible: a `ShowMore` the reader expanded stays expanded when its content leaves the screen and comes back, such as a long message in a channel opened again, for as long as the app runs. It is remembered by id, like whether the content overflows. An app that passes `expanded(..)` still decides.

## 0.15.2

### Added

- Collapsible: `ShowMore::estimated_height(height)` takes a rough height for content not yet measured, such as one from its line count, so long content starts collapsed, with its Show more link, in its first frame. The measured height replaces it once the content lays out.
### Fixed

- Message List: the "Jump to latest" pill shows in the first frame of a transcript that opens away from its end, such as a channel opened at its first unread message, instead of one frame later. Whether the reader is scrolled up is now read after the rows lay out in the same frame.
- Collapsible: a `ShowMore` whose content showed before, such as a long message in a channel opened again, is collapsed with its Show more link in its first frame instead of one frame later. It remembers by id whether its content overflowed when last measured.

## 0.15.1

### Added

- Menu: a panel is at most `MENU_MAX_HEIGHT` (560px at the default spacing)
  tall, or `MenuState::max_height`, and scrolls past it, so a long menu no
  longer runs the height of a tall window; the cap grows with the theme's
  spacing. A fade a row tall over the top or bottom edge shows there is more
  to scroll to, from the first frame, and a row picked with the keyboard
  scrolls into view.
- Menu: `MenuState::compact()` keeps rows with an icon at 32px and tightens
  the gap around separators, for long menus such as a chat message's.
- Menu: `MenuState::consume_dismissing_press()` lets a left press outside
  the menu only close it, so it does not also click what is under it; a
  right press, or a press on another menu's trigger, still reaches it.
- Button: `Button::opens_menu()`, and `press::opens_menu()` for any element,
  mark a menu trigger, so a press on it that closes another menu opens its
  own in the same click. A `Menu` button is one already.

### Fixed

- Message List: dragging the scrollbar thumb scrolls the transcript by pixels, as far as the thumb moves, instead of jumping a whole message at a time and sometimes back. A click on the track still goes to that point of the transcript. Dragging up through rows not seen yet moves the content one way only, by those rows' real heights, which the scrollbar now reads from the rows the list lays out above and below the viewport. A drag held past the end of the rows, as when the estimate frozen at its start is taller than the rows turned out to be, stops at the last row.
- Message List, Message: rows under a still pointer no longer flash their hover highlight, action bar and gutter time one after another while the list scrolls. The list pauses row hover in its window while it moves (`theme::primitives::pause_row_hover`), and the row under the pointer shows its hover 80 ms after the list stops, or as soon as the pointer moves. While the scrollbar's thumb or track is held, rows show no hover at all, until it is let go.
- Message: rows with a copy prefix scroll into view without a stall on Linux. Their invisible copy-group markers use characters interface fonts have, so the text system no longer tries every installed font for each row; in Matty's transcript with about 380 fonts installed, the median scroll frame went from 22 ms to 8.5 ms. Each marker carries a token only this process knows, so text a message carries, even a well-formed marker, is copied as written and can't change what a reader pastes.
- Resizable: the panes take their asked sizes in the frame the group first shows and in the frame after a resize, instead of both starting at their minimum size (or the old extent) and moving a frame later. Once the group has measured itself it draws again if the handle's limits changed, so the handle moves without waiting for another redraw, and the second pane stops at its maximum, across and down.
- Resizable: the handle takes 1px of the layout and draws the separator line itself, as shadcn's `ResizableHandle` does, so the group's background no longer shows in a strip on either side of the line. Its 8px hit area (focus, keys, hover, grip) lies over the panes' edges and paints after them.
- Lightbox: double-clicking a control activates it twice without zooming, and the next backdrop click closes the viewer.
- Message: a press on a button of the action bar, such as `...`, that moves a pixel or two before it is let go no longer hides the bar until release; it stays a click on that button. A press let go outside the row no longer counts toward a later click on it.

## 0.15.0

### Changed

- Runtime: gpuicn moves to GPUI Kit 1.0.0, which runs on the official
  `gpui` 0.3.0 crates from zed-industries/gpui instead of the `gpui-pre`
  snapshots. Pins: `gpui-kit =1.0.0` (was `=0.13.0`), `gpui_platform =0.3.0`
  (was `gpui-pre-platform =0.3.16`), `gpui-icons =0.11.0` (was `=0.10.0`).
  Code that imports GPUI through `gpui_kit` needs no change; apps that name
  `gpui-pre` crates in Cargo.toml switch to the official names.

### Added

- Input, Composer: `Textarea::placeholder_color(color)` and `ComposerState::set_placeholder_color(Some(color))` draw a field's placeholder in its own color instead of the theme's muted foreground, for a hint that should recede further, such as a chat composer's.
- Markdown: `CustomEmoji::tooltips(true)` names each emoji on hover with the
  emoji large over its `:name:`, in the same tooltip as a reaction chip's
  (`message::emoji_tooltip`). An emoji drawn as its alt text, such as
  `![🎉](emoji:tada)`, is named too. Off by default.
- Title Bar: `press::claim_drag(element)`, `press::claim_drag_now(cx)` and `press::drag_claimed(cx)` in `theme::primitives`, for a claimed control that drags by hand inside a window drag area, so its press never moves the window. Also `WINDOW_DRAG_THRESHOLD`.

### Fixed

- Tooltip: an anchored tooltip hides when the pointer leaves the window straight from its trigger, instead of staying up until the pointer comes back.
- Toggle: a pressed `ToggleVariant::Sidebar` toggle keeps its fill under the pointer, as a selected `SidebarItem` does, so an app's own pressed colors no longer turn into the hover fill with the pressed icon color on it.
- Lightbox: a click on the backdrop beside a zoomed image closes the viewer, as it does at fit; before, any zoom turned the whole stage into a pan area and only Escape or the close button closed it. A press that moves more than 4px still pans.
- Title Bar: a `window_drag_area` (and `TitleBar`) moves the window only once the pointer has gone 4px from the press, so a click on a button inside that wobbles a pixel stays the button's click. A double-click on a control no longer zooms the window, and a right-click on one no longer opens the Linux window menu. Text fields, sliders, resize handles and `on_drag` sources inside keep their drags.

## 0.14.3

### Fixed

- Inputs and textareas expose accessibility information on the focused
  editor so screen readers can follow keyboard focus. Masked fields
  suppress their value and expose the password role (#264).

## 0.14.2

### Dependencies

- gpui-icons 0.10.0: the `<svg>` tag every Lucide icon shares is embedded once, about 430 KB less in every app. `LucideIcon::svg_bytes()` is no longer a `const fn`.

### Fixed

- CLI: `gpuicn init` at a workspace root without `[package]` stops and names the member crates to run it in, instead of breaking the workspace.
- CLI: `gpuicn init` in a library crate no longer writes a `src/main.rs`; the starter replaces only the `cargo new` default.
- CLI: when `gpuicn new` fails after creating the app, it prints the `gpuicn init` command that finishes the set-up.
- CLI: `gpuicn remove --unused` keeps components used through `use ui::{dialog, sidebar}`, `use ui::kbd as k` and from `examples/`, `tests/` and `benches/`.
- CLI: `gpuicn remove` says which components still use a component it keeps.
- CLI: `gpuicn theme import`, `init --theme` and `doctor` reject theme values the app cannot read, such as `white`, `var()` or `color()`, instead of the app panicking at startup.
- CLI: `gpuicn theme set --radius` changes `--radius`, not `--radius-sm` when that comes first.
- CLI: an `--output` less than two folders deep is refused instead of writing `assets/` outside the app.
- CLI: installed files are readable by everyone (0644), or keep the mode of the file they replace, instead of 0600.
- CLI: downloads work behind proxies that use a company certificate; the system's certificates are trusted as well as the bundled ones.
- Menu, Select: clicking a row after the items were replaced with fewer no longer panics.
- Date Time Picker: `HourCycle::for_locale("en-Latn-US")` reads the region after the script and picks a 12-hour clock.
- App: `app::run` on a machine without a usable GPU prints one line naming the cause and exits with status 1 instead of panicking.
- Virtual List, Tree, Sidebar, Menubar, Toolbar, Tabs, Radio Group, Toggle Group: clicks and arrow keys repaint only the view that renders them, so an app's other cached views are reused.

### Changed

- CLI: a generated `src/ui/mod.rs` starts with `#![allow(dead_code, unused_imports)]`, so unused parts of installed components don't warn.
- CLI: `gpuicn new` writes the Rust version gpuicn needs (`rust-version`) into the app's Cargo.toml.
- README: the links and images work on crates.io, and the quick start lists the Rust version and the Linux system libraries.
- Docs: the `gpuicn` crate's README, also its docs.rs front page, has a working Cargo.toml and `main.rs`, the compatibility table and the feature flags; docs.rs builds it with `syntect`.
- Docs: `cargo run -p gpuicn --example hello` opens a small app built from the `gpuicn` and `gpui-kit` crates alone.
- Docs: the README has a compatibility table, explains GPUI Kit and gpui-pre, and states the release policy.
- Docs: the install guide moves the stock shadcn installer and the registry build under "For registry tooling" and points upgrades to `gpuicn update`.
- Repository: internal plans, validation records, agent notes and unused brand drafts are gone; bug reports and component requests have issue forms, and security reports go through private advisories.
- gpuicn Workspace: the macOS bundle identifier is `dev.karyalabs.gpuicn.workspace`.

## 0.14.1

[Notes](docs/releases/v0.14.1.md)

### Added

- Virtual List, Tree, Commit Graph: `is_selected(&id)` tests one row's selection in constant time.

### Fixed

- Virtual List, Tree, Commit Graph: `selected()` with 10,000 selected rows takes about 0.5 ms instead of 12 ms.

## 0.14.0

[Notes](docs/releases/v0.14.0.md)

### Changed

- Runtime pins: GPUI Kit `=0.13.0`, `gpui-pre-platform` `=0.3.16`,
  gpui-icons `=0.9.0` (Lucide 1.89.0). Rust 1.100 or newer.
- gpuicn turns on GPUI Kit's `gpui-pre` and `x11` features, so apps keep
  upstream GPUI and X11 support.
- GPUI opens windows asynchronously: `open_window` returns a task. `app::run`
  awaits it.
- Sidebar drops its `IntoElement` impl; GPUI now provides it for every
  `Element`.

## 0.13.25

[Notes](docs/releases/v0.13.25.md)

### Added

- Markdown: `MarkdownImages::max_size` sets the largest box an inline image shows in.

## 0.13.24

[Notes](docs/releases/v0.13.24.md)

### Added

- Markdown: an image's title, `![alt](url "title")`, shows in a tooltip on hover.

## 0.13.23

[Notes](docs/releases/v0.13.23.md)

### Added

- Select, Combobox: `SelectState::multiple(true)` lets people pick any number of options, shown as removable chips.

## 0.13.22

[Notes](docs/releases/v0.13.22.md)

### Added

- Date Picker, Date Time Picker: both work as a `Field` control, with a label, description and error.

## 0.13.21

[Notes](docs/releases/v0.13.21.md)

### Fixed

- Input: every input and textarea has a right-click menu with Cut, Copy, Paste and Select All.
- Registry: installing Input also installs Menu, which its right-click menu uses. 0.13.20 was not published because of this.

## 0.13.20

[Notes](docs/releases/v0.13.20.md)

### Fixed

- Input: a textarea's right-click menu (spelling suggestions, Cut, Copy, Paste) shows on Linux and the web.

## 0.13.19

[Notes](docs/releases/v0.13.19.md)

### Changed

- Markdown: a code block names its language as Mattermost does ("LaTeX", "JavaScript").

## 0.13.18

[Notes](docs/releases/v0.13.18.md)

### Changed

- Menu: an item whose shortcut is a bare key, such as `R`, runs when that key is pressed.

## 0.13.17

[Notes](docs/releases/v0.13.17.md)

### Added

- Composer: `ComposerSuggestion::section` groups suggestions under headings.

## 0.13.16

[Notes](docs/releases/v0.13.16.md)

### Added

- Markdown: `MarkdownBlocks::html_as_text` shows raw HTML as text.

## 0.13.15

[Notes](docs/releases/v0.13.15.md)

### Added

- Attachment: `thumbnail` shows an image small on a file card.

## 0.13.14

[Notes](docs/releases/v0.13.14.md)

### Fixed

- Avatar: a picture sized through `Styled` stays a circle.

## 0.13.13

[Notes](docs/releases/v0.13.13.md)

### Changed

- Lightbox: a fitted image keeps a margin from the window's edges and the
  previous and next buttons.

## 0.13.12

[Notes](docs/releases/v0.13.12.md)

### Changed

- App: `app::run` builds only where GPUI Kit has a platform, so an app using
  gpuicn now compiles for iOS and Android.
- Title bar: draws no window controls on iOS and Android.
- Drawer: keeps its content clear of a phone's safe area (notch, home
  indicator) and on-screen keyboard.

## 0.13.11

[Notes](docs/releases/v0.13.11.md)

### Added

- Message: `author_hover_with` builds an element shown after the name only
  while the row is hovered or selected; it takes no room otherwise.

## 0.13.10

[Notes](docs/releases/v0.13.10.md)

### Added

- Menu: `MenuItem::destructive()` tints an item, its icon and its
  highlight in the theme's destructive color, for actions such as leaving
  or deleting.

## 0.13.9

[Notes](docs/releases/v0.13.9.md)

### Fixed

- Title Bar and Window Controls: on Windows, minimize, maximize and close
  answer a single click instead of acting as the draggable caption.

## 0.13.8

[Notes](docs/releases/v0.13.8.md)

### Changed

- Attachment: `on_secondary_click` runs on release with the `MouseUpEvent`,
  so a row's own context menu under it stays closed.

## 0.13.7

[Notes](docs/releases/v0.13.7.md)

### Added

- Attachment: `on_secondary_click`, for a context menu on a file or image.

## 0.13.6

[Notes](docs/releases/v0.13.6.md)

### Fixed

- Menu and Context Menu: a menu with no entries stays closed instead of
  showing an empty panel.

## 0.13.5

[Notes](docs/releases/v0.13.5.md)

### Added

- GIF Picker: GIF search with a masonry grid that loads more as it scrolls.
  The application supplies the GIFs and their previews.

## 0.13.4

[Notes](docs/releases/v0.13.4.md)

### Fixed

- Alert Dialog: Escape cancels it. A press outside still does nothing.
- Tabs: a context menu opened from `on_secondary_click` keeps focus, so it
  takes Escape, the arrows and Enter.

## 0.13.3

[Notes](docs/releases/v0.13.3.md)

### Fixed

- Virtual List and Commit Graph: appending a page to a long list no longer
  stalls a frame when the list grows past a power of two. Rows and the ID
  index are stored in fixed-size chunks, so nothing already loaded is
  copied or rehashed, and a replaced long list is freed on another thread.

## 0.13.2

[Notes](docs/releases/v0.13.2.md)

### Fixed

- Dialog: a popup can be wider than 384 px. The host no longer caps the
  width, so `dialog_popup(..).max_w(..)` widens a sheet, and the command
  palette reaches the 480 px it asks for.

## 0.13.1

[Notes](docs/releases/v0.13.1.md)

### Added

- Diff: `hunk_action`, a gutter button beside each hunk that reports the
  hunk's range, and `header_visible`, which hides the file headers.

## 0.13.0

[Notes](docs/releases/v0.13.0.md)

### Changed

- Runtime pins move to GPUI Kit 0.10.0, still on `gpui-pre` 0.3.12 with
  gpui-icons 0.7.0. No gpuicn API changes; move the `gpui-kit` pin with
  gpuicn (`gpuicn update --to 0.13.0`).
- The theme sets GPUI Kit's new `list_highlight_foreground` (query matches in
  Select, Combobox and Command) to `primary`.

### Fixed

- Tabs: the arrow keys select the next tab again. GPUI Kit 0.10's tab list
  moves focus without selecting, which took over gpuicn's keyboard handling.

## 0.12.1

[Notes](docs/releases/v0.12.1.md)

### Added

- Virtual List: `append_items`, which adds rows after the last one without
  rebuilding the list.
- Commit graph: `append_rows`, for the next page of history in time
  proportional to the page.
- Tree: `expand_folders`, which opens many folders with one rebuild.

## 0.12.0

[Notes](docs/releases/v0.12.0.md)

### Added

- Tree: a virtualized hierarchy with disclosure, typeahead, single or
  multiple selection, and lazily loaded children.
- Diff: GPUI Kit's patch viewer with Nova defaults, actions on selected lines
  and file-header actions, and a read-only mode.
- Commit graph: a history list that paints a caller-computed lane graph per
  visible row, with ref labels, shape-coded nodes and a theme-derived lane
  palette.

## 0.11.11

[Notes](docs/releases/v0.11.11.md)

### Added

- `text::INK`, `text::line_height` and `text::control` in the theme
  primitives: a line height that always fits the glyphs, and a text size that
  comes with one.

### Fixed

- Truncated labels in buttons, menus, tabs, toolbars, collapsible triggers,
  items, badges, key caps and tags no longer lose the bottoms of g, p and y.
  GPUI Kit's base controls shrink the line box to the font size, which
  `truncate()` clipped the descenders to.
- Dialog titles get a 24px line box instead of 16px.

## 0.11.10

[Notes](docs/releases/v0.11.10.md)

### Added

- `AnchoredTooltip::anchored_tooltip`, a hover tooltip centered above its
  element with an arrow, flipping below when there is no room above.

### Changed

- gpuicn's own tooltips use `anchored_tooltip` instead of GPUI's native
  `.tooltip(...)`, which opened below and to the right of the pointer.
- Menu rows with a description have room for both lines; separators have more
  space around them.

## 0.11.9

[Notes](docs/releases/v0.11.9.md)

### Added

- `item::Reveal`, for row actions that show while their row is hovered or
  keyboard focus is inside it. Hidden actions stay focusable and visible to
  screen readers; tabbing onto one shows it.

## 0.11.8

[Notes](docs/releases/v0.11.8.md)

### Changed

- `LinkPreview` is laid out as Mattermost's webapp: the collapse toggle is a
  round chevron over the large image's top-left corner, not a row of its own
  above the title; a hidden image leaves "Show image preview" in its place;
  large images keep their own size up to 392 × 240; the card fills its
  container up to 700px; the title takes one line and the description two.
  Images narrower than 4:3 show as thumbnails, which have no toggle.
- The toggle's names are "Hide image preview" and "Show image preview".

## 0.11.7

[Notes](docs/releases/v0.11.7.md)

### Added

- `Tab::trailing`, `Tab::aria_label` and `Tab::on_secondary_click`, for tabs
  with a count badge and a context menu.
- `Tabs::end`, `Tabs::size(TabsSize::Sm)` and `Tabs::text_colors`, for tab
  rows in a sidebar with a "More" menu at the end.

## 0.11.6

[Notes](docs/releases/v0.11.6.md)

### Fixed

- A message header's name, time and `header_child` markers line up: the row
  centres its items, since GPUI reports no text baselines. Embed headers too.

### Changed

- Registry items carry a `meta` with `since` and the catalog group.
- `loop_phase` steps on the executor's clock.

## 0.11.5

[Notes](docs/releases/v0.11.5.md)

### Added

- `ButtonVariant::Sidebar` and `ToggleVariant::Sidebar`, for controls on a
  sidebar that is darker or lighter than the page.
- `ToggleGroup::segmented`, a segmented control with the pressed option raised.
- `TitleBar::page`, for a window with no sidebar under the bar.

### Changed

- The reacted count, `Link` button, collapsible trigger and embed toggle draw
  their text in `link()`, not `primary`.
- `TitleBar` draws its content and window controls in the sidebar's colors.
- The color picker's hue track is vivid whatever color is picked.

## 0.11.4

[Notes](docs/releases/v0.11.4.md)

### Added

- `Message::footer`, a line under the reactions for a thread's reply summary.

### Changed

- A press on blank space in a message row no longer starts a text selection.
- `EntityLinks` draws unmatched entities as plain links; only matches get a chip.
- `LinkPreview` leaves out an empty site name and colors its title as a link.

## 0.11.3

[Notes](docs/releases/v0.11.3.md)

### Added

- `HoverPopover::suppress_hover_when`, so a hover preview does not open
  while a menu is open or something is being dragged.

## 0.11.2

[Notes](docs/releases/v0.11.2.md)

### Added

- `HoverPopover::passive` and `HoverPopover::open_requested`, for a preview
  on a row that keeps its own click and focus.

## 0.11.1

[Notes](docs/releases/v0.11.1.md)

### Added

- `title_bar::window_drag_area`, `WindowControls`, `draws_window_controls`
  and `traffic_light_inset`, for windows without a title bar.
- `Sidebar::track_scroll`, `Sidebar::overlay`, `Sidebar::header_padding`
  and `Sidebar::footer_padding`.

## 0.11.0

[Notes](docs/releases/v0.11.0.md)

### Changed

- Runtime pins move to GPUI Kit 0.9.1 on `gpui-pre` 0.3.12 and gpui-icons
  0.7.0. No gpuicn API changes.

## 0.10.6

[Notes](docs/releases/v0.10.6.md)

### Changed

- `Message` shows its add-reaction button only while the row is hovered or
  selected (rows with an action bar), and reaction chips build no id
  strings per frame.

## 0.10.5

[Notes](docs/releases/v0.10.5.md)

### Changed

- `Spinner` and `Skeleton` step 12 times a second on a shared clock instead
  of redrawing every frame, and pause while their window is in the
  background.

### Added

- `theme::loop_phase` and `LOOP_STEPS_PER_SECOND` for other looping
  indicators.

## 0.10.4

[Notes](docs/releases/v0.10.4.md)

### Changed

- Markdown tables are as wide as their content, with a bold header and a
  rule around every cell.
- Headings have a smaller gap above them; quotes keep full-strength text;
  code blocks are slimmer.

### Added

- `MarkdownBlocks` and `markdown_with`, to render table cells and headings
  with the application's Markdown view.

## 0.10.3

[Notes](docs/releases/v0.10.3.md)

### Fixed

- Controls claim their press: pressing one never starts a text selection,
  and a clickable `Message` row leaves the click to it.
- Tooltips use the popover surface, so they follow light and dark mode.
- A selected `SidebarItem` keeps its colors on hover.

### Added

- `message::emoji_tooltip`, `SidebarItem::label_suffix_tooltip_view` and
  `primitives::press`.

## 0.10.2

[Notes](docs/releases/v0.10.2.md)

### Added

- `Sidebar::surface` and `SidebarItem::surface` draw a navigation on the
  page's muted surface instead of the sidebar colors.

## 0.10.1

[Notes](docs/releases/v0.10.1.md)

### Added

- Rich `MenuItem`s: `.icon`, `.leading`, `.description`, `.trailing` and
  `.shortcut`, plus `MenuState::width` (#174).
- `Item`, `ItemGroup` and `ItemSeparator`, ported from shadcn/ui (#175).

## 0.10.0

[Notes](docs/releases/v0.10.0.md)

### Changed (breaking)

- One-value handlers take the value by reference, the shape `cx.listener`
  returns (#168). `Checkbox`, `Switch` and `Toggle` `on_change` take
  `&bool` with no `ClickEvent`; `Tabs` and `RadioGroup` take
  `&SharedString`; `CheckboxGroup` and `ToggleGroup` take `&[SharedString]`;
  `Calendar::on_select` takes `&CalendarDate`; `MessageList::on_select`
  takes `&Option<usize>`.

## 0.9.13

[Notes](docs/releases/v0.9.13.md)

### Added

- `dialog_with` and `alert_dialog_with`: build a dialog's popup only while it
  is open (#164).

### Fixed

- Show more appears inside cached views (#161); several components repaint
  only their own view instead of the whole window (#163).
- Calendar and Resizable take Escape ahead of an app's Escape shortcut (#165).
- "N new messages" is translatable (#166); releases retry Apple's stapler
  (#162).

## 0.9.12

[Notes](docs/releases/v0.9.12.md)

### Added

- `color_picker`: hue, chroma and lightness sliders in OKLCH, plus optional
  swatches (matty#705).
- `Slider::gradient`, for color sliders.

## 0.9.11

[Notes](docs/releases/v0.9.11.md)

### Added

- `Message::on_click`, for opening a row's thread (matty#680).
- `message::reaction_tooltip` with the emoji large, and
  `message_emoji_action` for one-click reactions (matty#679).

### Changed

- A chip's plain tooltip text uses the new reaction tooltip.

## 0.9.10

[Notes](docs/releases/v0.9.10.md)

### Added

- `Message::actions_with`, building the hover action bar only when it shows
  (matty#674).

### Changed

- `Message` lays out its action bar only for the hovered or selected row.

## 0.9.9

[Notes](docs/releases/v0.9.9.md)

### Fixed

- Sized `Attachment` images shrink with a narrow column (matty#683).
- `ShowMore`'s chevron is visible.

## 0.9.8

[Notes](docs/releases/v0.9.8.md)

### Added

- `SidebarItem::label_suffix` and `label_suffix_tooltip`, for a status
  emoji right after a row's name (matty#681).
- A copy button on every Markdown code block, and `collapsible::ShowMore`
  for long content (matty#682).
- `LightboxImage::dimensions`, so small images keep their natural size
  (matty#676).
- `primitives::dismiss::on_escape`, the `Dismiss` action and
  `DISMISS_CONTEXT`.

### Fixed

- Escape closes dialogs, popovers, menus and the lightbox even when the
  app binds Escape around them (matty#676).
- The lightbox closes on a click around the image (matty#676).

## 0.9.7

[Notes](docs/releases/v0.9.7.md)

### Added

- Replaceable built-in strings: every word a component writes, from
  "Close" and "Search emoji" to month names and accessible labels, is a
  `UiText` with an English default that `locale::set_strings` translates
  (#143).
- Right-to-left layouts: `locale::set_direction(cx, Direction::Rtl)`
  mirrors rows, paddings, chevrons, drawers, popovers, menus and toasts,
  aligns inputs to the start and makes Left and Right follow the reading
  direction (#143).
- `locale::isolate` for names inside mixed-script text, and
  `DirectionalStyled` start/end helpers for your own views (#143).
- Sortable `wrap(false)` and `gap(px)` for one-line horizontal bars
  (#145).
- OtpField pastes a code: Cmd/Ctrl+V and the Edit menu's Paste fill the
  cells from the clipboard's digits (#147).
- Animated GIFs play in attachments, avatars, custom emoji, Markdown
  pictures and the lightbox, through the new `primitives::image` (#149).

### Fixed

- A menu item's `on_click` can rebuild its menu with `set_items` instead of
  panicking (#148).

## 0.9.6

[Notes](docs/releases/v0.9.6.md)

### Added

- Alert, Avatar Group, Calendar, Date Picker and Date Time Picker
  components (#135, #138, #140).
- Avatar status dots scale with resized avatars (#127). Button `tint`
  (#134). Command item descriptions (#133).
- Composer: triggers ignored in code (#129), app-chosen suggestion ranges
  (#136) and misspelling underlines (#139).
- Field takes checkboxes and radio groups; focused inputs get an opaque fill
  (#135). Textarea misspellings with a suggestions menu (#139).
- MarkdownImages placeholders and known sizes (#131). Message copy prefixes
  for multi-message copy (#128). MessageEmbed actions (#134).
- Select `set_items` and `set_loading` for async results (#141). Horizontal
  Sortable (#137).
- Theme: link, mention, new-messages and sidebar badge tokens, code block
  themes and `UiTheme::opaque` (#132).

## 0.9.5

[Notes](docs/releases/v0.9.5.md)

### Added

- Message: `on_author_click` makes the name a focusable, link-styled button
  whose handler gets the name's bounds, and `author_element` replaces the
  name with any element, such as a popover trigger (#123).
- Toast: `Notice::on_dismiss` reports why a notice left (`NoticeDismissal`),
  `ToastState::contains(id)` says whether one is still showing, and
  `set_placement` / `set_inset` move the stack (#122).

## 0.9.4

[Notes](docs/releases/v0.9.4.md)

### Added

- Avatar: `status(AvatarStatus)` draws a presence dot (Online, Away, Dnd,
  a hollow Offline ring, or `Custom`) with a `ring_color` surface ring, and
  adds the status to the accessible name (#115).
- Popover: `hover_popover`, a popover that opens on hover without taking
  focus, and on click, Enter or Space with focus moving into it, for
  profile cards (#118).
- Embed: `QuotedMessage`, a quoted-post card for permalinks and forwards
  (#119).
- Sortable: a new component whose rows drag to reorder and move between
  groups, with Alt+Shift+Up and Down and an announcement; groups reorder too
  with `reorder_groups` (#121).
- A `test-support` crate feature with `gpuicn::audit`: `unnamed_controls`
  lists interactive elements without an accessible name, and
  `A11yAuditOverlay` outlines them in a debug build (#120).

### Changed

- Menu panels use the room in the window before they scroll, instead of
  stopping at 288px, and submenus open after resting the pointer on their
  row for 200ms (#117).
- Command and composer options, emoji picker cells and tabs, the OTP field,
  Slider, the Resizable handle, Virtual List and context-menu areas register
  for GPUI Kit's element queries with their role and name (#120).

## 0.9.3

[Notes](docs/releases/v0.9.3.md)

### Added

- Embed: `ImagePlaceholder`, a click-to-load placeholder for remote images,
  through `LinkPreview::image_placeholder`, `MessageEmbed::image_placeholder`
  and `MessageEmbed::thumbnail_placeholder` (#111).

## 0.9.2

[Notes](docs/releases/v0.9.2.md)

### Added

- Embed: `LinkPreview` (Open Graph previews with collapse and remove) and
  `MessageEmbed` (integration attachments with a colored bar, fields and a
  footer) for cards under a chat message (#108).

### Fixed

- A dialog taller than the window scrolls with the wheel over its surface:
  `dialog_popup` now blocks the mouse except scrolling, so the wheel reaches
  `modal_viewport` (#109).

## 0.9.1

[Notes](docs/releases/v0.9.1.md)

### Added

- Message `timestamp_tooltip` and `on_gutter_click`.
- Toast `Notice::action` and `Notice::cancel`.
- MessageList `on_jump` and `show_jump`.
- Attachment `dimensions` and `max_size` for image thumbnails.
- Sidebar `roving_focus`: one tab stop with arrow-key navigation.
- Composer `max_height`, `ComposerState::set_max_rows` and `max_rows`.
- ScrollArea `track_scroll`.

## 0.9.0

[Notes](docs/releases/v0.9.0.md)

### Added

- `app::run` and `AppConfig`: one-call application start with icons, fonts,
  a theme pair and the first window.
- `Appearance`, `UiTheme::set_pair`, `UiTheme::set_appearance` and
  `theme::follow_system`.
- CLI: shadcn base colors, `init --base-color/--radius/--appearance/--theme/--all`,
  `theme set|import|preview`, `update`, `doctor`, `remove --unused`; config
  version 2 with a `[theme]` table.
- `theme::primitives` (text, icon, focus, disabled, surface, control,
  clipped_image, dismiss, hover_reveal_in_group), status colors, typography
  and breakpoint tokens, `transition_with`, `presence_with`, `UiEasing::Emphasized`.
- `MessageListScrollbar` and `MessageList::scrollbar_handle`.
- `MessageDensity::Compact` for Message.
- `cargo xtask new-component`, `docs/design.md`, the registry lint and the
  catalog screenshot sheet in every release.

### Changed

- Every component reads colors, sizes, radii, shadows and motion from the
  theme through the primitives; focus is one 3px outer ring everywhere.
- Input and Textarea share `InputCore`; dialogs fade in and let the host
  viewport scroll.
- Toast uses deadlines instead of a 50ms poll; one Escape interceptor serves
  every tooltip.
- `UiTheme::shadows` entries are `Arc<[BoxShadow]>`; `sidebar_is_mobile`
  takes the window.

### Fixed

- The MessageList scrollbar thumb tracks position through unmeasured rows (#83).
- Every GPUI Kit component color follows a gpuicn token in both modes.

## 0.8.0

[Notes](docs/releases/v0.8.0.md)

### Added

- Emoji Picker: `EmojiPickerState::open`, which applies recents held since
  the last pick.
- Kbd: `key_label` for shortcut hints outside a key cap.

### Changed

- GPUI Kit 0.9.0 on `gpui-pre` 0.3.11, and gpui-icons 0.6.0.
- The dark modal scrim is 50% black.
- Kbd and Command draw modifier and arrow symbols as icons.

### Fixed

- Rounded frames in Command, Emoji Picker, Attachment, Markdown images and
  thumbnails no longer show square corners or lose their borders.
- Dialogs and the mobile sidebar close on a backdrop press.
- Kit colors gpuicn doesn't set, such as scrollbar tracks, follow dark mode.
- Message continuation rows don't grow when the hover time shows.

## 0.7.1

[Notes](docs/releases/v0.7.1.md)

### Changed

- No component, API or CLI changes. The website preview is smaller, so the
  0.7.0 components can deploy, and releases now run entirely in CI.

## 0.7.0

[Notes](docs/releases/v0.7.0.md)

### Added

- Composer, Emoji Picker and Lightbox.
- Message: custom emoji images and who-reacted tooltips on reactions, a
  permalink highlight and per-row accessible descriptions.
- Message List: keyboard selection mode.
- Markdown: `selection_root` for selecting and copying across messages,
  `CustomEmoji` inline images and `MarkdownImages` for app-supplied images.
- Command: leading and trailing item slots.

### Changed

- Message now depends on Tooltip in the registry.

## 0.6.0

[Notes](docs/releases/v0.6.0.md)

### Added

- Chat and app-shell components: Command, Message, Message List, Attachment,
  Title Bar and Markdown (with an `EntityLinks` plugin for mention and channel
  chips).
- Small primitives: Kbd, Badge, Tag, Spinner and Skeleton.
- A `syntect` feature on the `gpuicn` crate that turns on code-block
  highlighting in Markdown.

### Changed

- The theme now passes link, selection, table and code-highlight colors to
  GPUI Kit. Copied-source apps should run `gpuicn add theme --overwrite` so
  Markdown picks them up.

## 0.5.0

[Notes](docs/releases/v0.5.0.md)

The first release without a beta suffix. gpuicn is still experimental, and
APIs can change between minor versions.

### Changed

- GPUI Kit 0.8.1 on its pinned `gpui-pre` 0.3.10 runtime (was 0.6.4 on 0.3.5).
  Update `gpui-kit`, `gpui_platform` and `gpui-icons` together; `gpuicn init`
  writes the new pins.
- gpui-icons 0.5.0 with Lucide 1.63.0: 1,924 icons, up from 1,818. Icons
  Lucide renamed, such as `LucideIcon::Music`, still compile.
- The WASM build uses wasm-bindgen 0.2.127.
- The minimum Rust is now 1.98, which gpui-pre 0.3.10 needs on macOS. CI
  builds with 1.99.1.

## 0.5.0-beta.5

[Notes](docs/releases/v0.5.0-beta.5.md)

### Added

- `gpuicn new <path>` creates an app ready for `cargo run`.
- `gpuicn init` now sets up an existing app. It adds the release's pinned Cargo
  dependencies, downloads Geist with checksum verification, and writes a starter
  window over the `cargo new` default. `--config-only` keeps the old behavior.
- `gpuicn status`, `gpuicn diff` and `gpuicn remove` for managing installed source.
- A `cargo gpuicn` alias is installed with the CLI.
- Crate mode: `gpuicn new --crate` and `gpuicn init --crate` depend on the
  `gpuicn` crate instead of copying source. `gpuicn eject <component>` copies
  one component into `src/ui` to edit, and `gpuicn remove` hands it back to the
  crate. `ui::<component>` paths work the same in both modes.
- The `gpuicn` crate is ready for crates.io, and gpui-icons is pinned to 0.4.2.
- `UiTheme::from_shadcn_css` imports shadcn and tweakcn theme CSS.
- Component names accept `alert_dialog` or `alert-dialog`. Unknown names
  suggest close matches, and `add` warns about missing Cargo dependencies.

### Changed (breaking)

Component APIs now share one shape: required inputs go to `new`, everything
optional is a builder method, and `cx` is taken only when a function reads it.
Run `gpuicn diff` to see the new source, then update call sites:

| Before | After |
| --- | --- |
| `toasts.push(id, title, description, Some(timeout), cx)` | `toasts.push(id, Notice::new(title).description(description).timeout(timeout), cx)`; use `.persistent()` for no timeout |
| `Resizable::new(id, label, size, first, second, on_resize)` | `Resizable::new(id, label, size).first(first).second(second).on_resize(on_resize)` |
| `SidebarLayout::new(id, state, mobile, sidebar, content, on_change)` | `SidebarLayout::new(id, state).mobile(mobile).sidebar(sidebar).content(content).on_change(on_change)` |
| `dialog_trigger(id, &handle, cx)` | `dialog_trigger(id, &handle)` |
| `dialog_action(id, &handle, cx)` | `dialog_action(id, &handle)` |
| `fieldset_root(id, cx)` | `fieldset(id, cx)` |

### Changed

- Component source moved from `registry/` to `crates/ui/registry/` so the
  `gpuicn` crate can be packaged. Crate-internal helpers are now public but
  hidden from the docs, because ejected components reach them from outside.
- The CLI shares the gpuicn version, and its default registry is the snapshot
  for that release tag rather than the live site.
- Minimum supported Rust is now 1.97 (was 1.97.1), with gpui-icons pinned to a
  revision that supports it.
- `UiTheme::read` panics with instructions to call `ui::theme::init(cx)` when
  the theme is missing.
- CI runs the CLI and UI tests on Linux on the minimum Rust, and sets up a new
  app with the CLI.

## 0.5.0-beta.4

GPUI Kit 0.6.4, GPUI 0.3.5 and gpui-icons 0.4.1. Adds Carousel, Empty and Input
Group, and Textarea as its own install target. [Notes](docs/releases/v0.5.0-beta.4.md)

## 0.5.0-beta.3

Focus is now shown with a border color only. `UiTheme::focus_ring()` and
`UiTheme::destructive_focus_ring()` were removed. [Notes](docs/releases/v0.5.0-beta.3.md)

## 0.5.0-beta.2

Moves every component and gpuicn Workspace to GPUI Kit 0.6.1, with Kit-based
input, menu, selector, form, dialog and drawer APIs. [Notes](docs/releases/v0.5.0-beta.2.md)

## 0.5.0-beta.1

Adds Sidebar, Resizable, Virtual List, the native source-installation CLI and
the gpuicn Workspace example app. [Notes](docs/releases/v0.5.0-beta.1.md)
