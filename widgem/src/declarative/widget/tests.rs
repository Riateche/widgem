use {
    super::*,
    crate::declarative::{
        event::{Event, EventEmitter, event_queue},
        property::Property,
        style::{PseudoClasses, Style},
        system::System,
        test_widgets::{single_rendered, test_pixmap},
        tree::WidgetId,
        widgets::{Image, Layout, Text},
    },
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
    #[required]
    title: String,
    #[required]
    count: u32,
    #[required(copy)]
    mode: Mode,
    #[required]
    tags: Vec<String>,
    icon: Property<Option<String>>,
    #[property(default = 5)]
    size: Property<u32>,
    limit: Property<Option<u32>>,
    #[property(copy)]
    alt_mode: Property<Mode>,
    note: Property<String>,
    changed: EventEmitter<u32>,
    #[hidden]
    clicks: u32,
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

impl Render for Sample {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        Ok(Text::new(format!("{} {}", self.title, self.clicks))
            .arc()
            .into())
    }
}

/// A widget without required properties.
#[derive(Debug, Clone, Widget)]
struct Optional {
    #[property(default = true)]
    visible: Property<bool>,
    common: WidgetCommon,
}

impl Render for Optional {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        Ok(Text::new("optional").arc().into())
    }
}

/// An atomic widget with derived `Widget` and `Render`.
#[derive(Debug, Clone, Widget, Render)]
#[flags(atomic)]
struct Leaf {
    #[required]
    size: u32,
    common: WidgetCommon,
}

#[test]
fn derived_flags() {
    assert_eq!(Sample::example().flags(), WidgetFlags::empty());
    assert_eq!(Optional::new().flags(), WidgetFlags::empty());
    assert_eq!(Leaf::new(1).flags(), WidgetFlags::atomic);
    let widget: WidgetBox = Leaf::new(1).boxed();
    assert!(widget.flags().contains(WidgetFlags::atomic));
}

#[test]
fn derived_render_of_atomic_widget_fails() {
    let (sender, _receiver) = event_queue(1);
    let mut ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let error = Leaf::new(1).render(&mut ctx).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Leaf is an atomic widget and cannot be rendered"
    );
}

#[test]
fn flags_are_empty_by_default() {
    /// A widget with a hand-written `Widget` that does not override `flags`.
    #[derive(Debug, Clone, Default)]
    struct Manual {
        common: WidgetCommon,
    }

    impl Render for Manual {
        fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
            Ok(Text::new("manual").arc().into())
        }
    }

    impl Widget for Manual {
        fn update(&mut self, new: &dyn Widget) -> Result<UpdateFlags, TypeMismatch> {
            new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
            Ok(UpdateFlags::empty())
        }

        fn clone_box(&self) -> WidgetBox {
            self.clone().boxed()
        }

        fn common(&self) -> &WidgetCommon {
            &self.common
        }

        fn common_mut(&mut self) -> &mut WidgetCommon {
            &mut self.common
        }
    }

    assert_eq!(Manual::default().flags(), WidgetFlags::empty());
    assert_eq!(Text::new("a").flags(), WidgetFlags::atomic);
}

#[test]
fn widget_has_no_size_hint_by_default() {
    assert!(Layout::new().as_widget_with_size_hint().is_none());
    assert!(Text::new("a").as_widget_with_size_hint().is_some());
    // `#[extensions(WidgetWithSizeHint)]`
    assert!(
        Image::new(test_pixmap())
            .as_widget_with_size_hint()
            .is_some()
    );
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
    assert!(optional.visible());
    assert!(!optional.visible.is_specified());
    assert!(!optional.with_visible(false).visible());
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
    assert_eq!(sample.update(&Sample::example()), Ok(UpdateFlags::empty()));

    let new = Sample::new("new", 2, Mode::Compact, Vec::new());
    assert_eq!(sample.update(&new), Ok(UpdateFlags::data_modified));
    assert_eq!(sample.title(), "new");
    assert_eq!(sample.count(), 2);
    assert_eq!(sample.mode(), Mode::Compact);
    assert!(sample.tags().is_empty());
    assert_eq!(sample.update(&new), Ok(UpdateFlags::empty()));
}

#[test]
fn derived_update_reconciles_optional_properties() {
    let mut sample = Sample::example();
    assert_eq!(
        sample.update(&Sample::example().with_size(7)),
        Ok(UpdateFlags::data_modified)
    );
    assert_eq!(sample.size(), 7);
    assert_eq!(
        sample.update(&Sample::example().with_size(7)),
        Ok(UpdateFlags::empty())
    );

    // A property that is no longer specified is reset to its default value.
    assert_eq!(
        sample.update(&Sample::example()),
        Ok(UpdateFlags::data_modified)
    );
    assert_eq!(sample.size(), 5);

    // An unspecified property keeps the value set by the widget itself.
    assert!(sample.size.set_if_unspecified(9));
    assert_eq!(sample.update(&Sample::example()), Ok(UpdateFlags::empty()));
    assert_eq!(sample.size(), 9);

    // All properties are updated, not only the first modified one.
    let new = Sample::example().with_icon("icon.png").with_note("note");
    assert_eq!(sample.update(&new), Ok(UpdateFlags::data_modified));
    assert_eq!(sample.icon(), Some("icon.png"));
    assert_eq!(sample.note(), "note");
}

#[test]
fn derived_update_retains_hidden_state() {
    let mut sample = Sample::example();
    sample.clicks = 3;
    let mut new = Sample::example();
    new.clicks = 10;
    assert_eq!(sample.update(&new), Ok(UpdateFlags::empty()));
    assert_eq!(sample.clicks, 3);
}

#[test]
fn derived_update_replaces_event_handlers() {
    let (sender, _receiver) = event_queue(1);
    let ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let mut sample = Sample::example();
    let new = Sample::example().on_changed(&ctx, Sample::set_clicks);
    assert_eq!(new.changed.receiver_count(), 1);

    // Handlers do not count as a modification.
    assert_eq!(sample.update(&new), Ok(UpdateFlags::empty()));
    assert_eq!(sample.changed.receiver_count(), 1);
    assert_eq!(sample.update(&Sample::example()), Ok(UpdateFlags::empty()));
    assert_eq!(sample.changed.receiver_count(), 0);
}

#[test]
fn derived_update_checks_type() {
    let mut sample = Sample::example();
    assert_eq!(sample.update(&Optional::new()), Err(TypeMismatch));
    assert_eq!(sample.update(&Text::new("a")), Err(TypeMismatch));
    assert_eq!(sample.title(), "title");
}

#[test]
fn derived_forward_emits_same_event() {
    let (sender, receiver) = event_queue(1);
    let ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let mut sample = Sample::example().on_changed(&ctx, Sample::set_clicks);

    let forward = Sample::forward_changed();
    forward(&mut sample, Event::new(7, &mut System::new())).unwrap();
    assert_eq!(sample.clicks, 0);

    let call = receiver.pop().unwrap();
    assert_eq!(call.target(), WidgetId::for_tests(1));
    let mut target = Sample::example();
    call.invoke(&mut target, &mut System::new());
    assert_eq!(target.clicks, 7);
    assert!(receiver.pop().is_none());
}

#[test]
fn derived_widget_renders_and_clones_as_dyn() {
    let (sender, _receiver) = event_queue(1);
    let mut ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let mut widget: WidgetBox = Sample::example().boxed();
    assert!(!widget.flags().contains(WidgetFlags::atomic));
    assert_eq!(
        text_of(&*single_rendered(&widget.render(&mut ctx).unwrap()).unwrap()),
        "title 0"
    );

    let copy = widget.clone_box();
    widget.downcast_mut::<Sample>().unwrap().clicks = 2;
    assert_eq!(
        text_of(&*single_rendered(&widget.render(&mut ctx).unwrap()).unwrap()),
        "title 2"
    );
    assert_eq!(
        text_of(&*single_rendered(&copy.render(&mut ctx).unwrap()).unwrap()),
        "title 0"
    );
}

fn text_of(widget: &dyn Widget) -> &str {
    widget.downcast_ref::<Text>().unwrap().text()
}

#[test]
fn is() {
    let widget: &dyn Widget = &Text::new("a");
    assert!(widget.is::<Text>());
    assert!(!widget.is::<Image>());
    assert!(!widget.is::<Layout>());
}

#[test]
fn downcast_ref() {
    let widget: &dyn Widget = &Text::new("a");
    assert_eq!(widget.downcast_ref::<Text>().unwrap().text(), "a");
    assert!(widget.downcast_ref::<Image>().is_none());
}

#[test]
fn downcast_mut() {
    let mut text = Text::new("a");
    let widget: &mut dyn Widget = &mut text;
    assert!(widget.downcast_mut::<Image>().is_none());
    let downcasted = widget.downcast_mut::<Text>().unwrap();
    downcasted.update(&Text::new("b")).unwrap();
    assert_eq!(text.text(), "b");
}

#[test]
fn type_mismatch() {
    let mut text = Text::new("a");
    let error = text.update(&Image::new(test_pixmap())).unwrap_err();
    assert_eq!(error, TypeMismatch);
    assert_eq!(error.to_string(), "widget type mismatch");
}

#[test]
fn leaf_widgets_have_no_children() {
    assert!(Text::new("a").children().is_none());
    assert!(Image::new(test_pixmap()).children().is_none());
}

#[test]
fn box_gives_access_to_widget() {
    let mut widget = Text::new("a").boxed();
    assert!(widget.is::<Text>());
    assert!(widget.flags().contains(WidgetFlags::atomic));
    assert_eq!(text_of(&*widget), "a");
    assert!(widget.downcast_ref::<Image>().is_none());

    // A persistent widget is mutable.
    widget.update(&Text::new("b")).unwrap();
    assert_eq!(text_of(&*widget), "b");
    widget
        .downcast_mut::<Text>()
        .unwrap()
        .update(&Text::new("c"))
        .unwrap();
    assert_eq!(text_of(&*widget), "c");
}

#[test]
fn box_clone_is_independent() {
    let mut original = Text::new("a").boxed();
    let copy = original.clone();
    original.update(&Text::new("b")).unwrap();
    assert_eq!(text_of(&*original), "b");
    assert_eq!(text_of(&*copy), "a");
}

#[test]
fn box_debug_shows_inner_widget() {
    let text = Text::new("a");
    let expected = format!("{text:?}");
    assert_eq!(format!("{:?}", text.boxed()), expected);
    assert!(expected.starts_with("Text"));
}

#[test]
fn arc_gives_access_to_widget() {
    let widget = Text::new("a").arc();
    assert!(widget.is::<Text>());
    assert!(widget.flags().contains(WidgetFlags::atomic));
    assert_eq!(text_of(&*widget), "a");
    assert!(widget.downcast_ref::<Image>().is_none());
}

#[test]
fn arc_clone_refers_to_same_widget() {
    let original = Text::new("a").arc();
    let copy = original.clone();
    assert!(copy.ptr_eq(&original));
    assert_eq!(text_of(&*copy), "a");

    // Equal but separately created widgets are different.
    assert!(!Text::new("a").arc().ptr_eq(&original));
}

#[test]
fn arc_debug_shows_inner_widget() {
    let text = Text::new("a");
    let expected = format!("{text:?}");
    assert_eq!(format!("{:?}", text.arc()), expected);
}

#[test]
fn persistent_widget_is_created_from_rendered_one() {
    let rendered = Text::new("a").arc();
    let mut persistent = rendered.clone_box();
    persistent.update(&Text::new("b")).unwrap();
    assert_eq!(text_of(&*persistent), "b");
    // The rendered widget is not affected.
    assert_eq!(text_of(&*rendered), "a");

    // A persistent widget is updated from a rendered one.
    persistent.update(&*rendered).unwrap();
    assert_eq!(text_of(&*persistent), "a");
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
    #[required]
    title: String,
    style: Style,
    common: WidgetCommon,
}

impl Render for Styled {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        Ok(Text::new(&self.title).arc().into())
    }
}

/// A widget with a generic argument.
#[derive(Debug, Clone, Widget)]
struct Generic<T: Debug + Clone + Default + Send + Sync + 'static> {
    #[hidden]
    value: T,
    common: WidgetCommon,
}

impl<T: Debug + Clone + Default + Send + Sync + 'static> Render for Generic<T> {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        Ok(Text::new(format!("{:?}", self.value)).arc().into())
    }
}

#[test]
fn tag_is_type_name_without_module_path() {
    assert_eq!(Sample::example().tag(), "Sample");
    assert_eq!(Text::new("text").tag(), "Text");
    assert_eq!(Image::new(test_pixmap()).tag(), "Image");
}

#[test]
fn tag_of_type_erased_widget() {
    let boxed: WidgetBox = Sample::example().boxed();
    assert_eq!(boxed.tag(), "Sample");
    let arc: WidgetArc = Text::new("text").arc();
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
    let properties = plain.as_widget_with_style().unwrap().style();
    assert!(!properties.has_class("big"));
    assert_eq!(properties.inline(), "");

    let styled = Styled::new("title")
        .with_class("big")
        .with_class(String::from("red"))
        .with_style("width: 1px")
        .with_style(String::from("height: 2px"));
    let properties = styled.as_widget_with_style().unwrap().style();
    assert!(properties.has_class("big"));
    assert!(properties.has_class("red"));
    assert_eq!(properties.inline(), "width: 1px;height: 2px");

    let boxed = styled.boxed();
    assert!(
        boxed
            .as_widget_with_style()
            .unwrap()
            .style()
            .has_class("big")
    );
}

/// A widget with a pseudo-class controlled by its state.
#[derive(Debug, Clone, Widget)]
struct Pressable {
    #[hidden]
    #[pseudoclass(active)]
    is_pressed: bool,
    common: WidgetCommon,
}

impl Render for Pressable {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        Ok(Text::new("pressable").arc().into())
    }
}

#[test]
fn pseudoclasses_are_empty_by_default() {
    assert_eq!(Sample::example().pseudoclasses(), PseudoClasses::empty());
    assert_eq!(Styled::new("title").pseudoclasses(), PseudoClasses::empty());
    assert_eq!(
        Text::new("text").arc().pseudoclasses(),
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

    // The field is internal state: an update from a rendered widget retains it.
    assert_eq!(widget.update(&Pressable::new()), Ok(UpdateFlags::empty()));
    assert_eq!(widget.pseudoclasses(), PseudoClasses::ACTIVE);
    widget.is_pressed = false;
    assert_eq!(widget.pseudoclasses(), PseudoClasses::empty());
}

// Common data.

#[test]
fn widget_is_enabled_by_default() {
    assert!(WidgetCommon::default().is_enabled());
    assert!(Sample::example().common().is_enabled());
    assert!(Text::new("text").common().is_enabled());
    assert!(Image::new(test_pixmap()).arc().common().is_enabled());
}

#[test]
fn with_enabled_sets_the_explicit_state() {
    let disabled = Styled::new("title").with_enabled(false);
    assert!(!disabled.common().is_enabled());
    assert!(disabled.with_enabled(true).common().is_enabled());

    let boxed = Text::new("text").with_enabled(false).boxed();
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
        widget.update(&Styled::new("title").with_enabled(false)),
        Ok(UpdateFlags::style_modified)
    );
    assert!(!widget.common().is_enabled());
    assert_eq!(
        widget.update(&Styled::new("title").with_enabled(false)),
        Ok(UpdateFlags::empty())
    );
    assert_eq!(
        widget.update(&Styled::new("title")),
        Ok(UpdateFlags::style_modified)
    );
    assert!(widget.common().is_enabled());
    assert_eq!(
        widget.update(&Styled::new("other").with_enabled(false)),
        Ok(UpdateFlags::data_modified | UpdateFlags::style_modified)
    );
    assert!(!widget.common().is_enabled());
    assert_eq!(
        widget.update(&Styled::new("title").with_enabled(false)),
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
    assert_eq!(widget.update(&new), Ok(UpdateFlags::style_modified));
    let properties = widget.as_widget_with_style().unwrap().style();
    assert!(!properties.has_class("old"));
    assert!(properties.has_class("new"));
    assert_eq!(properties.inline(), "width: 1px");
    assert_eq!(widget.update(&new), Ok(UpdateFlags::empty()));

    // Only the inline style changes.
    let new = Styled::new("title")
        .with_class("new")
        .with_style("width: 2px");
    assert_eq!(widget.update(&new), Ok(UpdateFlags::style_modified));

    assert_eq!(widget.update(&Styled::new("other")), Ok(UpdateFlags::all()));
    assert!(
        !widget
            .as_widget_with_style()
            .unwrap()
            .style()
            .has_class("new")
    );
    assert_eq!(
        widget.update(&Styled::new("title")),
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
        r#"Styled { title: "title", style: Style, common: WidgetCommon }"#
    );
}
