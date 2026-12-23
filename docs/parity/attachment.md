# Attachment parity

shadcn/ui has no attachment card. gpuicn follows GPUI Kit 0.8.1's `Attachment`
states (pending, uploading, failed, complete), drawn with Nova tokens and Lucide
icons. Implementation: `crates/ui/registry/attachment/attachment.rs`.

A file attachment is a 240px card with a file-type icon tile, an ellipsized
name and a muted secondary line. While uploading, the secondary line shows the
percentage and a 2px primary bar runs along the bottom edge. A failed upload
gets a destructive border and text and, with `on_retry`, a retry button. An
image attachment is a 64px thumbnail with the same overlays and a remove button
in the corner.

`on_remove` and `on_retry` add focusable icon buttons announced with the file
name. `on_click` makes the card clickable for previews; keyboard users reach the
same action through the message's actions or context menu. `attachment_group`
lays cards out in a horizontally scrolling row for a composer's upload tray.
`action(icon, label, on_click)` adds one button of the application's own,
such as Download on a card whose click opens a preview. On a file card it
fills the card's end, 40px wide and the card's height, behind a divider, its
icon a step stronger than the card's secondary text; on hover and keyboard
focus it fills with the primary color, which keeps 3:1 against the card in
light, dark and app themes. On an image it is a 32px square in the top corner
beside Remove. `label` is its tooltip and accessible name; it is focusable
like Remove, and its click doesn't reach the card's `on_click`.