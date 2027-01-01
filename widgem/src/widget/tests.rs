use {
    super::*,
    crate::{
        accessibility::{Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest},
        event::{Event, EventEmitter, event_queue},
        input::{KeyEvents, MouseEvents},
        property::{ObservableProperty, Property},
        style::{PseudoClasses, Style},
        system::System,
        test_widgets::{UpdateForTests, built_children, single_built, test_pixmap},
        tree::WidgetId,
        widgets::{Block, Image, Text},
    },
    derive_more::Debug,
};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Mode {
    #[default]
    Normal,
    Compact,
}

/// A widget with all kinds of fields supported by `#[derive(Widget)]`.
#[derive(Debug, Clone, Widget)]
struct Sample {
    #[property(required)]
    title: Property<String>,
    #[property(required)]
    count: Property<u32>,
    #[property(required, copy)]
    mode: Property<Mode>,
    #[property(required)]
    tags: Property<Vec<String>>,
    icon: Property<Option<String>>,
    #[property(default = 5)]
    size: ObservableProperty<u32>,
    limit: Property<Option<u32>>,
    #[property(copy)]
    alt_mode: Property<Mode>,
    note: Property<String>,
    #[debug(skip)]
    changed: EventEmitter<u32>,
    clicks: u32,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Sample {
    fn example() -> Self {
        Self::new("title", 1, Mode::Normal, vec!["a".into()])
    }

    fn set_clicks(&mut self, event: Event<'_, u32>) -> anyhow::Result<()> {
        self.clicks = event.into_data();
        Ok(())
    }
}

impl Build for Sample {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(Text::new()
            .with_text(format!("{} {}", self.title(), self.clicks))
            .arc()
            .into())
    }
}

/// A widget without required properties.
#[derive(Debug, Clone, Widget)]
struct Optional {
    #[property(default = true)]
    is_visible: Property<bool>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Optional {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(Text::new().with_text("optional").arc().into())
    }
}

#[test]
fn widget_has_no_size_hint_by_default() {
    assert!(Block::new().as_widget_with_size_hint().is_none());
    assert!(
        Text::new()
            .with_text("a")
            .as_widget_with_size_hint()
            .is_some()
    );
    // `#[provide_extensions(WidgetWithSizeHint)]`
    assert!(
        Image::new(test_pixmap())
            .as_widget_with_size_hint()
            .is_some()
    );
}

#[test]
fn widget_does_not_arrange_children_by_default() {
    let layout = Block::new();
    assert!(layout.as_widget_with_layout().is_none());
}

#[test]
fn widget_does_not_draw_by_default() {
    assert!(Block::new().as_widget_with_draw().is_none());
    assert!(Text::new().with_text("a").as_widget_with_draw().is_some());
    // `#[provide_extensions(WidgetWithDraw)]`
    assert!(Image::new(test_pixmap()).as_widget_with_draw().is_some());
}

#[test]
fn derived_new_and_getters() {
    let sample = Sample::new("title", 1, Mode::Compact, vec!["a".into()]);
    let title: &str = sample.title();
    assert_eq!(title, "title");
    let count: u32 = sample.count();
    assert_eq!(count, 1);
    let mode: Mode = sample.mode();
    assert_eq!(mode, Mode::Compact);
    let tags: &Vec<String> = sample.tags();
    assert_eq!(tags, &["a"]);

    let icon: Option<&str> = sample.icon();
    assert_eq!(icon, None);
    let size: u32 = sample.size();
    assert_eq!(size, 5);
    let limit: Option<u32> = sample.limit();
    assert_eq!(limit, None);
    let alt_mode: Mode = sample.alt_mode();
    assert_eq!(alt_mode, Mode::Normal);
    let note: &str = sample.note();
    assert_eq!(note, "");

    assert!(!sample.icon.is_specified());
    assert!(!sample.size.is_specified());
    assert_eq!(sample.changed.receiver_count(), 0);
    assert_eq!(sample.clicks, 0);
}

#[test]
fn derived_new_without_required_properties() {
    let optional = Optional::new();
    assert!(optional.is_visible());
    assert!(!optional.is_visible.is_specified());
    assert!(!optional.with_visible(false).is_visible());
}

#[test]
fn derived_setters_specify_properties() {
    let sample = Sample::example()
        .with_icon("icon.png")
        .with_size(5)
        .with_limit(3)
        .with_alt_mode(Mode::Compact)
        .with_note("note");
    assert_eq!(sample.icon(), Some("icon.png"));
    assert_eq!(sample.size(), 5);
    assert_eq!(sample.limit(), Some(3));
    assert_eq!(sample.alt_mode(), Mode::Compact);
    assert_eq!(sample.note(), "note");
    assert!(sample.icon.is_specified());
    assert!(sample.size.is_specified());
    assert!(sample.limit.is_specified());
    assert!(sample.alt_mode.is_specified());
    assert!(sample.note.is_specified());
}

#[test]
fn derived_update_overwrites_required_properties() {
    let mut sample = Sample::example();
    assert_eq!(
        sample.update_for_tests(&Sample::example()),
        Ok(UpdateFlags::empty())
    );

    let new = Sample::new("new", 2, Mode::Compact, Vec::new());
    assert_eq!(
        sample.update_for_tests(&new),
        Ok(UpdateFlags::data_modified)
    );
    assert_eq!(sample.title(), "new");
    assert_eq!(sample.count(), 2);
    assert_eq!(sample.mode(), Mode::Compact);
    assert!(sample.tags().is_empty());
    assert_eq!(sample.update_for_tests(&new), Ok(UpdateFlags::empty()));
}

#[test]
fn derived_update_updates_optional_properties() {
    let mut sample = Sample::example();
    assert_eq!(
        sample.update_for_tests(&Sample::example().with_size(7)),
        Ok(UpdateFlags::data_modified)
    );
    assert_eq!(sample.size(), 7);
    assert_eq!(
        sample.update_for_tests(&Sample::example().with_size(7)),
        Ok(UpdateFlags::empty())
    );

    // A property that is no longer specified is reset to its default value.
    assert_eq!(
        sample.update_for_tests(&Sample::example().with_size(7).with_limit(3)),
        Ok(UpdateFlags::data_modified)
    );
    assert_eq!(
        sample.update_for_tests(&Sample::example()),
        Ok(UpdateFlags::data_modified)
    );
    assert_eq!(sample.size(), 5);
    assert_eq!(sample.limit(), None);

    // An unspecified property keeps the value set by the widget itself.
    sample.size.set_or_emit(9);
    assert_eq!(
        sample.update_for_tests(&Sample::example()),
        Ok(UpdateFlags::empty())
    );
    assert_eq!(sample.size(), 9);

    // All properties are updated, not only the first modified one.
    let new = Sample::example().with_icon("icon.png").with_note("note");
    assert_eq!(
        sample.update_for_tests(&new),
        Ok(UpdateFlags::data_modified)
    );
    assert_eq!(sample.icon(), Some("icon.png"));
    assert_eq!(sample.note(), "note");
}

#[test]
fn derived_update_retains_hidden_state() {
    let mut sample = Sample::example();
    sample.clicks = 3;
    let mut new = Sample::example();
    new.clicks = 10;
    assert_eq!(sample.update_for_tests(&new), Ok(UpdateFlags::empty()));
    assert_eq!(sample.clicks, 3);
}

#[test]
fn derived_update_replaces_event_handlers() {
    let (sender, _receiver) = event_queue(1);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let mut sample = Sample::example();
    let new = Sample::example().on_changed(&ctx, Sample::set_clicks);
    assert_eq!(new.changed.receiver_count(), 1);

    // Handlers do not count as a modification.
    assert_eq!(sample.update_for_tests(&new), Ok(UpdateFlags::empty()));
    assert_eq!(sample.changed.receiver_count(), 1);
    assert_eq!(
        sample.update_for_tests(&Sample::example()),
        Ok(UpdateFlags::empty())
    );
    assert_eq!(sample.changed.receiver_count(), 0);
}

#[test]
fn derived_observable_property_events() {
    let (sender, receiver) = event_queue(10);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let new = || {
        Sample::example()
            .on_size_changed(&ctx, |_: &mut Sample, _| Ok(()))
            .on_size_change_requested(&ctx, |_: &mut Sample, _| Ok(()))
    };
    let mut sample = Sample::example();
    assert_eq!(sample.update_for_tests(&new()), Ok(UpdateFlags::empty()));
    // The order of the builder methods doesn't matter: the handlers are kept.
    let specified = new().with_size(7);
    sample.update_for_tests(&specified).unwrap();
    assert_eq!(receiver.len(), 1);
    sample.size.set_or_emit(8);
    assert_eq!(receiver.len(), 2);
    assert_eq!(sample.size(), 7);
}

#[test]
fn derived_update_checks_type() {
    let mut sample = Sample::example();
    assert_eq!(sample.update_for_tests(&Optional::new()), Err(TypeMismatch));
    assert_eq!(
        sample.update_for_tests(&Text::new().with_text("a")),
        Err(TypeMismatch)
    );
    assert_eq!(sample.title(), "title");
}

#[test]
fn derived_forward_emits_same_event() {
    let (sender, receiver) = event_queue(1);
    let ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let mut sample = Sample::example().on_changed(&ctx, Sample::set_clicks);

    let forward = Sample::forward_changed();
    forward(
        &mut sample,
        Event::new(7, &mut System::new(), WidgetId::for_tests(0)),
    )
    .unwrap();
    assert_eq!(sample.clicks, 0);

    let call = receiver.pop().unwrap();
    assert_eq!(call.target(), WidgetId::for_tests(1));
    let mut target = Sample::example();
    call.invoke(&mut target, &mut System::new());
    assert_eq!(target.clicks, 7);
    assert!(receiver.pop().is_none());
}

#[test]
fn derived_widget_builds_and_clones_as_dyn() {
    let (sender, _receiver) = event_queue(1);
    let mut ctx = BuildContext::new(WidgetId::for_tests(1), &sender);
    let mut widget: WidgetBox = Sample::example().boxed();
    assert_eq!(
        text_of(&*single_built(&widget.build(&mut ctx).unwrap()).unwrap()),
        "title 0"
    );

    let copy = widget.clone_box();
    widget.downcast_mut::<Sample>().unwrap().clicks = 2;
    assert_eq!(
        text_of(&*single_built(&widget.build(&mut ctx).unwrap()).unwrap()),
        "title 2"
    );
    assert_eq!(
        text_of(&*single_built(&copy.build(&mut ctx).unwrap()).unwrap()),
        "title 0"
    );
}

fn text_of(widget: &dyn Widget) -> &str {
    widget.downcast_ref::<Text>().unwrap().text()
}

#[test]
fn is() {
    let widget: &dyn Widget = &Text::new().with_text("a");
    assert!(widget.is::<Text>());
    assert!(!widget.is::<Image>());
    assert!(!widget.is::<Block>());
}

#[test]
fn downcast_ref() {
    let widget: &dyn Widget = &Text::new().with_text("a");
    assert_eq!(widget.downcast_ref::<Text>().unwrap().text(), "a");
    assert!(widget.downcast_ref::<Image>().is_none());
}

#[test]
fn downcast_mut() {
    let mut text = Text::new().with_text("a");
    let widget: &mut dyn Widget = &mut text;
    assert!(widget.downcast_mut::<Image>().is_none());
    let downcasted = widget.downcast_mut::<Text>().unwrap();
    downcasted
        .update_for_tests(&Text::new().with_text("b"))
        .unwrap();
    assert_eq!(text.text(), "b");
}

#[test]
fn type_mismatch() {
    let mut text = Text::new().with_text("a");
    let error = text
        .update_for_tests(&Image::new(test_pixmap()))
        .unwrap_err();
    assert_eq!(error, TypeMismatch);
    assert_eq!(error.to_string(), "widget type mismatch");
}

#[test]
fn leaf_widgets_build_nothing() {
    assert!(built_children(&Text::new().with_text("a")).is_empty());
    assert!(built_children(&Image::new(test_pixmap())).is_empty());
}

#[test]
fn box_gives_access_to_widget() {
    let mut widget = Text::new().with_text("a").boxed();
    assert!(widget.is::<Text>());
    assert_eq!(text_of(&*widget), "a");
    assert!(widget.downcast_ref::<Image>().is_none());

    // A persistent widget is mutable.
    widget
        .update_for_tests(&Text::new().with_text("b"))
        .unwrap();
    assert_eq!(text_of(&*widget), "b");
    widget
        .downcast_mut::<Text>()
        .unwrap()
        .update_for_tests(&Text::new().with_text("c"))
        .unwrap();
    assert_eq!(text_of(&*widget), "c");
}

#[test]
fn box_clone_is_independent() {
    let mut original = Text::new().with_text("a").boxed();
    let copy = original.clone();
    original
        .update_for_tests(&Text::new().with_text("b"))
        .unwrap();
    assert_eq!(text_of(&*original), "b");
    assert_eq!(text_of(&*copy), "a");
}

#[test]
fn box_debug_shows_inner_widget() {
    let text = Text::new().with_text("a");
    let expected = format!("{text:?}");
    assert_eq!(format!("{:?}", text.boxed()), expected);
    assert!(expected.starts_with("Text"));
}

#[test]
fn arc_gives_access_to_widget() {
    let widget = Text::new().with_text("a").arc();
    assert!(widget.is::<Text>());
    assert_eq!(text_of(&*widget), "a");
    assert!(widget.downcast_ref::<Image>().is_none());
}

#[test]
fn arc_clone_refers_to_same_widget() {
    let original = Text::new().with_text("a").arc();
    let copy = original.clone();
    assert!(copy.ptr_eq(&original));
    assert_eq!(text_of(&*copy), "a");

    // Equal but separately created widgets are different.
    assert!(!Text::new().with_text("a").arc().ptr_eq(&original));
}

#[test]
fn arc_debug_shows_inner_widget() {
    let text = Text::new().with_text("a");
    let expected = format!("{text:?}");
    assert_eq!(format!("{:?}", text.arc()), expected);
}

#[test]
fn persistent_widget_is_created_from_built_one() {
    let built = Text::new().with_text("a").arc();
    let mut persistent = built.clone_box();
    persistent
        .update_for_tests(&Text::new().with_text("b"))
        .unwrap();
    assert_eq!(text_of(&*persistent), "b");
    // The built widget is not affected.
    assert_eq!(text_of(&*built), "a");

    // A persistent widget is updated from a built one.
    persistent.update_for_tests(&*built).unwrap();
    assert_eq!(text_of(&*persistent), "a");
}

#[test]
fn box_converts_into_arc() {
    let built = Text::new().with_text("a").arc();
    let mut copy = built.clone_box();
    copy.common_mut().set_current(true);
    let changed = copy.into_arc();
    assert!(changed.is::<Text>());
    assert_eq!(text_of(&*changed), "a");
    assert!(changed.common().is_current());
    // The original is not affected.
    assert!(!built.common().is_current());
    assert!(!changed.ptr_eq(&built));
}

#[test]
fn common_is_enabled_and_not_current_by_default() {
    let common = WidgetCommon::default();
    assert!(common.is_enabled());
    assert!(!common.is_current());
    assert!(!Text::new().common().is_current());
    assert!(Text::new().with_current(true).common().is_current());
    assert!(
        !Text::new()
            .with_current(true)
            .with_current(false)
            .common()
            .is_current()
    );
}

#[test]
fn refs_are_attached_in_order_without_duplicates() {
    assert_eq!(Text::new().common().refs(), []);
    let (a, b) = (WidgetRef::new(), DynWidgetRef::new());
    let text = Text::new().with_ref(a).with_dyn_ref(b).with_ref(a);
    assert_eq!(text.common().refs(), [a.id(), b.id()]);

    // A built widget of an unknown type.
    let mut copy = text.arc().clone_box();
    let c = DynWidgetRef::new();
    copy.common_mut().add_ref(c);
    assert_eq!(copy.common().refs(), [a.id(), b.id(), c.id()]);
}

#[test]
fn common_update_reports_refs_modification() {
    let (a, b) = (DynWidgetRef::new(), DynWidgetRef::new());
    let with_refs = |refs: &[DynWidgetRef]| {
        let mut common = WidgetCommon::default();
        for widget_ref in refs {
            common.add_ref(*widget_ref);
        }
        common
    };
    let mut common = WidgetCommon::default();
    for (refs, expected) in [
        (vec![], UpdateFlags::empty()),
        (vec![a], UpdateFlags::refs_modified),
        (vec![a], UpdateFlags::empty()),
        (vec![b], UpdateFlags::refs_modified),
        (vec![b, a], UpdateFlags::refs_modified),
        (vec![], UpdateFlags::refs_modified),
    ] {
        assert_eq!(common.update(&with_refs(&refs)), expected, "{refs:?}");
        assert_eq!(common.refs(), with_refs(&refs).refs());
    }

    // Both kinds of changes are reported.
    let mut current = with_refs(&[a]);
    current.set_current(true);
    assert_eq!(
        common.update(&current),
        UpdateFlags::style_modified | UpdateFlags::refs_modified
    );
    assert!(common.is_current());
    assert_eq!(common.refs(), [a.id()]);
}

#[test]
fn common_update_reports_style_modification() {
    let mut common = WidgetCommon::default();
    assert_eq!(
        common.update(&WidgetCommon::default()),
        UpdateFlags::empty()
    );

    let mut current = WidgetCommon::default();
    current.set_current(true);
    assert_eq!(common.update(&current), UpdateFlags::style_modified);
    assert!(common.is_current());
    assert!(common.is_enabled());
    assert_eq!(common.update(&current), UpdateFlags::empty());

    let mut disabled = WidgetCommon::default();
    disabled.set_enabled(false);
    assert_eq!(common.update(&disabled), UpdateFlags::style_modified);
    assert!(!common.is_current());
    assert!(!common.is_enabled());
    assert_eq!(common.update(&disabled), UpdateFlags::empty());
}

#[test]
fn update_field_reports_modification() {
    let mut value = String::from("a");
    assert_eq!(
        update_field(&mut value, &String::from("a")),
        UpdateFlags::empty()
    );
    assert_eq!(
        update_field(&mut value, &String::from("b")),
        UpdateFlags::data_modified
    );
    assert_eq!(value, "b");
    assert_eq!(
        update_field(&mut value, &String::from("b")),
        UpdateFlags::empty()
    );
}

// Style.

/// A widget that can be styled.
#[derive(Debug, Clone, Widget)]
struct Styled {
    #[property(required)]
    title: Property<String>,
    #[derive_extension]
    #[debug(skip)]
    style: Style,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Styled {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(Text::new().with_text(self.title()).arc().into())
    }
}

/// A widget with a generic argument.
#[derive(Debug, Clone, Widget)]
struct Generic<T: Debug + Clone + Default + Send + Sync + 'static> {
    value: T,
    #[debug(skip)]
    common: WidgetCommon,
}

impl<T: Debug + Clone + Default + Send + Sync + 'static> Build for Generic<T> {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(Text::new()
            .with_text(format!("{:?}", self.value))
            .arc()
            .into())
    }
}

#[test]
fn tag_is_type_name_without_module_path() {
    assert_eq!(Sample::example().tag(), "Sample");
    assert_eq!(Text::new().with_text("text").tag(), "Text");
    assert_eq!(Image::new(test_pixmap()).tag(), "Image");
}

#[test]
fn tag_of_type_erased_widget() {
    let boxed: WidgetBox = Sample::example().boxed();
    assert_eq!(boxed.tag(), "Sample");
    let arc: WidgetArc = Text::new().with_text("text").arc();
    assert_eq!(arc.tag(), "Text");
    let widget: &dyn Widget = &*arc;
    assert_eq!(widget.tag(), "Text");
}

#[test]
fn tag_does_not_include_generic_arguments() {
    assert_eq!(Generic::<u32>::new().tag(), "Generic");
    assert_eq!(Generic::<Vec<String>>::new().tag(), "Generic");
    assert_eq!(Generic::<Option<Mode>>::new().boxed().tag(), "Generic");
}

#[test]
fn type_tag_takes_last_path_segment() {
    assert_eq!(type_tag("Button"), "Button");
    assert_eq!(type_tag("a::b::Button"), "Button");
    assert_eq!(type_tag("a::List<b::Item>"), "List");
    assert_eq!(type_tag("a::Map<b::Key, c::Value<d::Inner>>"), "Map");
    assert_eq!(type_tag("List<b::Item>"), "List");
}

#[test]
fn style_is_absent_by_default() {
    assert!(Sample::example().as_widget_with_style().is_none());
}

#[test]
fn derived_style_and_builders() {
    let plain = Styled::new("title");
    let properties = plain.as_widget_with_style().unwrap().as_ref();
    assert!(!properties.has_class("big"));
    assert_eq!(properties.inline(), "");

    let styled = Styled::new("title")
        .with_class("big")
        .with_class(String::from("red"))
        .with_style("width: 1px")
        .with_style(String::from("height: 2px"));
    let properties = styled.as_widget_with_style().unwrap().as_ref();
    assert!(properties.has_class("big"));
    assert!(properties.has_class("red"));
    assert_eq!(properties.inline(), "width: 1px;height: 2px");

    let boxed = styled.boxed();
    assert!(
        boxed
            .as_widget_with_style()
            .unwrap()
            .as_ref()
            .has_class("big")
    );
}

/// A generic widget with extension traits enabled by all kinds of attributes.
/// `state` contains the state that the macro doesn't know about.
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithMouseEvents)]
#[provide_extensions(WidgetWithKeyEvents)]
struct Extended<T: Debug + Clone + Default + Send + Sync + 'static> {
    value: T,
    state: (MouseEvents,),
    #[debug(skip)]
    key_events: KeyEvents,
    #[derive_extension]
    #[debug(skip)]
    style: Style,
    #[provide_extension]
    #[debug(skip)]
    accessibility: Accessibility,
    #[debug(skip)]
    common: WidgetCommon,
}

impl<T: Debug + Clone + Default + Send + Sync + 'static> AsRef<MouseEvents> for Extended<T> {
    fn as_ref(&self) -> &MouseEvents {
        &self.state.0
    }
}

impl<T: Debug + Clone + Default + Send + Sync + 'static> AsMut<MouseEvents> for Extended<T> {
    fn as_mut(&mut self) -> &mut MouseEvents {
        &mut self.state.0
    }
}

impl<T: Debug + Clone + Default + Send + Sync + 'static> AsRef<KeyEvents> for Extended<T> {
    fn as_ref(&self) -> &KeyEvents {
        &self.key_events
    }
}

impl<T: Debug + Clone + Default + Send + Sync + 'static> AsMut<KeyEvents> for Extended<T> {
    fn as_mut(&mut self) -> &mut KeyEvents {
        &mut self.key_events
    }
}

impl<T: Debug + Clone + Default + Send + Sync + 'static> WidgetWithKeyEvents for Extended<T> {
    fn is_focusable_by_default(&self) -> bool {
        false
    }
}

impl<T: Debug + Clone + Default + Send + Sync + 'static> WidgetWithAccessibility for Extended<T> {
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        Ok(None)
    }

    fn action_request(&mut self, _event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        anyhow::bail!("unsupported action")
    }
}

impl<T: Debug + Clone + Default + Send + Sync + 'static> Build for Extended<T> {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(Text::new()
            .with_text(format!("{:?}", self.value))
            .arc()
            .into())
    }
}

#[test]
fn attributes_enable_extension_traits() {
    let mut widget = Extended::<u32>::new().with_class("big").boxed();
    assert!(widget.as_widget_with_mouse_events().is_some());
    assert!(widget.as_widget_with_mouse_events_mut().is_some());
    assert!(widget.as_widget_with_key_events_mut().is_some());
    assert!(widget.as_widget_with_accessibility_mut().is_some());
    assert!(widget.as_widget_with_size_hint().is_none());
    assert!(widget.as_widget_with_draw().is_none());
    let style: &Style = widget.as_widget_with_style().unwrap().as_ref();
    assert!(style.has_class("big"));
    let accessibility: &Accessibility = widget.as_widget_with_accessibility().unwrap().as_ref();
    assert!(accessibility.is_enabled());
    // The implementation written by hand is used.
    assert!(!widget.as_widget_with_key_events().unwrap().is_focusable());

    // The state field without an attribute is updated too.
    let new = Extended::<u32>::new().with_focusable(true);
    assert_eq!(
        widget.update_for_tests(&new),
        Ok(UpdateFlags::style_modified)
    );
    assert!(widget.as_widget_with_key_events().unwrap().is_focusable());
}

/// A widget with a pseudo-class controlled by its state.
#[derive(Debug, Clone, Widget)]
struct Pressable {
    #[pseudoclass(active)]
    is_pressed: bool,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Pressable {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(Text::new().with_text("pressable").arc().into())
    }
}

#[test]
fn pseudoclasses_are_empty_by_default() {
    assert_eq!(Sample::example().pseudoclasses(), PseudoClasses::empty());
    assert_eq!(Styled::new("title").pseudoclasses(), PseudoClasses::empty());
    assert_eq!(
        Text::new().with_text("text").arc().pseudoclasses(),
        PseudoClasses::empty()
    );
}

#[test]
fn derived_pseudoclasses_follow_the_field() {
    let mut widget = Pressable::new();
    assert_eq!(widget.pseudoclasses(), PseudoClasses::empty());
    widget.is_pressed = true;
    assert_eq!(widget.pseudoclasses(), PseudoClasses::ACTIVE);
    assert_eq!(
        widget.clone().boxed().pseudoclasses(),
        PseudoClasses::ACTIVE
    );

    // The field is internal state: an update from a built widget retains it.
    assert_eq!(
        widget.update_for_tests(&Pressable::new()),
        Ok(UpdateFlags::empty())
    );
    assert_eq!(widget.pseudoclasses(), PseudoClasses::ACTIVE);
    widget.is_pressed = false;
    assert_eq!(widget.pseudoclasses(), PseudoClasses::empty());
}

// Common data.

#[test]
fn widget_is_enabled_by_default() {
    assert!(WidgetCommon::default().is_enabled());
    assert!(Sample::example().common().is_enabled());
    assert!(Text::new().with_text("text").common().is_enabled());
    assert!(Image::new(test_pixmap()).arc().common().is_enabled());
}

#[test]
fn with_enabled_sets_the_explicit_state() {
    let disabled = Styled::new("title").with_enabled(false);
    assert!(!disabled.common().is_enabled());
    assert!(disabled.with_enabled(true).common().is_enabled());

    let boxed = Text::new().with_text("text").with_enabled(false).boxed();
    assert!(!boxed.common().is_enabled());
    let arc = Sample::example().with_enabled(false).arc();
    assert!(!arc.common().is_enabled());
}

#[test]
fn common_mut_changes_a_persistent_widget() {
    let mut boxed = Styled::new("title").boxed();
    boxed.common_mut().set_enabled(false);
    assert!(!boxed.common().is_enabled());
    boxed.common_mut().set_enabled(true);
    assert!(boxed.common().is_enabled());
}

#[test]
fn derived_update_reports_change_of_common_data_as_style_modification() {
    let mut widget = Styled::new("title");
    assert_eq!(
        widget.update_for_tests(&Styled::new("title").with_enabled(false)),
        Ok(UpdateFlags::style_modified)
    );
    assert!(!widget.common().is_enabled());
    assert_eq!(
        widget.update_for_tests(&Styled::new("title").with_enabled(false)),
        Ok(UpdateFlags::empty())
    );
    assert_eq!(
        widget.update_for_tests(&Styled::new("title")),
        Ok(UpdateFlags::style_modified)
    );
    assert!(widget.common().is_enabled());
    assert_eq!(
        widget.update_for_tests(&Styled::new("other").with_enabled(false)),
        Ok(UpdateFlags::data_modified | UpdateFlags::style_modified)
    );
    assert!(!widget.common().is_enabled());
    assert_eq!(
        widget.update_for_tests(&Styled::new("title").with_enabled(false)),
        Ok(UpdateFlags::data_modified)
    );
}

#[test]
fn update_flags_are_empty_by_default() {
    assert_eq!(UpdateFlags::default(), UpdateFlags::empty());
}

#[test]
fn common_data_update_reports_modification() {
    let mut common = WidgetCommon::default();
    let mut disabled = WidgetCommon::default();
    disabled.set_enabled(false);
    assert_eq!(
        common.update(&WidgetCommon::default()),
        UpdateFlags::empty()
    );
    assert_eq!(common.update(&disabled), UpdateFlags::style_modified);
    assert!(!common.is_enabled());
    assert_eq!(common.update(&disabled), UpdateFlags::empty());
    assert_eq!(
        common.update(&WidgetCommon::default()),
        UpdateFlags::style_modified
    );
    assert!(common.is_enabled());
}

#[test]
fn common_data_is_not_shown_in_debug() {
    let mut common = WidgetCommon::default();
    assert_eq!(format!("{common:?}"), "WidgetCommon");
    common.set_enabled(false);
    assert_eq!(format!("{common:?}"), "WidgetCommon");
    assert_eq!(format!("{common:#?}"), "WidgetCommon");
}

#[test]
fn derived_update_reports_change_of_style_as_style_modification() {
    let mut widget = Styled::new("title").with_class("old");

    let new = Styled::new("title")
        .with_class("new")
        .with_style("width: 1px");
    assert_eq!(
        widget.update_for_tests(&new),
        Ok(UpdateFlags::style_modified)
    );
    let properties = widget.as_widget_with_style().unwrap().as_ref();
    assert!(!properties.has_class("old"));
    assert!(properties.has_class("new"));
    assert_eq!(properties.inline(), "width: 1px");
    assert_eq!(widget.update_for_tests(&new), Ok(UpdateFlags::empty()));

    // Only the inline style changes.
    let new = Styled::new("title")
        .with_class("new")
        .with_style("width: 2px");
    assert_eq!(
        widget.update_for_tests(&new),
        Ok(UpdateFlags::style_modified)
    );

    assert_eq!(
        widget.update_for_tests(&Styled::new("other")),
        Ok(UpdateFlags::data_modified | UpdateFlags::style_modified)
    );
    assert!(
        !widget
            .as_widget_with_style()
            .unwrap()
            .as_ref()
            .has_class("new")
    );
    assert_eq!(
        widget.update_for_tests(&Styled::new("title")),
        Ok(UpdateFlags::data_modified)
    );
}

#[test]
fn style_is_not_shown_in_debug() {
    let widget = Styled::new("title")
        .with_class("big")
        .with_style("width: 1px");
    assert_eq!(
        format!("{widget:?}"),
        r#"Styled { title: Specified("title"), .. }"#
    );
}

#[test]
fn widget_has_no_sorting_key_by_default() {
    assert_eq!(WidgetCommon::default().sorting_key(), None);
    assert_eq!(Block::new().common().sorting_key(), None);
}

#[test]
fn with_sorting_key_sets_the_sorting_key() {
    let widget = Block::new().with_sorting_key("b");
    assert_eq!(widget.common().sorting_key(), Some(&Key::from("b")));
    let widget = widget.with_sorting_key((1, 2));
    assert_eq!(widget.common().sorting_key(), Some(&Key::from((1, 2))));
    // A copy has the same sorting key.
    let mut copy = widget.arc().clone_box();
    assert_eq!(copy.common().sorting_key(), Some(&Key::from((1, 2))));
    copy.common_mut().set_sorting_key(None);
    assert_eq!(copy.common().sorting_key(), None);
}

#[test]
fn common_update_reports_change_of_sorting_key_as_data_modification() {
    let mut common = WidgetCommon::default();
    let mut new = WidgetCommon::default();
    new.set_sorting_key(Some(Key::from(1)));
    assert_eq!(common.update(&new), UpdateFlags::data_modified);
    assert_eq!(common.sorting_key(), Some(&Key::from(1)));
    assert_eq!(common.update(&new), UpdateFlags::empty());
    assert_eq!(
        common.update(&WidgetCommon::default()),
        UpdateFlags::data_modified
    );
    assert_eq!(common.sorting_key(), None);

    let mut widget = Block::new().boxed();
    assert_eq!(
        widget.update_for_tests(&Block::new().with_sorting_key(1)),
        Ok(UpdateFlags::data_modified)
    );
    assert_eq!(widget.common().sorting_key(), Some(&Key::from(1)));
}

#[test]
fn widget_has_no_key_by_default() {
    assert_eq!(WidgetCommon::default().key(), None);
    assert_eq!(Block::new().common().key(), None);
}

#[test]
fn with_key_sets_the_key() {
    let widget = Block::new().with_key("b");
    assert_eq!(widget.common().key(), Some(&Key::from("b")));
    let widget = widget.with_key((1, 2));
    assert_eq!(widget.common().key(), Some(&Key::from((1, 2))));
    // The sorting key is another thing.
    assert_eq!(widget.common().sorting_key(), None);
    // A copy has the same key.
    let mut copy = widget.arc().clone_box();
    assert_eq!(copy.common().key(), Some(&Key::from((1, 2))));
    copy.common_mut().set_key(None);
    assert_eq!(copy.common().key(), None);
}

#[test]
fn common_update_keeps_the_key() {
    let mut common = WidgetCommon::default();
    common.set_key(Some(Key::from("a")));
    let mut new = WidgetCommon::default();
    new.set_key(Some(Key::from("b")));
    assert_eq!(common.update(&new), UpdateFlags::empty());
    assert_eq!(common.key(), Some(&Key::from("a")));
    assert_eq!(
        common.update(&WidgetCommon::default()),
        UpdateFlags::empty()
    );
    assert_eq!(common.key(), Some(&Key::from("a")));

    let mut widget = Block::new().with_key("a").boxed();
    assert_eq!(
        widget.update_for_tests(&Block::new().with_key("b")),
        Ok(UpdateFlags::empty())
    );
    assert_eq!(widget.common().key(), Some(&Key::from("a")));
}
