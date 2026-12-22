//! Real keystroke coverage for shared keyboard defaults.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, TestAppContext, VisualTestContext, Window, div, point, px,
};
use gpuicn::{
    Button, UiTheme,
    input::{Input, InputEvent, InputState},
    menu::{Menu, MenuItem, MenuState},
};

struct View(Rc<RefCell<Vec<String>>>, bool);

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let first = self.0.clone();
        let input = self.0.clone();
        let last = self.0.clone();
        let editor = window
            .use_keyed_state("keyboard.input", cx, |window, cx| {
                let state = cx.new(|cx| InputState::new(window, cx).default_value("draft"));
                let subscription = cx.subscribe(&state, move |_, state, event, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        input.borrow_mut().push(state.read(cx).value().to_string());
                    }
                });
                (state, subscription)
            })
            .read(cx)
            .0
            .clone();
        div()
            .flex()
            .flex_col()
            .w(px(300.))
            .child(
                Button::new("first")
                    .child("First")
                    .on_click(move |_, _, _| first.borrow_mut().push("first".into())),
            )
            .child(
                Button::new("disabled")
                    .disabled(true)
                    .child("Disabled")
                    .on_click(|_, _, _| panic!("disabled button activated")),
            )
            .child(Input::new(&editor).disabled(self.1))
            .child(
                Button::new("last")
                    .child("Last")
                    .on_click(move |_, _, _| last.borrow_mut().push("last".into())),
            )
    }
}

#[gpui_kit::test]
fn tab_shift_tab_and_enter_work_across_controls(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpuicn::init(cx);
        UiTheme::set(cx, UiTheme::neutral_light());
    });
    let events = Rc::new(RefCell::new(Vec::new()));
    let window = cx.add_window({
        let events = events.clone();
        move |window, cx| {
            window.activate_window();
            window.refresh();
            let _ = cx;
            View(events, false)
        }
    });
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    visual.run_until_parked();
    cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
    for keys in [
        "tab",
        "enter",
        "tab",
        "enter",
        "tab",
        "enter",
        "shift-tab",
        "enter",
    ] {
        visual.simulate_keystrokes(keys);
        visual.update(|window, cx| {
            window.dispatch_event(
                gpui_kit::PlatformInput::KeyUp(gpui_kit::KeyUpEvent {
                    keystroke: gpui_kit::Keystroke::parse(keys).unwrap(),
                }),
                cx,
            );
        });
        visual.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
    }
    assert_eq!(*events.borrow(), ["first", "draft", "last", "draft"]);
    // A request may disable the field while it still has keyboard focus.
    window
        .update(cx, |view, _, cx| {
            view.1 = true;
            cx.notify();
        })
        .unwrap();
    cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
    visual.simulate_keystrokes("enter");
    assert_eq!(*events.borrow(), ["first", "draft", "last", "draft"]);
}

gpui_kit::actions!(
    keyboard_test,
    [
        /// Stands for an action the app binds in its keymap.
        Global
    ]
);

type Ran = Rc<RefCell<Vec<&'static str>>>;

/// A focused row with a context menu, a second place to focus, and an app
/// action, as a chat window has around its message menu.
struct MenuView {
    menu: Entity<MenuState>,
    row: FocusHandle,
    dialog: FocusHandle,
    ran: Ran,
}

impl Render for MenuView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let ran = self.ran.clone();
        div()
            .size_full()
            .on_action(move |_: &Global, _, _| ran.borrow_mut().push("keymap"))
            .child(div().size(px(20.)).track_focus(&self.row))
            .child(div().size(px(20.)).track_focus(&self.dialog))
            .child(
                Menu::new(&self.menu, "Message")
                    .context_area(div())
                    .disabled(true),
            )
    }
}

fn item(ran: &Ran, name: &'static str, keys: &'static str) -> MenuItem {
    let ran = ran.clone();
    let item = MenuItem::new(name, name).on_click(move |_, _, _| ran.borrow_mut().push(name));
    if keys.is_empty() {
        item
    } else {
        item.shortcut(keys)
    }
}

struct MenuTest<'a> {
    view: Entity<MenuView>,
    ran: Ran,
    cx: &'a mut VisualTestContext,
}

impl<'a> MenuTest<'a> {
    fn new(cx: &'a mut TestAppContext, items: impl FnOnce(&Ran) -> Vec<MenuItem>) -> Self {
        cx.update(|cx| {
            gpuicn::init(cx);
            UiTheme::set(cx, UiTheme::neutral_light());
        });
        let ran = Ran::default();
        let items = items(&ran);
        let (view, cx) = cx.add_window_view({
            let ran = ran.clone();
            |window, cx| {
                window.activate_window();
                let row = cx.focus_handle();
                row.focus(window, cx);
                MenuView {
                    menu: cx.new(|cx| MenuState::new(items, cx)),
                    row,
                    dialog: cx.focus_handle(),
                    ran,
                }
            }
        });
        let mut test = Self { view, ran, cx };
        test.draw();
        test
    }

    fn draw(&mut self) {
        for _ in 0..3 {
            self.cx.update(|window, cx| window.draw(cx).clear(cx));
            self.cx.run_until_parked();
        }
    }

    fn open(&mut self) {
        let view = self.view.clone();
        self.cx.update(|window, cx| {
            let menu = view.read(cx).menu.clone();
            menu.update(cx, |menu, cx| {
                menu.open_at(Some(point(px(100.), px(100.))), window, cx)
            });
        });
        self.draw();
        assert!(self.is_open());
    }

    fn is_open(&self) -> bool {
        self.view
            .read_with(&*self.cx, |view, cx| view.menu.read(cx).is_open())
    }

    fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.draw();
    }

    /// Opens the menu, presses `keys` and returns what ran.
    fn runs(&mut self, keys: &str) -> Vec<&'static str> {
        self.open();
        self.press(keys);
        let ran = std::mem::take(&mut *self.ran.borrow_mut());
        if self.is_open() {
            self.press("escape");
        }
        // Lets a typed prefix end before the next key.
        std::thread::sleep(std::time::Duration::from_millis(720));
        ran
    }

    fn focus_dialog(&mut self) {
        let view = self.view.clone();
        self.cx
            .update(|window, cx| view.read(cx).dialog.clone().focus(window, cx));
        self.draw();
    }
}

#[gpui_kit::test]
fn a_key_shown_in_a_closed_submenu_runs_from_the_open_menu(cx: &mut TestAppContext) {
    let mut test = MenuTest::new(cx, |ran| {
        vec![
            item(ran, "Reply", "r"),
            MenuItem::submenu(
                "off",
                "Unavailable",
                [item(ran, "Hidden", "h"), item(ran, "Also quote", "q")],
            )
            .disabled(true),
            MenuItem::submenu(
                "more",
                "More",
                [
                    MenuItem::submenu(
                        "copy-as",
                        "Copy as",
                        [item(ran, "Deep quote", "q"), item(ran, "Table", "b")],
                    ),
                    item(ran, "Quote", "q"),
                    item(ran, "Other reply", "r"),
                    item(ran, "Locked", "k").disabled(true),
                ],
            ),
        ]
    });
    assert_eq!(test.runs("q"), ["Quote"], "the shallower item wins");
    assert_eq!(test.runs("b"), ["Table"], "any depth");
    assert_eq!(test.runs("r"), ["Reply"], "the open level wins");
    assert!(test.runs("h").is_empty(), "inside a disabled submenu");
    assert!(test.runs("k").is_empty(), "a disabled item");
    // From inside the submenu, its own items are the open level.
    assert_eq!(test.runs("end right r"), ["Other reply"]);

    let paths = Rc::new(RefCell::new(Vec::new()));
    let menu = test.view.read_with(&*test.cx, |view, _| view.menu.clone());
    let _subscription = test.cx.update(|_, cx| {
        let paths = paths.clone();
        cx.subscribe(&menu, move |_, event: &gpuicn::menu::MenuEvent, _| {
            paths.borrow_mut().push(event.path.clone())
        })
    });
    test.runs("b");
    assert_eq!(*paths.borrow(), [vec![2, 0, 1]]);

    // An app may fill a submenu once the menu is open.
    test.open();
    let filled = MenuItem::submenu("more", "More", [item(&test.ran, "Late", "y")]);
    test.cx
        .update(|_, cx| menu.update(cx, |menu, cx| menu.set_items([filled], cx)));
    test.press("y");
    assert_eq!(*test.ran.borrow(), ["Late"]);
}

#[gpui_kit::test]
fn a_shortcut_with_modifiers_runs_its_menu_item(cx: &mut TestAppContext) {
    let mut test = MenuTest::new(cx, |ran| {
        vec![
            item(ran, "Reply", "R"),
            item(ran, "Pop out", "shift-r"),
            item(ran, "Add reaction", "+"),
            MenuItem::submenu("more", "More", [item(ran, "Read up to here", "shift-u")]),
        ]
    });
    assert_eq!(test.runs("r"), ["Reply"]);
    assert_eq!(test.runs("shift-r"), ["Pop out"]);
    assert_eq!(test.runs("shift-u"), ["Read up to here"]);
    assert_eq!(test.runs("shift-=->+"), ["Add reaction"]);
    assert!(test.runs("u").is_empty());
    assert!(test.runs("ctrl-shift-u").is_empty());
}

#[gpui_kit::test]
fn a_submenu_shortcut_leaves_type_ahead_and_navigation_alone(cx: &mut TestAppContext) {
    let mut test = MenuTest::new(cx, |ran| {
        vec![
            item(ran, "Edit", ""),
            item(ran, "Save link", ""),
            item(ran, "Zoom", ""),
            MenuItem::submenu(
                "more",
                "More",
                [
                    item(ran, "Star", "s"),
                    item(ran, "Archive", "a"),
                    item(ran, "Wrong", "down"),
                    item(ran, "Wrong", "end"),
                    item(ran, "Wrong", "enter"),
                ],
            ),
        ]
    });
    assert_eq!(test.runs("s enter"), ["Save link"], "a label starts with S");
    assert_eq!(test.runs("s a enter"), ["Save link"], "the prefix goes on");
    assert_eq!(test.runs("s x a enter"), ["Save link"], "a mistyped letter");
    assert_eq!(test.runs("a"), ["Archive"], "no label starts with A");
    assert_eq!(test.runs("down enter"), ["Save link"]);
    assert_eq!(test.runs("end up enter"), ["Zoom"]);
}

#[gpui_kit::test]
fn a_shortcut_in_the_keymap_runs_once(cx: &mut TestAppContext) {
    let mut test = MenuTest::new(cx, |ran| {
        vec![
            item(ran, "Edit", ""),
            item(ran, "Switcher", "ctrl-k"),
            MenuItem::submenu("more", "More", [item(ran, "Jump", "ctrl-j")]),
        ]
    });
    assert_eq!(
        test.runs("ctrl-k"),
        ["Switcher"],
        "not bound: the menu runs it"
    );
    assert_eq!(test.runs("ctrl-j"), ["Jump"]);
    test.cx.update(|_, cx| {
        cx.bind_keys([
            gpui_kit::KeyBinding::new("ctrl-k", Global, None),
            gpui_kit::KeyBinding::new("ctrl-j", Global, None),
        ])
    });
    assert_eq!(test.runs("ctrl-k"), ["keymap"]);
    assert_eq!(test.runs("ctrl-j"), ["keymap"]);
}

#[gpui_kit::test]
fn a_menu_opened_from_the_keyboard_highlights_its_first_item(cx: &mut TestAppContext) {
    let mut test = MenuTest::new(cx, |ran| {
        vec![
            item(ran, "Locked", "").disabled(true),
            item(ran, "Reply", ""),
            item(ran, "Edit", ""),
            item(ran, "Save", ""),
        ]
    });
    // The pointer rests where the menu's last row will be.
    test.cx.simulate_mouse_move(
        point(px(130.), px(215.)),
        None,
        gpui_kit::Modifiers::default(),
    );
    // The app opens the menu from this key.
    test.press("shift-f10");
    assert_eq!(test.runs("enter"), ["Reply"]);
    let row = test.view.read_with(&*test.cx, |view, _| view.row.clone());
    assert!(test.cx.update(|window, _| row.is_focused(window)));
}

#[gpui_kit::test]
fn a_menu_closes_when_focus_moves_elsewhere(cx: &mut TestAppContext) {
    let mut test = MenuTest::new(cx, |ran| vec![item(ran, "Reply", "")]);
    test.open();
    test.focus_dialog();
    assert!(!test.is_open(), "a dialog took focus over the menu");
    let (menu, row, dialog) = test.view.read_with(&*test.cx, |view, cx| {
        (
            view.menu.read(cx).focus_handle(cx),
            view.row.clone(),
            view.dialog.clone(),
        )
    });
    assert!(test.cx.update(|window, _| dialog.is_focused(window)));
    // The dialog gives focus back to what had it, the closed menu, which
    // passes it on to the row.
    test.cx.update(|window, cx| menu.focus(window, cx));
    test.draw();
    assert!(test.cx.update(|window, _| row.is_focused(window)));
    assert!(!test.is_open());
}

/// A menu button, whose press moves focus to it before the click.
#[gpui_kit::test]
fn a_press_on_an_open_menus_trigger_closes_it(cx: &mut TestAppContext) {
    struct Trigger(Entity<MenuState>);
    impl Render for Trigger {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(Menu::new(&self.0, "Actions"))
        }
    }
    cx.update(|cx| {
        gpuicn::init(cx);
        UiTheme::set(cx, UiTheme::neutral_light());
    });
    let (view, cx) = cx.add_window_view(|window, cx| {
        window.activate_window();
        Trigger(cx.new(|cx| MenuState::new([MenuItem::new("one", "One")], cx)))
    });
    let draw = |cx: &mut VisualTestContext| {
        for _ in 0..3 {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
        }
    };
    draw(cx);
    let at = point(px(12.), px(12.));
    let none = gpui_kit::Modifiers::default();
    for open in [true, false, true] {
        cx.simulate_mouse_down(at, gpui_kit::MouseButton::Left, none);
        draw(cx);
        cx.simulate_mouse_up(at, gpui_kit::MouseButton::Left, none);
        draw(cx);
        assert_eq!(
            view.read_with(cx, |view, cx| view.0.read(cx).is_open()),
            open
        );
    }
}
