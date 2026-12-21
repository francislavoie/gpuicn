# gpuicn

<div align="center">
  <img src="https://raw.githubusercontent.com/karyalabs/gpuicn/main/web/public/brand/gpuicn-panels-transparent.png" alt="gpuicn logo" width="96">
  <p>Native, editable UI components for <a href="https://www.gpui.rs/">GPUI</a>.</p>
  <p>
    <a href="https://karyalabs.dev/gpuicn/">Catalog</a> ·
    <a href="https://karyalabs.dev/gpuicn/installation/">Install</a> ·
    <a href="https://karyalabs.dev/gpuicn/theming/">Theming</a> ·
    <a href="https://github.com/karyalabs/gpuicn/issues">Issues</a>
  </p>
</div>

gpuicn gives native [GPUI](https://www.gpui.rs/) apps 71 polished, shadcn-styled
components, from Button and Dialog to Sidebar, Resizable and Virtual List. Like
shadcn/ui, it copies the Rust source into your app, so you own every line and
can change any of it. Behavior comes from [GPUI Kit](https://github.com/longbridge/gpui-kit);
gpuicn adds the Nova styling, a themeable token system and larger desktop
components.

<p align="center">
  <img src="https://raw.githubusercontent.com/karyalabs/gpuicn/main/docs/images/catalog-components.png" alt="gpuicn component catalog" width="100%">
</p>

> [!WARNING]
> gpuicn is experimental. APIs and styling can change between releases; `gpuicn diff`
> shows exactly what an update would change in your copy.

## Quick start

Needs Rust 1.100 or newer. On Linux, first install GPUI's system libraries, for
example on Ubuntu:

```sh
sudo apt-get install libfontconfig1-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev
```

```sh
cargo install gpuicn-cli --version 0.16.0 --locked
gpuicn new my-app --base-color zinc  # cargo new + pinned deps, Geist fonts, theme, Button and a starter window
cd my-app && cargo run
gpuicn add sidebar dialog
gpuicn theme set --radius 0.5rem --appearance dark
```

That's the whole setup. No Node.js is involved. In an existing app, run
`gpuicn init` from its root instead of `gpuicn new`; it keeps everything you
already have. Installing the CLI also adds `cargo gpuicn` as an alias.

The starter `main.rs` is one call: `ui::app::run` opens the window with the
Lucide icons, the Geist fonts and the light and dark themes generated from
`assets/theme.css`, and follows the system appearance. Pick any of shadcn's
base colors (neutral, stone, zinc, mauve, olive, mist, taupe), or
`gpuicn theme import theme.css` with a theme from the shadcn theme editor or
tweakcn.

Then use components like any other Rust code in your crate:

```rust
use ui::button::Button;

Button::new("save")
    .label("Save")
    .on_click(cx.listener(|this, _, _, cx| this.save(cx)))
```

### Or use it as a crate

If you'd rather not keep the source in your app, use crate mode. Every component
comes from the `gpuicn` crate, and you copy out only the ones you want to change:

```sh
gpuicn new my-app --crate   # or `gpuicn init --crate` in an existing app
gpuicn eject button         # src/ui/button.rs is now yours; ui::button uses it
gpuicn remove button        # back to the crate's Button
```

Your code reads `ui::button::Button` either way, so moving a component between
the crate and your app never changes a call site. The theme always stays in the
crate, so every component reads the same theme.

To try the crate without the CLI, `cargo run -p gpuicn --example hello` in this
repository opens a small app built from the `gpuicn` and `gpui-kit` crates
alone; the [crate README](https://github.com/karyalabs/gpuicn/blob/main/crates/ui/README.md)
has its Cargo.toml and `main.rs`.

## Everyday commands

| Command | What it does |
| --- | --- |
| `gpuicn list` | Every component in the registry |
| `gpuicn add <name>…` | Copy components and the shared files they need; your edits are kept |
| `gpuicn status` | Which installed components differ from the registry |
| `gpuicn diff [name…]` | The exact change an update would make |
| `gpuicn add <name> --overwrite` | Replace your copy with the registry version |
| `gpuicn remove <name>…` | Delete a component, keeping files others still use |
| `gpuicn remove --unused` | Delete every installed component your code does not reference |
| `gpuicn eject <name>…` | Crate mode: copy a component out of the crate to edit it |
| `gpuicn theme set --base-color stone --radius 0.5rem --appearance dark` | Regenerate `assets/theme.css` and `src/ui/app_theme.rs` |
| `gpuicn theme import <file or URL>` | Use a shadcn theme CSS instead of a base color |
| `gpuicn theme preview` | Every theme token in light and dark mode |
| `gpuicn update [--to 0.9.0] [--overwrite]` | Move gpuicn.toml, the Cargo pins and the fonts to a release |
| `gpuicn doctor` | Check the app against the CLI's release, with a fix for each finding |

## Learn more

- [Bringing shadcn/ui to Rust with gpuicn](https://aryak.dev/blog/gpuicn-shadcn-ui-rust-gpui/): add a button, change it and check what an update would overwrite
- [Catalog](https://karyalabs.dev/gpuicn/): live GPUI/WASM previews, usage and API for every component
- [Install and update](https://github.com/karyalabs/gpuicn/blob/main/docs/registry.md): what `init` does, manual setup, upgrading
- [Theming](https://github.com/karyalabs/gpuicn/blob/main/docs/theming.md): colors, density, type, radius, motion, and importing shadcn themes
- [Changelog](https://github.com/karyalabs/gpuicn/blob/main/CHANGELOG.md) and [release notes](https://github.com/karyalabs/gpuicn/tree/main/docs/releases)
- [gpui-icons](https://github.com/karyalabs/gpui-icons): the full Lucide icon set the components use

## Requirements and platform scope

| gpuicn | GPUI Kit | GPUI | gpui-icons | Rust |
| --- | --- | --- | --- | --- |
| 0.16.0 | 1.0.0 | 0.3.0 | 0.11.0 | 1.100 |

[GPUI Kit](https://github.com/longbridge/gpui-kit) is Longbridge's component
framework for GPUI; its base controls supply the behavior gpuicn styles.
GPUI is Zed's UI framework, released from
[zed-industries/gpui](https://github.com/zed-industries/gpui); apps and
components import it as `gpui_kit::*`.

Rust 1.100 or newer. gpuicn v0.16.0 targets GPUI Kit 1.1.0 and its pinned
GPUI 0.3.0 runtime; import GPUI types through `gpui_kit`. Apps on another
GPUI revision must migrate first. macOS native builds need Xcode's Metal toolchain;
Linux needs GPUI's system libraries (fontconfig, xcb, xkbcommon, Wayland), listed
in the quick start.

The browser catalog renders the same Rust components through WebGPU and WASM.
The WASM canvas does not expose a browser accessibility tree. Differences from
shadcn and platform limits are documented per component in [docs/parity](https://github.com/karyalabs/gpuicn/tree/main/docs/parity) and
in the catalog.

**Stability.** gpuicn follows each GPUI Kit minor release with a gpuicn minor
release. Patch releases add things or fix them.

## Example app

```sh
cargo run --release -p gpuicn-showcase --features gpui_platform/runtime_shaders
```

gpuicn Workspace combines projects, tasks and local chat with saved state; pass
`-- --catalog` for the component gallery. See [showcase packaging](https://github.com/karyalabs/gpuicn/blob/main/docs/showcase.md).

## Built with gpuicn

[Matty](https://github.com/karyalabs/matty) is a native Mattermost client.
Open a [thread](https://github.com/karyalabs/matty/blob/master/crates/matty-app/src/threads.rs)
and you'll see gpuicn's avatars and buttons alongside the replies. Matty
[re-exports the crate](https://github.com/karyalabs/matty/blob/master/crates/matty-app/src/ui/mod.rs)
so it can copy a component into the app later without changing its imports.

<a href="https://raw.githubusercontent.com/karyalabs/assets/main/matty/readme/threads-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/karyalabs/assets/main/matty/readme/threads-dark.png"><img src="https://raw.githubusercontent.com/karyalabs/assets/main/matty/readme/threads-light.png" alt="The Threads view with a thread open" width="100%"></picture></a>

[Bonsai](https://github.com/karyalabs/bonsai) is a native Git client for
macOS. It uses the crate for the controls around the commit graph and diffs.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://karyalabs.dev/shots/bonsai-dark.webp">
  <img src="https://karyalabs.dev/shots/bonsai-light.webp" alt="Bonsai on macOS" width="100%">
</picture>

## Contributing

Bug reports, parity gaps and component requests are welcome as
[issues](https://github.com/karyalabs/gpuicn/issues). See
[CONTRIBUTING.md](https://github.com/karyalabs/gpuicn/blob/main/CONTRIBUTING.md) for the development setup, the checks to run,
and how to add a component.

## License

gpuicn is available under the [MIT License](https://github.com/karyalabs/gpuicn/blob/main/LICENSE).
