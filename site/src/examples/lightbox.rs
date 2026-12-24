//! Lightbox examples.

use crate::*;

/// Single image
///
/// With one image and no actions the viewer shows only zoom and close.
pub(crate) fn single_image(
    _view: &Showcase,
    window: &mut Window,
    cx: &mut Context<Showcase>,
) -> impl IntoElement {
    let image = || {
        LightboxImage::new(
            "https://raw.githubusercontent.com/karyalabs/gpuicn/0f4ecbfad9ccd443af0925137c88d87996e999f7/docs/images/catalog-hero.png",
            "catalog-hero.png",
        )
    };
    let handle = window
        .use_keyed_state("single.handle", cx, |_, _| DialogHandle::new(false))
        .read(cx)
        .clone();
    let state = window.use_keyed_state("single.state", cx, |_, _| LightboxState::new([image()]));
    let open = handle.clone();
    div()
        .child(
            Button::new("single.open")
                .variant(ButtonVariant::Outline)
                .label("View screenshot")
                .on_click(move |_, window, cx| open.open(window, cx)),
        )
        .child(lightbox(
            "single.viewer",
            &handle,
            &state,
            Vec::<gpui_kit::AnyElement>::new(),
            window,
            cx,
        ))
}

/// Document pages
///
/// A strip shows the images as one column to scroll through, like a PDF's pages.
/// At 100% each image is its natural size; it opens fitted to the width, at
/// most 125%, and the percentage switches between 100% and the width.
pub(crate) fn document_pages(
    _view: &Showcase,
    window: &mut Window,
    cx: &mut Context<Showcase>,
) -> impl IntoElement {
    let page = |index: usize| {
        LightboxImage::new(
            "https://raw.githubusercontent.com/karyalabs/gpuicn/0f4ecbfad9ccd443af0925137c88d87996e999f7/docs/images/catalog-hero.png",
            "catalog-hero.png",
        )
        .dimensions(1440, 560)
        .caption(format!("Page {}", index + 1))
    };
    let handle = window
        .use_keyed_state("pages.handle", cx, |_, _| DialogHandle::new(false))
        .read(cx)
        .clone();
    let state = window.use_keyed_state("pages.state", cx, |_, cx| {
        let mut state = LightboxState::new((0..3).map(page));
        state.set_layout(LightboxLayout::Strip, cx);
        state
    });
    let open = handle.clone();
    div()
        .child(
            Button::new("pages.open")
                .variant(ButtonVariant::Outline)
                .label("Read pages")
                .on_click(move |_, window, cx| open.open(window, cx)),
        )
        .child(lightbox(
            "pages.viewer",
            &handle,
            &state,
            Vec::<gpui_kit::AnyElement>::new(),
            window,
            cx,
        ))
}
