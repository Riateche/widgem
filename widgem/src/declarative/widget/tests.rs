use {
    super::*,
    crate::declarative::{
        event::{Event, EventEmitter, event_queue},
        property::Property,
        tree::WidgetId,
        widgets::{Image, Line, Text},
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
}

impl Sample {
    fn example() -> Self {
        Self::new("title", 1, Mode::Normal, vec!["a".into()])
    }

    fn set_clicks(&mut self, event: Event<u32>) -> anyhow::Result<()> {
        self.clicks = event.into_data();
        Ok(())
    }
}

impl Render for Sample {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        Ok(Text::new(format!("{} {}", self.title, self.clicks)).arc())
    }
}

/// A widget without required properties.
#[derive(Debug, Clone, Widget)]
struct Optional {
    #[property(default = true)]
    visible: Property<bool>,
}

impl Render for Optional {
    fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
        Ok(Text::new("optional").arc())
    }
}

/// An atomic widget with derived `Widget` and `Render`.
#[derive(Debug, Clone, Widget, Render)]
#[flags(atomic)]
struct Leaf {
    #[required]
    size: u32,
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
    #[derive(Debug, Clone)]
    struct Manual;

    impl Render for Manual {
        fn render(&self, _ctx: &mut RenderContext<'_>) -> anyhow::Result<WidgetArc> {
            Ok(Text::new("manual").arc())
        }
    }

    impl Widget for Manual {
        fn update(&mut self, new: &dyn Widget) -> Result<bool, TypeMismatch> {
            new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
            Ok(false)
        }

        fn clone_box(&self) -> WidgetBox {
            self.clone().boxed()
        }
    }

    assert_eq!(Manual.flags(), WidgetFlags::empty());
    assert_eq!(Text::new("a").flags(), WidgetFlags::atomic);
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
    assert_eq!(sample.update(&Sample::example()), Ok(false));

    let new = Sample::new("new", 2, Mode::Compact, Vec::new());
    assert_eq!(sample.update(&new), Ok(true));
    assert_eq!(sample.title(), "new");
    assert_eq!(sample.count(), 2);
    assert_eq!(sample.mode(), Mode::Compact);
    assert!(sample.tags().is_empty());
    assert_eq!(sample.update(&new), Ok(false));
}

#[test]
fn derived_update_reconciles_optional_properties() {
    let mut sample = Sample::example();
    assert_eq!(sample.update(&Sample::example().with_size(7)), Ok(true));
    assert_eq!(sample.size(), 7);
    assert_eq!(sample.update(&Sample::example().with_size(7)), Ok(false));

    // A property that is no longer specified is reset to its default value.
    assert_eq!(sample.update(&Sample::example()), Ok(true));
    assert_eq!(sample.size(), 5);

    // An unspecified property keeps the value set by the widget itself.
    assert!(sample.size.set_if_unspecified(9));
    assert_eq!(sample.update(&Sample::example()), Ok(false));
    assert_eq!(sample.size(), 9);

    // All properties are updated, not only the first modified one.
    let new = Sample::example().with_icon("icon.png").with_note("note");
    assert_eq!(sample.update(&new), Ok(true));
    assert_eq!(sample.icon(), Some("icon.png"));
    assert_eq!(sample.note(), "note");
}

#[test]
fn derived_update_retains_hidden_state() {
    let mut sample = Sample::example();
    sample.clicks = 3;
    let mut new = Sample::example();
    new.clicks = 10;
    assert_eq!(sample.update(&new), Ok(false));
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
    assert_eq!(sample.update(&new), Ok(false));
    assert_eq!(sample.changed.receiver_count(), 1);
    assert_eq!(sample.update(&Sample::example()), Ok(false));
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
    forward(&mut sample, Event::new(7)).unwrap();
    assert_eq!(sample.clicks, 0);

    let call = receiver.pop().unwrap();
    assert_eq!(call.target(), WidgetId::for_tests(1));
    let mut target = Sample::example();
    call.invoke(&mut target);
    assert_eq!(target.clicks, 7);
    assert!(receiver.pop().is_none());
}

#[test]
fn derived_widget_renders_and_clones_as_dyn() {
    let (sender, _receiver) = event_queue(1);
    let mut ctx = RenderContext::new(WidgetId::for_tests(1), &sender);
    let mut widget: WidgetBox = Sample::example().boxed();
    assert!(!widget.flags().contains(WidgetFlags::atomic));
    assert_eq!(text_of(&*widget.render(&mut ctx).unwrap()), "title 0");

    let copy = widget.clone_box();
    widget.downcast_mut::<Sample>().unwrap().clicks = 2;
    assert_eq!(text_of(&*widget.render(&mut ctx).unwrap()), "title 2");
    assert_eq!(text_of(&*copy.render(&mut ctx).unwrap()), "title 0");
}

fn text_of(widget: &dyn Widget) -> &str {
    widget.downcast_ref::<Text>().unwrap().text()
}

#[test]
fn is() {
    let widget: &dyn Widget = &Text::new("a");
    assert!(widget.is::<Text>());
    assert!(!widget.is::<Image>());
    assert!(!widget.is::<Line>());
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
    let error = text.update(&Image::new("a.png")).unwrap_err();
    assert_eq!(error, TypeMismatch);
    assert_eq!(error.to_string(), "widget type mismatch");
}

#[test]
fn leaf_widgets_have_no_children() {
    assert!(Text::new("a").children().is_none());
    assert!(Image::new("a.png").children().is_none());
    assert!(Line::new().children().is_none());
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
    assert!(!update_field(&mut value, &String::from("a")));
    assert!(update_field(&mut value, &String::from("b")));
    assert_eq!(value, "b");
    assert!(!update_field(&mut value, &String::from("b")));
}
