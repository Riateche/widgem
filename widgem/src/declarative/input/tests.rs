use {
    super::*,
    crate::declarative::{
        event::{Event, event_queue},
        render_context::RenderContext,
        tree::WidgetId,
        widget::Widget,
        widgets::Layout,
    },
};

#[test]
fn constructors() {
    let mouse = MouseInput::new(MouseButton::Left, Action::Down);
    assert_eq!(mouse.button, MouseButton::Left);
    assert_eq!(mouse.action, Action::Down);
    assert_ne!(mouse, MouseInput::new(MouseButton::Right, Action::Down));
    assert_ne!(mouse, MouseInput::new(MouseButton::Left, Action::Up));

    let keyboard = KeyboardInput::new(KeyCode::Char('a'), Action::Up);
    assert_eq!(keyboard.key, KeyCode::Char('a'));
    assert_eq!(keyboard.action, Action::Up);
    assert_ne!(keyboard, KeyboardInput::new(KeyCode::Space, Action::Up));
}

#[test]
fn default_has_no_receivers() {
    assert_eq!(MouseEvents::default().mouse_input.receiver_count(), 0);
    assert_eq!(KeyEvents::default().keyboard_input.receiver_count(), 0);
}

#[test]
fn mouse_events_debug_and_update() {
    let (sender, _queue) = event_queue(1);
    let ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Layout, _: Event<'_, MouseInput>| Ok(());
    let mut events = MouseEvents::default();
    assert_eq!(format!("{events:?}"), "[]");

    events.mouse_input.add_handler(&ctx, handler);
    assert_eq!(format!("{events:?}"), "[mouse_input]");

    let mut persistent = MouseEvents::default();
    persistent.update(&events);
    assert_eq!(persistent.mouse_input.receiver_count(), 1);
    persistent.update(&MouseEvents::default());
    assert_eq!(persistent.mouse_input.receiver_count(), 0);
}

#[test]
fn key_events_debug_and_update() {
    let (sender, _queue) = event_queue(1);
    let ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let handler = |_: &mut Layout, _: Event<'_, KeyboardInput>| Ok(());
    let mut events = KeyEvents::default();
    assert_eq!(format!("{events:?}"), "[]");

    events.keyboard_input.add_handler(&ctx, handler);
    assert_eq!(format!("{events:?}"), "[keyboard_input]");

    let mut persistent = KeyEvents::default();
    persistent.update(&events);
    assert_eq!(persistent.keyboard_input.receiver_count(), 1);
    persistent.update(&KeyEvents::default());
    assert_eq!(persistent.keyboard_input.receiver_count(), 0);
}

#[test]
fn methods_macros_define_builders() {
    let (sender, _queue) = event_queue(1);
    let ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let layout = Layout::new()
        .on_mouse_input(&ctx, |_: &mut Layout, _: Event<'_, MouseInput>| Ok(()))
        .on_keyboard_input(&ctx, |_: &mut Layout, _: Event<'_, KeyboardInput>| Ok(()));
    assert_ne!(
        layout
            .as_widget_with_mouse_events()
            .unwrap()
            .mouse_events()
            .mouse_input
            .receiver_count(),
        0
    );
    assert_ne!(
        layout
            .as_widget_with_key_events()
            .unwrap()
            .key_events()
            .keyboard_input
            .receiver_count(),
        0
    );
}
