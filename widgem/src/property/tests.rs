use {
    self::Emitted::{Changed, Requested},
    super::*,
    crate::{
        event::{Event, EventQueueReceiver, EventQueueSender, event_queue},
        system::System,
        tree::WidgetId,
        widget_ref::{DynWidgetRef, WidgetRef},
        widgets::Block,
    },
    std::{
        mem,
        sync::{Arc, Mutex},
    },
};

#[test]
fn default() {
    let property = Property::<i32>::default();
    assert_eq!(*property.get(), 0);
    assert!(!property.is_specified());

    let property = ObservableProperty::<String>::default();
    assert_eq!(property.get(), "");
    assert!(!property.is_specified());
}

#[test]
fn specified_and_unspecified() {
    let property = Property::specified(5);
    assert_eq!(*property.get(), 5);
    assert!(property.is_specified());
    let property = Property::unspecified(5);
    assert_eq!(*property.get(), 5);
    assert!(!property.is_specified());

    let property = specified(5);
    assert_eq!(*property.get(), 5);
    assert!(property.is_specified());
    let property = ObservableProperty::unspecified(5);
    assert_eq!(*property.get(), 5);
    assert!(!property.is_specified());
}

#[test]
fn specify() {
    let mut property = Property::unspecified(1);
    property.specify(2);
    assert_eq!(property, Property::specified(2));

    let mut property = ObservableProperty::unspecified(1);
    property.specify(2);
    assert_eq!(*property.get(), 2);
    assert!(property.is_specified());
}

#[test]
fn debug() {
    assert_eq!(format!("{:?}", Property::specified(5)), "Specified(5)");
    assert_eq!(
        format!("{:?}", Property::unspecified("a")),
        r#"Unspecified("a")"#
    );
    assert_eq!(format!("{:?}", specified(5)), "Specified(5)");
    assert_eq!(
        format!("{:?}", ObservableProperty::unspecified("a")),
        r#"Unspecified("a")"#
    );
}

#[test]
fn update_of_property() {
    let mut property = Property::unspecified(1);
    for (new, expected) in [
        (Property::unspecified(1), UpdateFlags::empty()),
        // Becoming specified with the same value is a modification.
        (Property::specified(1), UpdateFlags::data_modified),
        (Property::specified(1), UpdateFlags::empty()),
        (Property::specified(2), UpdateFlags::data_modified),
        // No longer specified: reset to the default value.
        (Property::unspecified(1), UpdateFlags::data_modified),
        (Property::unspecified(1), UpdateFlags::empty()),
    ] {
        assert_eq!(property.update(&new), expected, "{new:?}");
        assert_eq!(property, new);
    }
}

#[test]
fn another_ref_is_a_modification() {
    let (old, new) = (WidgetRef::<Block>::new(), WidgetRef::<Block>::new());
    let mut property = Property::specified(old);
    assert_eq!(
        property.update(&Property::specified(old)),
        UpdateFlags::empty()
    );
    assert_eq!(
        property.update(&Property::specified(new)),
        UpdateFlags::data_modified
    );
    assert_eq!(*property.get(), new);

    let (old, new) = (DynWidgetRef::from(old), DynWidgetRef::from(new));
    let mut property = Property::specified(vec![old]);
    assert_eq!(
        property.update(&Property::specified(vec![new])),
        UpdateFlags::data_modified
    );
    assert_eq!(*property.get(), [new]);
}

/// Creates a specified observable property.
fn specified<T>(value: T) -> ObservableProperty<T> {
    let mut property = ObservableProperty::unspecified(value);
    property.is_specified = true;
    property
}

/// An event of `ObservableProperty`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Emitted {
    Changed(i32),
    Requested(i32),
}

/// Receives the events of properties.
struct Log {
    sender: EventQueueSender,
    receiver: EventQueueReceiver,
    events: Arc<Mutex<Vec<Emitted>>>,
}

impl Log {
    fn new() -> Self {
        let (sender, receiver) = event_queue(10);
        Self {
            sender,
            receiver,
            events: Arc::default(),
        }
    }

    /// Adds handlers of both events to a property.
    fn observe(&self, mut property: ObservableProperty<i32>) -> ObservableProperty<i32> {
        let ctx = BuildContext::new(WidgetId::for_tests(1), &self.sender);
        let events = self.events.clone();
        property.add_changed_handler(&ctx, move |_: &mut Block, event: Event<'_, i32>| {
            events.lock().unwrap().push(Changed(event.into_data()));
            Ok(())
        });
        let events = self.events.clone();
        property.add_change_requested_handler(&ctx, move |_: &mut Block, event: Event<'_, i32>| {
            events.lock().unwrap().push(Requested(event.into_data()));
            Ok(())
        });
        property
    }

    fn specified(&self, value: i32) -> ObservableProperty<i32> {
        self.observe(specified(value))
    }

    fn unspecified(&self, value: i32) -> ObservableProperty<i32> {
        self.observe(ObservableProperty::unspecified(value))
    }

    /// Returns the events emitted since the previous call.
    fn take(&self) -> Vec<Emitted> {
        let mut widget = Block::new();
        let mut system = System::new();
        while let Some(call) = self.receiver.pop() {
            call.invoke(&mut widget, &mut system);
        }
        mem::take(&mut self.events.lock().unwrap())
    }
}

#[test]
fn specify_emits_nothing() {
    let log = Log::new();
    let mut property = log.unspecified(1);
    property.specify(4);
    assert_eq!(*property.get(), 4);
    assert!(property.is_specified());
    assert_eq!(log.take(), []);

    // The handlers are kept.
    property.set_or_emit(5);
    assert_eq!(log.take(), [Requested(5)]);
}

#[test]
fn set_or_emit_changes_unspecified() {
    let log = Log::new();
    let mut property = log.unspecified(1);
    property.set_or_emit(1);
    assert_eq!(log.take(), []);
    property.set_or_emit(2);
    property.set_or_emit(2);
    assert_eq!(*property.get(), 2);
    assert!(!property.is_specified());
    assert_eq!(log.take(), [Changed(2)]);
}

#[test]
fn set_or_emit_requests_change_of_specified() {
    let log = Log::new();
    let mut property = log.specified(1);
    property.set_or_emit(1);
    assert_eq!(log.take(), []);
    property.set_or_emit(2);
    property.set_or_emit(2);
    property.set_or_emit(3);
    assert_eq!(log.take(), [Requested(2), Requested(3)]);
    assert_eq!(*property.get(), 1);

    // The user returns to the current value before the owner has responded.
    property.set_or_emit(1);
    property.set_or_emit(1);
    assert_eq!(log.take(), [Requested(1)]);
}

#[test]
fn update_is_a_response_to_the_request() {
    let log = Log::new();
    let mut property = log.specified(1);
    property.set_or_emit(2);
    assert_eq!(log.take(), [Requested(2)]);
    // Accepted.
    assert_eq!(
        property.update(&log.specified(2)),
        UpdateFlags::data_modified
    );
    assert_eq!(log.take(), [Changed(2)]);

    // The owner returns to the old value: the same value can be requested again.
    property.update(&log.specified(1));
    assert_eq!(log.take(), [Changed(1)]);
    property.set_or_emit(2);
    assert_eq!(log.take(), [Requested(2)]);

    // Rejected: the same value can be requested again too.
    assert_eq!(property.update(&log.specified(1)), UpdateFlags::empty());
    assert_eq!(log.take(), []);
    property.set_or_emit(2);
    assert_eq!(log.take(), [Requested(2)]);

    // Replaced with another value.
    property.update(&log.specified(5));
    assert_eq!(*property.get(), 5);
    assert_eq!(log.take(), [Changed(5)]);
}

#[test]
fn update_of_observable_property() {
    let log = Log::new();
    let mut property = log.unspecified(1);
    property.set_or_emit(7);
    assert_eq!(log.take(), [Changed(7)]);

    for (new, expected_value, expected_flags, expected_events) in [
        // An unspecified value is retained.
        (log.unspecified(1), 7, UpdateFlags::empty(), vec![]),
        // It becomes specified, with the same value and with another one.
        (log.specified(7), 7, UpdateFlags::data_modified, vec![]),
        (log.specified(7), 7, UpdateFlags::empty(), vec![]),
        // It's no longer specified: the value is reset to the default.
        (
            log.unspecified(1),
            1,
            UpdateFlags::data_modified,
            vec![Changed(1)],
        ),
        (log.unspecified(2), 1, UpdateFlags::empty(), vec![]),
        (
            log.specified(8),
            8,
            UpdateFlags::data_modified,
            vec![Changed(8)],
        ),
        (
            log.specified(9),
            9,
            UpdateFlags::data_modified,
            vec![Changed(9)],
        ),
        // It already has the default value.
        (log.unspecified(9), 9, UpdateFlags::data_modified, vec![]),
    ] {
        assert_eq!(property.update(&new), expected_flags, "{new:?}");
        assert_eq!(*property.get(), expected_value, "{new:?}");
        assert_eq!(property.is_specified(), new.is_specified(), "{new:?}");
        assert_eq!(log.take(), expected_events, "{new:?}");
    }
}

#[test]
fn update_notifies_new_handlers() {
    let (old_log, new_log) = (Log::new(), Log::new());
    let mut property = old_log.specified(1);
    property.update(&new_log.specified(2));
    assert_eq!(old_log.take(), []);
    assert_eq!(new_log.take(), [Changed(2)]);
}

#[test]
fn request_is_forgotten_when_property_is_no_longer_specified() {
    let log = Log::new();
    let mut property = log.specified(1);
    property.set_or_emit(2);
    property.update(&log.unspecified(0));
    assert_eq!(log.take(), [Requested(2), Changed(0)]);
    property.set_or_emit(2);
    assert_eq!(*property.get(), 2);
    assert_eq!(log.take(), [Changed(2)]);
}
