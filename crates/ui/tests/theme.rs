//! Theme global-state integration checks.

use gpui_kit::{TestAppContext, px};
use gpuicn::theme::UiRadius;
use gpuicn::{ThemeMode, UiTheme};

#[gpui_kit::test]
fn switches_the_app_owned_theme(cx: &mut TestAppContext) {
    cx.update(|cx| {
        UiTheme::switch(cx, ThemeMode::Dark);
        assert_eq!(UiTheme::read(cx).mode, ThemeMode::Dark);
        let mut theme = UiTheme::neutral_light();
        theme.spacing.unit = px(5.);
        theme.radius = UiRadius::new(px(4.));
        theme.text_scale = 1.1;
        theme.motion.reduced = true;
        theme.fonts.body = "Custom font".into();
        UiTheme::set(cx, theme);
    });
    cx.update(|cx| {
        assert_eq!(UiTheme::read(cx).mode, ThemeMode::Light);
        UiTheme::switch(cx, ThemeMode::Dark);
        let theme = UiTheme::read(cx);
        assert_eq!(theme.mode, ThemeMode::Dark);
        assert_eq!(theme.space(2.), px(10.));
        assert_eq!(theme.radius.lg, px(4.));
        assert_eq!(theme.text(10.), px(11.));
        assert!(theme.motion.reduced);
        assert_eq!(theme.fonts.body.as_ref(), "Custom font");
        assert_eq!(
            UiTheme::read(cx).colors.background,
            UiTheme::neutral_dark().colors.background
        );
    });
}

#[test]
fn pictures_carry_an_id_so_gifs_animate() {
    use gpui_kit::{Element as _, ImageSource, SharedUri};
    use gpuicn::theme::primitives::{image, image_id};
    let gif = || ImageSource::from(SharedUri::from("https://example.com/party.gif"));
    let other = ImageSource::from(SharedUri::from("https://example.com/wave.gif"));
    // GPUI only advances an img's frames when it has an id.
    assert_eq!(image(gif()).id(), Some(image_id(&gif())));
    assert_ne!(image_id(&gif()), image_id(&other));
}

/// GPUI paints a shadow under the whole box, so a focused field's fill must
/// be opaque or the ring color fills the field and hides its text.
#[test]
fn a_focused_field_hides_its_ring_behind_an_opaque_fill() {
    use gpui_kit::{Fill, Styled as _, div};
    use gpuicn::theme::primitives::focus;
    for theme in [UiTheme::neutral_light(), UiTheme::neutral_dark()] {
        for invalid in [false, true] {
            let mut field =
                focus::field_shown(div().bg(theme.control().background), &theme, true, invalid);
            let Some(Fill::Color(fill)) = field.style().background.clone() else {
                panic!("a focused field has a fill");
            };
            assert_eq!(
                fill,
                theme.opaque(theme.control().background).into(),
                "{:?}, invalid: {invalid}",
                theme.mode
            );
        }
    }
}
