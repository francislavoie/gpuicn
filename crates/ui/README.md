# gpuicn

Native, shadcn-styled UI components for [GPUI](https://www.gpui.rs/) apps, as a
crate or as Rust source you own.

![gpuicn component catalog](https://raw.githubusercontent.com/karyalabs/gpuicn/main/docs/images/catalog-components.png)

gpuicn has 71 components, from Button and Dialog to Sidebar, Resizable and
Virtual List, and one themeable token system they all read. Focus, keyboard
navigation, dismissal and accessibility roles come from
[GPUI Kit](https://github.com/longbridge/gpui-kit); gpuicn adds the styling,
the theme and larger desktop components.

## Quick start

Add the crate next to the GPUI Kit version it pins:

```toml
[dependencies]
gpuicn = "=0.14.3"
gpui-kit = { version = "=0.13.0", default-features = false, features = ["gpui-pre", "x11", "component"] }
```

Import GPUI types through `gpui_kit`, so your views and the components share
one GPUI. Then write `src/main.rs`:

```rust,no_run
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Window,
    div, px,
};
use gpuicn::{
    app::{AppConfig, run},
    button::{Button, ButtonVariant},
    dialog::{DialogHandle, dialog, dialog_action, dialog_popup, dialog_title, dialog_trigger},
    input::{Input, InputState},
    theme::UiTheme,
};

fn main() {
    run(AppConfig::new("Hello, gpuicn"), Hello::new);
}

struct Hello {
    name: Entity<InputState>,
    greeting: DialogHandle,
}

impl Hello {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Your name"));
        Self {
            name,
            greeting: DialogHandle::new(false),
        }
    }
}

impl Render for Hello {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let name = self.name.read(cx).value();
        let greeting = match name.trim() {
            "" => "Hello!".to_string(),
            name => format!("Hello, {name}!"),
        };
        let popup = dialog_popup("hello.popup", "Greeting", cx)
            .child(dialog_title("hello.title", cx).child(greeting))
            .child(dialog_action("hello.close", &self.greeting).label("Close"));
        let clear = cx.listener(|this, _, window, cx| {
            this.name
                .update(cx, |state, cx| state.set_value("", window, cx));
        });
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(theme.space(2.))
            .bg(theme.colors.background)
            .text_color(theme.colors.foreground)
            .font_family(theme.fonts.body.clone())
            .child(
                div()
                    .w(px(240.))
                    .child(Input::new(&self.name).aria_label("Name")),
            )
            .child(
                Button::new("hello.clear")
                    .variant(ButtonVariant::Ghost)
                    .label("Clear")
                    .on_click(clear),
            )
            .child(
                dialog_trigger("hello.open", &self.greeting)
                    .variant(ButtonVariant::Default)
                    .label("Say hello"),
            )
            .child(dialog("hello.dialog", &self.greeting, popup, window, cx))
    }
}
```

`cargo run` opens a window with an input, a button and a dialog. `app::run`
loads the Lucide icons and the bundled Geist fonts, installs the light and dark
themes and follows the system appearance. The same program is
[`examples/hello.rs`](https://github.com/karyalabs/gpuicn/blob/main/crates/ui/examples/hello.rs)
in the repository: `cargo run -p gpuicn --example hello`.

On Linux, install GPUI's system libraries first, for example on Ubuntu:

```sh
sudo apt-get install libfontconfig1-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev
```

On macOS, install Xcode's Metal toolchain.

## Let the CLI set it up

```sh
cargo install gpuicn-cli --version 0.14.3 --locked
gpuicn new my-app --crate
```

That writes the same pins, a theme generated from a shadcn base color, and
`src/ui/mod.rs` as `pub use gpuicn::*;`. Your code then names components
`ui::button::Button` rather than `gpuicn::button::Button`. When you want to
change one, `gpuicn eject button` copies its source into `src/ui/`, where it
shadows the crate's module, so no call site changes. Without `--crate` (source
mode), the CLI copies every component you add into your app instead; the paths
stay `ui::…` either way.

## Compatibility

| gpuicn | GPUI Kit | gpui-pre | gpui-icons | Rust |
| --- | --- | --- | --- | --- |
| 0.14.3 | 0.13.0 | 0.3.16 | 0.10.0 | 1.100 |

gpuicn follows each GPUI Kit minor release with a gpuicn minor release; patch
releases add things or fix them. Keep the `gpuicn` and `gpui-kit` pins
together; `gpuicn update` moves both.

## Feature flags

| Feature | What it adds |
| --- | --- |
| `syntect` | Syntax highlighting for Markdown code blocks, through GPUI Kit's syntect highlighter |
| `test-support` | GPUI Kit's test support, element queries for the components and `gpuicn::audit`, which finds controls without an accessible name; for tests and debug builds |
| `native-fixture` | A direct `gpui_platform` dependency for the repository's native review examples; apps don't need it |

## Learn more

- [Catalog](https://karyalabs.dev/gpuicn/): every component with a live preview, usage and API
- [API documentation](https://docs.rs/gpuicn)
- [gpuicn-cli](https://crates.io/crates/gpuicn-cli): `new`, `add`, `eject`, `theme`, `update` and `doctor`
- [Repository](https://github.com/karyalabs/gpuicn): source mode, theming and the changelog
