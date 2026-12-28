use {
    super::*,
    crate::{
        event::event_queue,
        test_widgets::{UpdateForTests, built_children},
        tree::WidgetId,
        widget::{TypeMismatch, UpdateFlags},
        widgets::Button,
    },
    derive_more::Debug,
};

/// A widget with a place that a group can be bound to.
#[derive(Debug, Clone, Default, Widget)]
struct Owner {
    color: u32,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Owner {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(BuildOutput::new())
    }
}

#[test]
fn new_has_no_value_and_no_reference() {
    let group = RadioGroup::<u32>::new();
    assert_eq!(group.value(), None);
    assert!(!group.value.is_specified());
    assert_eq!(group.widget_ref(), None);
    assert_eq!(
        format!("{group:?}"),
        "RadioGroup { value: Unspecified(None), .. }"
    );
}

#[test]
fn with_value_specifies_value() {
    let group = RadioGroup::new().with_value("a".to_owned());
    assert_eq!(group.value().map(String::as_str), Some("a"));
    assert!(group.value.is_specified());
}

#[test]
fn widget_ref_is_the_first_attached_reference() {
    let (first, second) = (WidgetRef::new(), WidgetRef::new());
    let group = RadioGroup::<u32>::new().with_ref(first).with_ref(second);
    assert_eq!(group.widget_ref(), Some(first));
    assert_ne!(group.widget_ref(), Some(second));
}

#[test]
fn bind_some_value_specifies_value_of_place() {
    let (sender, _queue) = event_queue(10);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let bind = Bind::new(&5, |owner: &mut Owner| &mut owner.color);
    let group = RadioGroup::<u32>::new().bind_some_value(&ctx, bind);
    assert_eq!(group.value(), Some(&5));
    assert!(group.value.is_specified());
}

#[test]
fn update_takes_specified_value_and_resets_it_later() {
    let mut group = RadioGroup::<u32>::new();
    let new = RadioGroup::<u32>::new().with_value(2);
    let flags = group.update_for_tests(&new).unwrap();
    assert!(flags.contains(UpdateFlags::data_modified));
    assert_eq!(group.value(), Some(&2));
    let flags = group.update_for_tests(&new).unwrap();
    assert!(!flags.contains(UpdateFlags::data_modified));

    let flags = group.update_for_tests(&RadioGroup::<u32>::new()).unwrap();
    assert!(flags.contains(UpdateFlags::data_modified));
    assert_eq!(group.value(), None);
}

#[test]
fn update_reports_changed_reference() {
    let mut group = RadioGroup::<u32>::new().with_ref(WidgetRef::new());
    let new = RadioGroup::<u32>::new().with_ref(WidgetRef::new());
    let flags = group.update_for_tests(&new).unwrap();
    assert!(flags.contains(UpdateFlags::refs_modified));
    assert_eq!(group.widget_ref(), new.widget_ref());
}

#[test]
fn update_rejects_other_type() {
    let mut group = RadioGroup::<u32>::new();
    assert_eq!(
        group.update_for_tests(&Button::new("One")),
        Err(TypeMismatch)
    );
    assert_eq!(
        group.update_for_tests(&RadioGroup::<i64>::new()),
        Err(TypeMismatch)
    );
}

#[test]
fn clone_box() {
    let copy = RadioGroup::new().with_value(4).clone_box();
    let copy = copy.downcast_ref::<RadioGroup<i32>>().unwrap();
    assert_eq!(copy.value(), Some(&4));
}

#[test]
fn group_is_not_a_visual_widget() {
    let group = RadioGroup::new().with_value(1);
    assert_eq!(built_children(&group).keys().count(), 0);
    assert!(group.as_widget_with_style().is_none());
    assert!(group.as_widget_with_accessibility().is_none());
    assert!(group.as_widget_with_key_events().is_none());
    assert!(group.as_widget_with_mouse_events().is_none());
    assert!(group.as_widget_with_layout().is_none());
    assert!(group.as_widget_with_size_hint().is_none());
    assert!(group.as_widget_with_draw().is_none());
}
