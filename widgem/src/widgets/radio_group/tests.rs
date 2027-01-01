use {
    super::*,
    crate::{
        app::App,
        bind::{Bind, bind},
        event::event_queue,
        key::KeyPath,
        system::SystemContext,
        test_widgets::{UpdateForTests, built_children, test_app},
        tree::WidgetId,
        widget::{TypeMismatch, UpdateFlags},
        widgets::Button,
    },
    derive_more::Debug,
};

/// Creates a radio group with a value that is not built by any widget.
fn group<T: ItemValue>(value: T) -> RadioGroup<T> {
    let (sender, _queue) = event_queue(10);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    RadioGroup::new(&ctx, Bind::new(value, |_: &mut Root, _| Ok(())))
}

/// Builds a radio group bound to `color`, with its own handler if `is_custom`.
#[derive(Debug, Clone, Default, Widget)]
struct Root {
    color: u32,
    is_custom: bool,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Root {
    fn color_change_requested(&mut self, event: Event<'_, u32>) -> anyhow::Result<()> {
        self.color = event.into_data() + 100;
        Ok(())
    }
}

impl Build for Root {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let bind = if self.is_custom {
            Bind::new(self.color, Self::color_change_requested)
        } else {
            bind!(self.color)
        };
        let group = RadioGroup::new(ctx, bind).with_ref(ctx.new_ref());
        BuildOutput::new().with_child(group.with_key("group").arc())
    }
}

/// Reports the value of a radio button to the group built by `Root`, like the button does.
fn check_button(app: &mut App, value: u32) {
    let path: KeyPath = ".group".parse().unwrap();
    let group = app.ui().widget_at::<RadioGroup<u32>>(&path).unwrap();
    let group_ref = group.widget_ref().unwrap();
    let root = app.ui().root();
    SystemContext::new(app.system_mut(), root).call_widget(
        group_ref,
        RadioGroup::radio_button_checked,
        value,
    );
    app.process_events().unwrap();
}

fn root(app: &App) -> (u32, u32) {
    let path: KeyPath = "root".parse().unwrap();
    let root = app.ui().widget_at::<Root>(&path).unwrap();
    let group = app
        .ui()
        .widget_at::<RadioGroup<u32>>(&".group".parse().unwrap());
    (root.color, *group.unwrap().value())
}

#[test]
fn new_binds_value_and_has_no_reference() {
    let group = group(5u32);
    assert_eq!(*group.value(), 5);
    assert!(group.value.is_specified());
    assert_eq!(group.widget_ref(), None);
    assert_eq!(
        format!("{group:?}"),
        "RadioGroup { value: Specified(5), .. }"
    );
}

#[test]
fn widget_ref_is_the_first_attached_reference() {
    let (first, second) = (WidgetRef::new(), WidgetRef::new());
    let group = group(0u32).with_ref(first).with_ref(second);
    assert_eq!(group.widget_ref(), Some(first));
    assert_ne!(group.widget_ref(), Some(second));
}

#[test]
fn checked_button_changes_bound_place() {
    let mut app = test_app(Root {
        color: 1,
        ..Root::default()
    })
    .unwrap();
    assert_eq!(root(&app), (1, 1));
    check_button(&mut app, 2);
    assert_eq!(root(&app), (2, 2));
    check_button(&mut app, 2);
    check_button(&mut app, 3);
    assert_eq!(root(&app), (3, 3));
}

#[test]
fn checked_button_calls_custom_handler() {
    let mut app = test_app(Root {
        color: 1,
        is_custom: true,
        ..Root::default()
    })
    .unwrap();
    check_button(&mut app, 2);
    assert_eq!(root(&app), (102, 102));
}

#[test]
fn update_takes_bound_value() {
    let mut group = group(1u32);
    let flags = group.update_for_tests(&self::group(2u32)).unwrap();
    assert!(flags.contains(UpdateFlags::data_modified));
    assert_eq!(*group.value(), 2);
    let flags = group.update_for_tests(&self::group(2u32)).unwrap();
    assert!(!flags.contains(UpdateFlags::data_modified));
}

#[test]
fn update_reports_changed_reference() {
    let mut group = group(0u32).with_ref(WidgetRef::new());
    let new = self::group(0u32).with_ref(WidgetRef::new());
    let flags = group.update_for_tests(&new).unwrap();
    assert!(flags.contains(UpdateFlags::refs_modified));
    assert_eq!(group.widget_ref(), new.widget_ref());
}

#[test]
fn update_rejects_other_type() {
    let mut group = group(0u32);
    assert_eq!(
        group.update_for_tests(&Button::new("One")),
        Err(TypeMismatch)
    );
    assert_eq!(
        group.update_for_tests(&self::group(0i64)),
        Err(TypeMismatch)
    );
}

#[test]
fn clone_box() {
    let copy = group(4i32).clone_box();
    let copy = copy.downcast_ref::<RadioGroup<i32>>().unwrap();
    assert_eq!(*copy.value(), 4);
}

#[test]
fn group_is_not_a_visual_widget() {
    let group = group(1u32);
    assert_eq!(built_children(&group).keys().count(), 0);
    assert!(group.as_widget_with_style().is_none());
    assert!(group.as_widget_with_accessibility().is_none());
    assert!(group.as_widget_with_key_events().is_none());
    assert!(group.as_widget_with_mouse_events().is_none());
    assert!(group.as_widget_with_layout().is_none());
    assert!(group.as_widget_with_size_hint().is_none());
    assert!(group.as_widget_with_draw().is_none());
}
