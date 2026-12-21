use {
    super::*,
    crate::{
        declarative::{
            event::{Event, event_queue},
            render_context::RenderContext,
            tree::WidgetId,
            widget::Widget,
            widgets::Layout,
        },
        types::{Point, PpxSuffix},
    },
    winit::event::{DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase},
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
    let handler = |_: &mut Layout, _: Event<'_, MouseInputEvent>| Ok(());
    let mut events = MouseEvents::default();
    assert_eq!(format!("{events:?}"), "[]");

    events.mouse_input.add_handler(&ctx, handler);
    assert_eq!(format!("{events:?}"), "[mouse_input]");
    events
        .mouse_leave
        .add_handler(&ctx, |_: &mut Layout, _: Event<'_, MouseLeaveEvent>| Ok(()));
    events.mouse_scroll.add_handler(
        &ctx,
        |_: &mut Layout, _: Event<'_, MouseScrollEvent>| Ok(()),
    );
    assert_eq!(
        format!("{events:?}"),
        "[mouse_input, mouse_scroll, mouse_leave]"
    );

    let mut persistent = MouseEvents::default();
    persistent.update(&events);
    assert_eq!(persistent.mouse_input.receiver_count(), 1);
    assert_eq!(persistent.mouse_scroll.receiver_count(), 1);
    assert_eq!(persistent.mouse_enter.receiver_count(), 0);
    assert_eq!(persistent.mouse_move.receiver_count(), 0);
    assert_eq!(persistent.mouse_leave.receiver_count(), 1);
    persistent.update(&MouseEvents::default());
    assert_eq!(format!("{persistent:?}"), "[]");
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
        .on_mouse_input(&ctx, |_: &mut Layout, _: Event<'_, MouseInputEvent>| Ok(()))
        .on_mouse_scroll(
            &ctx,
            |_: &mut Layout, _: Event<'_, MouseScrollEvent>| Ok(()),
        )
        .on_mouse_enter(&ctx, |_: &mut Layout, _: Event<'_, MouseEnterEvent>| Ok(()))
        .on_mouse_move(&ctx, |_: &mut Layout, _: Event<'_, MouseMoveEvent>| Ok(()))
        .on_mouse_leave(&ctx, |_: &mut Layout, _: Event<'_, MouseLeaveEvent>| Ok(()))
        .on_keyboard_input(&ctx, |_: &mut Layout, _: Event<'_, KeyboardInput>| Ok(()));
    let mouse_events = layout.as_widget_with_mouse_events().unwrap().mouse_events();
    assert_eq!(
        format!("{mouse_events:?}"),
        "[mouse_input, mouse_scroll, mouse_enter, mouse_move, mouse_leave]"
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
