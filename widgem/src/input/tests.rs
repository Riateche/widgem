use {
    super::*,
    crate::{
        build_context::BuildContext,
        event::{Event, event_queue},
        shortcut::standard_shortcuts,
        test_widgets::{KeyCode, key_code, key_input},
        tree::WidgetId,
        types::{Point, PpxSuffix},
        widget::{UpdateFlags, Widget},
        widget_ref::DynWidgetRef,
        widgets::{Block, Button},
    },
    winit::{
        event::{DeviceId, ElementState, Ime, MouseButton, MouseScrollDelta, TouchPhase},
        keyboard::{self, Key, ModifiersState, NamedKey, NativeKeyCode, PhysicalKey},
    },
};

#[test]
fn constructors() {
    let device_id = DeviceId::dummy();
    let (pos, pos_in_window) = (Point::new(1.ppx(), 2.ppx()), Point::new(11.ppx(), 22.ppx()));
    let button = MouseButton::Left;
    let input =
        |state, button| MouseInputEvent::new(device_id, state, button, 2, pos, pos_in_window, true);
    let mouse = input(ElementState::Pressed, button);
    assert_eq!(mouse.device_id(), device_id);
    assert_eq!(mouse.state(), ElementState::Pressed);
    assert_eq!(mouse.button(), button);
    assert_eq!(mouse.num_clicks(), 2);
    assert_eq!(mouse.pos(), pos);
    assert_eq!(mouse.pos_in_window(), pos_in_window);
    assert!(mouse.is_inside());
    assert_eq!(mouse.modifiers(), ModifiersState::empty());
    let with_shift = mouse.clone().with_modifiers(ModifiersState::SHIFT);
    assert_eq!(with_shift.modifiers(), ModifiersState::SHIFT);
    assert_ne!(mouse, with_shift);
    assert_ne!(mouse, input(ElementState::Pressed, MouseButton::Right));
    assert_ne!(mouse, input(ElementState::Released, button));

    let delta = MouseScrollDelta::LineDelta(0.0, 1.0);
    let scroll = MouseScrollEvent::new(device_id, delta, TouchPhase::Moved, pos, pos_in_window);
    assert_eq!(scroll.device_id(), device_id);
    assert_eq!(scroll.delta(), delta);
    assert_eq!(scroll.touch_phase(), TouchPhase::Moved);
    assert_eq!(scroll.pos(), pos);
    assert_eq!(scroll.pos_in_window(), pos_in_window);

    let enter = MouseEnterEvent::new(device_id, pos);
    assert_eq!(enter.device_id(), device_id);
    assert_eq!(enter.pos(), pos);

    let mouse_move = MouseMoveEvent::new(device_id, pos, pos_in_window, false);
    assert_eq!(mouse_move.device_id(), device_id);
    assert_eq!(mouse_move.pos(), pos);
    assert_eq!(mouse_move.pos_in_window(), pos_in_window);
    assert!(!mouse_move.is_inside());

    assert_eq!(MouseLeaveEvent::new(), MouseLeaveEvent::default());
    assert_eq!(MouseGrabLostEvent::new(), MouseGrabLostEvent::default());

    let keyboard = key_input(KeyCode::Char('a'), ElementState::Released);
    assert_eq!(key_code(&keyboard), Some(KeyCode::Char('a')));
    assert_eq!(keyboard.state, ElementState::Released);
    assert_ne!(keyboard, key_input(KeyCode::Space, ElementState::Released));
}

fn unidentified() -> PhysicalKey {
    PhysicalKey::Unidentified(NativeKeyCode::Unidentified)
}

#[test]
fn keyboard_input_of_character_key() {
    let input = key_input(KeyCode::Char('a'), ElementState::Pressed);
    assert_eq!(input.logical_key, Key::Character("a".into()));
    assert_eq!(
        input.physical_key,
        PhysicalKey::Code(keyboard::KeyCode::KeyA)
    );
    assert_eq!(input.text.as_deref(), Some("a"));
    assert_eq!(input.state, ElementState::Pressed);
    assert!(!input.is_repeat);
    assert_eq!(input.modifiers, ModifiersState::empty());
    assert!(input.is_pressed());
    assert_eq!(input.state, ElementState::Pressed);

    // The physical key of an ASCII letter or digit is its key in the US layout.
    let physical_key = |char| key_input(KeyCode::Char(char), ElementState::Pressed).physical_key;
    assert_eq!(
        physical_key('Z'),
        PhysicalKey::Code(keyboard::KeyCode::KeyZ)
    );
    assert_eq!(
        physical_key('0'),
        PhysicalKey::Code(keyboard::KeyCode::Digit0)
    );
    assert_eq!(
        physical_key('9'),
        PhysicalKey::Code(keyboard::KeyCode::Digit9)
    );
    assert_eq!(physical_key('é'), unidentified());
    assert_eq!(physical_key('-'), unidentified());

    let input = key_input(KeyCode::Char('é'), ElementState::Released);
    assert_eq!(input.logical_key, Key::Character("é".into()));
    assert_eq!(input.text.as_deref(), Some("é"));
    assert_eq!(input.state, ElementState::Released);
    assert!(!input.is_pressed());
    assert_eq!(key_code(&input), Some(KeyCode::Char('é')));
}

#[test]
fn keyboard_input_of_named_key_code() {
    let cases = [
        (KeyCode::Space, NamedKey::Space, keyboard::KeyCode::Space),
        (
            KeyCode::Backspace,
            NamedKey::Backspace,
            keyboard::KeyCode::Backspace,
        ),
        (KeyCode::Enter, NamedKey::Enter, keyboard::KeyCode::Enter),
    ];
    for (code, named, physical) in cases {
        let input = key_input(code, ElementState::Pressed);
        assert_eq!(input.logical_key, Key::Named(named));
        assert_eq!(input.physical_key, PhysicalKey::Code(physical));
        assert_eq!(input.text.as_deref(), named.to_text());
        assert_eq!(key_code(&input), Some(code));
        assert_eq!(
            input,
            KeyboardInput::named(named, ElementState::Pressed).with_physical_key(physical)
        );
    }
    assert_eq!(
        key_input(KeyCode::Space, ElementState::Pressed)
            .text
            .as_deref(),
        Some(" ")
    );
}

#[test]
fn keyboard_input_named_and_builders() {
    let input = KeyboardInput::named(NamedKey::ArrowLeft, ElementState::Released);
    assert_eq!(input.logical_key, Key::Named(NamedKey::ArrowLeft));
    assert_eq!(input.physical_key, unidentified());
    assert_eq!(input.text, None);
    assert_eq!(input.state, ElementState::Released);
    // It's not a key that `KeyCode` describes.
    assert_eq!(key_code(&input), None);
    assert_eq!(
        KeyboardInput::named(NamedKey::Tab, ElementState::Pressed)
            .text
            .as_deref(),
        Some("\t")
    );

    let input = input
        .with_physical_key(keyboard::KeyCode::ArrowLeft)
        .with_text("x")
        .with_modifiers(ModifiersState::SHIFT | ModifiersState::ALT)
        .with_repeat(true);
    assert_eq!(
        input.physical_key,
        PhysicalKey::Code(keyboard::KeyCode::ArrowLeft)
    );
    assert_eq!(input.text.as_deref(), Some("x"));
    assert_eq!(input.modifiers, ModifiersState::SHIFT | ModifiersState::ALT);
    assert!(input.is_repeat);

    // A key that produces several characters is not a `KeyCode` either.
    let mut input = key_input(KeyCode::Char('a'), ElementState::Pressed);
    input.logical_key = Key::Character("ab".into());
    assert_eq!(key_code(&input), None);
    input.logical_key = Key::Character("".into());
    assert_eq!(key_code(&input), None);
}

#[test]
fn keyboard_input_matches_key_combinations() {
    let shortcuts = standard_shortcuts();
    let right = KeyboardInput::named(NamedKey::ArrowRight, ElementState::Pressed);
    assert!(right.matches(&shortcuts.move_to_next_char));
    assert!(!right.matches(&shortcuts.select_next_char));
    assert!(!right.matches(&shortcuts.move_to_previous_char));

    let shift_right = right.clone().with_modifiers(ModifiersState::SHIFT);
    assert!(shift_right.matches(&shortcuts.select_next_char));
    assert!(!shift_right.matches(&shortcuts.move_to_next_char));

    // A release never matches.
    let release = KeyboardInput::named(NamedKey::ArrowRight, ElementState::Released);
    assert!(!release.matches(&shortcuts.move_to_next_char));

    // Letter shortcuts are matched by the physical key.
    let modifiers = if cfg!(target_os = "macos") {
        ModifiersState::SUPER
    } else {
        ModifiersState::CONTROL
    };
    let copy = key_input(KeyCode::Char('c'), ElementState::Pressed).with_modifiers(modifiers);
    assert!(copy.matches(&shortcuts.copy));
    assert!(!copy.matches(&shortcuts.paste));
    assert!(!key_input(KeyCode::Char('c'), ElementState::Pressed).matches(&shortcuts.copy));
}

#[test]
fn input_method_event() {
    let event = InputMethodEvent::new(Ime::Commit("text".into()));
    assert_eq!(*event.ime(), Ime::Commit("text".into()));
    assert_eq!(event, event.clone());
    assert_ne!(event, InputMethodEvent::new(Ime::Enabled));
}

#[test]
fn default_has_no_handlers() {
    assert_eq!(MouseEvents::default().mouse_input.handler_counts(), (0, 0));
    assert_eq!(KeyEvents::default().keyboard_input.handler_counts(), (0, 0));
}

/// Lists the registered handlers, e.g. `[before_mouse_input, after_mouse_move]`.
fn list_handlers(events: &[(&str, (usize, usize))]) -> String {
    let mut names = Vec::new();
    for (name, (before_count, after_count)) in events {
        if *before_count > 0 {
            names.push(format!("before_{name}"));
        }
        if *after_count > 0 {
            names.push(format!("after_{name}"));
        }
    }
    format!("[{}]", names.join(", "))
}

fn mouse_handlers(events: &MouseEvents) -> String {
    list_handlers(&[
        ("mouse_input", events.mouse_input.handler_counts()),
        ("mouse_scroll", events.mouse_scroll.handler_counts()),
        ("mouse_enter", events.mouse_enter.handler_counts()),
        ("mouse_move", events.mouse_move.handler_counts()),
        ("mouse_leave", events.mouse_leave.handler_counts()),
        ("mouse_grab_lost", events.mouse_grab_lost.handler_counts()),
    ])
}

fn key_handlers(events: &KeyEvents) -> String {
    list_handlers(&[
        ("keyboard_input", events.keyboard_input.handler_counts()),
        (
            "input_method_event",
            events.input_method_event.handler_counts(),
        ),
        ("focus_event", events.focus_event.handler_counts()),
    ])
}

#[test]
fn events_debug_skips_handlers() {
    let (sender, _queue) = event_queue(1);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let mut mouse_events = MouseEvents::default();
    mouse_events
        .mouse_input
        .add_after_handler(&ctx, |_: &mut Block, _: Event<'_, MouseInputEvent>| Ok(()));
    assert_eq!(format!("{mouse_events:?}"), "MouseEvents { .. }");

    let mut key_events = KeyEvents::default();
    key_events
        .keyboard_input
        .add_after_handler(&ctx, |_: &mut Block, _: Event<'_, KeyboardInput>| Ok(()));
    assert_eq!(
        format!("{key_events:?}"),
        "KeyEvents { is_focusable: None, focus_group: None, .. }"
    );
}

#[test]
fn mouse_events_update() {
    let (sender, _queue) = event_queue(1);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Block, _: Event<'_, MouseInputEvent>| Ok(());
    let mut events = MouseEvents::default();
    assert_eq!(mouse_handlers(&events), "[]");

    events.mouse_input.add_after_handler(&ctx, handler);
    assert_eq!(mouse_handlers(&events), "[after_mouse_input]");
    events
        .mouse_input
        .add_before_handler(&ctx, |_: &mut Block, _: Event<'_, MouseInputEvent>| {
            Ok(true)
        });
    events
        .mouse_leave
        .add_after_handler(&ctx, |_: &mut Block, _: Event<'_, MouseLeaveEvent>| Ok(()));
    events
        .mouse_scroll
        .add_before_handler(&ctx, |_: &mut Block, _: Event<'_, MouseScrollEvent>| {
            Ok(false)
        });
    assert_eq!(
        mouse_handlers(&events),
        "[before_mouse_input, after_mouse_input, before_mouse_scroll, after_mouse_leave]"
    );

    let mut persistent = MouseEvents::default();
    persistent.update(&events);
    assert_eq!(persistent.mouse_input.handler_counts(), (1, 1));
    assert_eq!(persistent.mouse_scroll.handler_counts(), (1, 0));
    assert_eq!(persistent.mouse_enter.handler_counts(), (0, 0));
    assert_eq!(persistent.mouse_move.handler_counts(), (0, 0));
    assert_eq!(persistent.mouse_leave.handler_counts(), (0, 1));
    persistent.update(&MouseEvents::default());
    assert_eq!(mouse_handlers(&persistent), "[]");
}

#[test]
fn key_events_update() {
    let (sender, _queue) = event_queue(1);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Block, _: Event<'_, KeyboardInput>| Ok(());
    let mut events = KeyEvents::default();
    assert_eq!(key_handlers(&events), "[]");

    events.keyboard_input.add_after_handler(&ctx, handler);
    assert_eq!(key_handlers(&events), "[after_keyboard_input]");

    let mut persistent = KeyEvents::default();
    persistent.update(&events);
    assert_eq!(persistent.keyboard_input.handler_counts(), (0, 1));
    persistent.update(&KeyEvents::default());
    assert_eq!(persistent.keyboard_input.handler_counts(), (0, 0));

    events
        .input_method_event
        .add_before_handler(&ctx, |_: &mut Block, _: Event<'_, InputMethodEvent>| {
            Ok(false)
        });
    assert_eq!(
        key_handlers(&events),
        "[after_keyboard_input, before_input_method_event]"
    );
    persistent.update(&events);
    assert_eq!(persistent.input_method_event.handler_counts(), (1, 0));

    events
        .focus_event
        .add_after_handler(&ctx, |_: &mut Block, _: Event<'_, FocusEvent>| Ok(()));
    assert_eq!(
        key_handlers(&events),
        "[after_keyboard_input, before_input_method_event, after_focus_event]"
    );
    persistent.update(&events);
    assert_eq!(persistent.focus_event.handler_counts(), (0, 1));
}

#[test]
fn key_events_focusable_setting() {
    let mut events = KeyEvents::default();
    assert_eq!(events.is_focusable(), None);
    events.set_focusable(false);
    assert_eq!(events.is_focusable(), Some(false));
    assert_eq!(
        format!("{events:?}"),
        "KeyEvents { is_focusable: Some(false), focus_group: None, .. }"
    );

    // `update` takes the setting and reports no modification.
    let mut persistent = KeyEvents::default();
    assert_eq!(persistent.update(&events), UpdateFlags::default());
    assert_eq!(persistent.is_focusable(), Some(false));
    events.set_focusable(true);
    assert_eq!(persistent.update(&events), UpdateFlags::default());
    assert_eq!(persistent.is_focusable(), Some(true));
    assert_eq!(
        format!("{persistent:?}"),
        "KeyEvents { is_focusable: Some(true), focus_group: None, .. }"
    );
    // The setting is no longer specified.
    assert_eq!(
        persistent.update(&KeyEvents::default()),
        UpdateFlags::default()
    );
    assert_eq!(persistent.is_focusable(), None);
}

#[test]
fn widget_with_key_events_is_focusable_by_default() {
    let button = Button::new("a");
    assert!(button.is_focusable_by_default());
    assert!(button.is_focusable());
    assert_eq!(AsRef::<KeyEvents>::as_ref(&button).is_focusable(), None);

    let button = button.with_focusable(false);
    assert!(button.is_focusable_by_default());
    assert!(!button.is_focusable());
    assert_eq!(
        AsRef::<KeyEvents>::as_ref(&button).is_focusable(),
        Some(false)
    );
    assert!(button.with_focusable(true).is_focusable());
}

#[test]
fn widget_with_key_events_defaults() {
    let button = Button::new("a");
    assert_eq!(button.key_event_delegate(), None);
    assert!(!button.accepts_input_method());
}

#[test]
fn methods_macros_define_builders() {
    let (sender, _queue) = event_queue(1);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let layout = Block::new()
        .before_mouse_input(&ctx, |_: &mut Block, _: Event<'_, MouseInputEvent>| {
            Ok(false)
        })
        .before_mouse_scroll(&ctx, |_: &mut Block, _: Event<'_, MouseScrollEvent>| {
            Ok(false)
        })
        .before_mouse_enter(&ctx, |_: &mut Block, _: Event<'_, MouseEnterEvent>| {
            Ok(false)
        })
        .before_mouse_move(&ctx, |_: &mut Block, _: Event<'_, MouseMoveEvent>| {
            Ok(false)
        })
        .before_mouse_leave(&ctx, |_: &mut Block, _: Event<'_, MouseLeaveEvent>| {
            Ok(false)
        })
        .before_mouse_grab_lost(&ctx, |_: &mut Block, _: Event<'_, MouseGrabLostEvent>| {
            Ok(false)
        });
    let mouse_events = layout.as_widget_with_mouse_events().unwrap().as_ref();
    assert_eq!(
        mouse_handlers(mouse_events),
        "[before_mouse_input, before_mouse_scroll, before_mouse_enter, before_mouse_move, \
         before_mouse_leave, before_mouse_grab_lost]"
    );
    let layout = Block::new()
        .after_mouse_input(&ctx, |_: &mut Block, _: Event<'_, MouseInputEvent>| Ok(()))
        .after_mouse_scroll(&ctx, |_: &mut Block, _: Event<'_, MouseScrollEvent>| Ok(()))
        .after_mouse_enter(&ctx, |_: &mut Block, _: Event<'_, MouseEnterEvent>| Ok(()))
        .after_mouse_move(&ctx, |_: &mut Block, _: Event<'_, MouseMoveEvent>| Ok(()))
        .after_mouse_leave(&ctx, |_: &mut Block, _: Event<'_, MouseLeaveEvent>| Ok(()))
        .after_mouse_grab_lost(&ctx, |_: &mut Block, _: Event<'_, MouseGrabLostEvent>| {
            Ok(())
        });
    let mouse_events = layout.as_widget_with_mouse_events().unwrap().as_ref();
    assert_eq!(
        mouse_handlers(mouse_events),
        "[after_mouse_input, after_mouse_scroll, after_mouse_enter, after_mouse_move, \
         after_mouse_leave, after_mouse_grab_lost]"
    );

    let button = Button::new("a")
        .before_keyboard_input(&ctx, |_: &mut Block, _: Event<'_, KeyboardInput>| Ok(false))
        .after_keyboard_input(&ctx, |_: &mut Block, _: Event<'_, KeyboardInput>| Ok(()))
        .before_input_method_event(&ctx, |_: &mut Block, _: Event<'_, InputMethodEvent>| {
            Ok(false)
        })
        .after_input_method_event(&ctx, |_: &mut Block, _: Event<'_, InputMethodEvent>| Ok(()));
    let key_events = button.as_widget_with_key_events().unwrap().as_ref();
    assert_eq!(
        key_handlers(key_events),
        "[before_keyboard_input, after_keyboard_input, before_input_method_event, \
         after_input_method_event]"
    );
}

#[test]
fn key_events_focus_group_setting() {
    let (first, second) = (DynWidgetRef::new(), DynWidgetRef::new());
    let mut events = KeyEvents::default();
    assert_eq!(events.focus_group(), None);
    events.set_focus_group(first);
    assert_eq!(events.focus_group(), Some(first.id()));
    events.set_focus_group(second);
    assert_eq!(events.focus_group(), Some(second.id()));

    // `update` takes the group and reports no modification.
    let mut persistent = KeyEvents::default();
    assert_eq!(persistent.update(&events), UpdateFlags::default());
    assert_eq!(persistent.focus_group(), Some(second.id()));
    assert_eq!(
        persistent.update(&KeyEvents::default()),
        UpdateFlags::default()
    );
    assert_eq!(persistent.focus_group(), None);
}
