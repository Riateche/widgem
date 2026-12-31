use {
    super::*,
    crate::{
        style::values::EmSuffix,
        test_widgets::test_pixmap,
        types::LpxSuffix,
        widgets::{Block, Button, Image, Text, TextInput, Window},
    },
    tracing_test::traced_test,
};

#[test]
fn default_is_empty() {
    let properties = Style::default();
    assert!(!properties.has_class("a"));
    assert_eq!(properties.inline(), "");
}

#[test]
fn classes() {
    let mut properties = Style::default();
    properties.add_class("primary");
    properties.add_class(String::from("large"));
    properties.add_class("primary");
    assert!(properties.has_class("primary"));
    assert!(properties.has_class("large"));
    assert!(!properties.has_class("small"));
    assert!(!properties.has_class("Primary"));
    assert_eq!(properties.classes.len(), 2);
}

#[test]
fn changed_classes() {
    let with_classes = |classes: &[&'static str]| {
        let mut properties = Style::default();
        for class in classes {
            properties.add_class(*class);
        }
        properties
    };
    let changed = |first: &[&'static str], second: &[&'static str]| -> Vec<String> {
        let first = with_classes(first);
        let second = with_classes(second);
        first.changed_classes(&second).map(str::to_string).collect()
    };
    assert_eq!(changed(&[], &[]), [] as [&str; 0]);
    assert_eq!(changed(&["a", "b"], &["b", "a"]), [] as [&str; 0]);
    assert_eq!(changed(&["a", "b"], &["b"]), ["a"]);
    assert_eq!(changed(&["b"], &["a", "b"]), ["a"]);
    assert_eq!(changed(&["a", "b"], &["b", "c", "d"]), ["a", "c", "d"]);
}

#[test]
fn same_inline() {
    let mut first = Style::default();
    let mut second = Style::default();
    assert!(first.has_same_inline(&second));
    first.add_style("width: 1px");
    assert!(!first.has_same_inline(&second));
    second.add_style("width: 1px");
    second.add_class("a");
    assert!(first.has_same_inline(&second));
}

#[test]
fn inline_styles_are_joined() {
    let mut properties = Style::default();
    properties.add_style("width: 1px");
    assert_eq!(properties.inline(), "width: 1px");
    properties.add_style("height: 2px; width: 3px;");
    assert_eq!(properties.inline(), "width: 1px;height: 2px; width: 3px;");
}

#[test]
fn update_replaces_classes_and_inline_style() {
    let mut properties = Style::default();
    properties.add_class("old");
    properties.add_style("width: 1px");

    let mut new = Style::default();
    new.add_class("new");
    new.add_style("height: 2px");
    assert_eq!(properties.update(&new), UpdateFlags::style_modified);
    assert!(!properties.has_class("old"));
    assert!(properties.has_class("new"));
    assert_eq!(properties.inline(), "height: 2px");

    assert_eq!(properties.update(&new), UpdateFlags::empty());
    assert!(properties.has_class("new"));

    assert_eq!(
        properties.update(&Style::default()),
        UpdateFlags::style_modified
    );
    assert!(!properties.has_class("new"));
    assert_eq!(properties.inline(), "");
    assert_eq!(properties.update(&Style::default()), UpdateFlags::empty());
}

#[test]
fn update_reports_change_of_each_part() {
    let mut properties = Style::default();
    let mut new = Style::default();
    new.add_class("a");
    assert_eq!(properties.update(&new), UpdateFlags::style_modified);
    new.add_style("width: 1px");
    assert_eq!(properties.update(&new), UpdateFlags::style_modified);
    assert_eq!(properties.update(&new), UpdateFlags::empty());
    new.add_class("b");
    assert_eq!(properties.update(&new), UpdateFlags::style_modified);
    assert_eq!(properties.update(&new), UpdateFlags::empty());
}

#[test]
fn debug_does_not_show_content() {
    let mut properties = Style::default();
    properties.add_class("secret");
    properties.add_style("width: 1px");
    assert_eq!(format!("{properties:?}"), "Style");
    assert_eq!(format!("{properties:#?}"), "Style");
    assert_eq!(format!("{:?}", Style::default()), "Style");
}

fn px(value: f32) -> Value {
    Value::Length(Length::Px(value.lpx()))
}

/// Individually set properties as pairs, in the order of increasing priority.
fn declarations(widget: &impl WidgetWithStyle) -> Vec<(Property, Value)> {
    let declarations = widget.as_ref().declarations().iter();
    declarations
        .map(|declaration| {
            assert!(!declaration.important);
            (declaration.property, declaration.value.clone())
        })
        .collect()
}

fn red() -> Color {
    Color::from_rgba8(255, 0, 0, 255)
}

#[test]
fn set_property_replaces_previous_value() {
    let mut properties = Style::default();
    assert!(properties.declarations().is_empty());
    properties.set_property(Property::Width, px(1.0));
    properties.set_property(Property::Height, px(2.0));
    properties.set_property(Property::Width, px(3.0));
    let declarations: Vec<_> = properties
        .declarations()
        .iter()
        .map(|declaration| (declaration.property, declaration.value.clone()))
        .collect();
    // The property that was set last has the highest priority.
    assert_eq!(
        declarations,
        [(Property::Height, px(2.0)), (Property::Width, px(3.0))]
    );
    assert_eq!(properties.inline(), "");
}

#[test]
fn same_inline_compares_set_properties() {
    let mut first = Style::default();
    let mut second = Style::default();
    first.set_property(Property::Width, px(1.0));
    assert!(!first.has_same_inline(&second));
    second.set_property(Property::Width, px(2.0));
    assert!(!first.has_same_inline(&second));
    second.set_property(Property::Width, px(1.0));
    assert!(first.has_same_inline(&second));
}

#[test]
fn update_replaces_set_properties() {
    let mut properties = Style::default();
    properties.set_property(Property::Width, px(1.0));

    let mut new = Style::default();
    new.set_property(Property::Height, px(2.0));
    assert_eq!(properties.update(&new), UpdateFlags::style_modified);
    assert_eq!(properties.declarations(), new.declarations());
    assert_eq!(properties.update(&new), UpdateFlags::empty());

    new.set_property(Property::Height, px(3.0));
    assert_eq!(properties.update(&new), UpdateFlags::style_modified);
    assert_eq!(properties.update(&new), UpdateFlags::empty());

    assert_eq!(
        properties.update(&Style::default()),
        UpdateFlags::style_modified
    );
    assert!(properties.declarations().is_empty());
}

#[test]
fn inherited_property_methods() {
    let button = Button::new("ok")
        .with_color(red())
        .with_font_size(14.lpx())
        .with_line_height(LineHeight::Number(1.5))
        .with_visible(false)
        .with_zoom(2.0);
    assert_eq!(
        declarations(&button),
        [
            (Property::Color, Value::Color(red())),
            (Property::FontSize, px(14.0)),
            (
                Property::LineHeight,
                Value::LineHeight(LineHeight::Number(1.5))
            ),
            (Property::Display, Value::DisplayNone),
            (Property::Zoom, Value::Number(2.0)),
        ]
    );
}

#[test]
fn visible_resets_display() {
    let text = Text::new()
        .with_text("a")
        .with_visible(false)
        .with_visible(true);
    assert_eq!(declarations(&text), [(Property::Display, Value::Unset)]);
}

#[test]
#[traced_test]
fn invalid_zoom_is_ignored() {
    let text = Text::new()
        .with_text("a")
        .with_zoom(2.0)
        .with_zoom(0.0)
        .with_zoom(-1.0);
    assert_eq!(declarations(&text), [(Property::Zoom, Value::Number(2.0))]);
    assert!(logs_contain("ignored zoom 0: zoom must be positive"));
    assert!(logs_contain("ignored zoom -1: zoom must be positive"));
}

#[test]
fn item_property_methods() {
    let text = Text::new()
        .with_text("a")
        .with_width(10.lpx())
        .with_height(2.em())
        .with_size_policy_x(SizePolicy::Expanding)
        .with_size_policy_y(SizePolicy::Fixed)
        .with_align_self(Alignment::End)
        .with_position(Position::Absolute)
        .with_left(3.5.lpx())
        .with_top((-4).lpx());
    assert_eq!(
        declarations(&text),
        [
            (Property::Width, px(10.0)),
            (Property::Height, Value::Length(Length::Em(2.0.em()))),
            (
                Property::SizePolicyX,
                Value::SizePolicy(SizePolicy::Expanding)
            ),
            (Property::SizePolicyY, Value::SizePolicy(SizePolicy::Fixed)),
            (Property::AlignSelf, Value::Alignment(Alignment::End)),
            (Property::Position, Value::Position(Position::Absolute)),
            (Property::Left, px(3.5)),
            (Property::Top, px(-4.0)),
        ]
    );
    // The methods are also available for other widgets that are layout items.
    assert_eq!(
        declarations(&Image::new(test_pixmap()).with_width(1.lpx())),
        [(Property::Width, px(1.0))]
    );
    assert_eq!(
        declarations(&Block::new().with_width(1.lpx())),
        [(Property::Width, px(1.0))]
    );
}

#[test]
fn containers_and_windows_have_layout_methods() {
    assert_eq!(
        declarations(
            &Button::new("a")
                .with_width(1.lpx())
                .with_row_gap(2.lpx())
                .with_background(red())
        ),
        [
            (Property::Width, px(1.0)),
            (Property::RowGap, px(2.0)),
            (Property::Background, Value::Background(red().into())),
        ]
    );
    assert_eq!(
        declarations(
            &TextInput::new()
                .with_height(1.lpx())
                .with_column_gap(2.lpx())
                .with_background(red())
        ),
        [
            (Property::Height, px(1.0)),
            (Property::ColumnGap, px(2.0)),
            (Property::Background, Value::Background(red().into())),
        ]
    );
    assert_eq!(
        declarations(
            &Window::new("a")
                .with_grid_auto_flow(GridAutoFlow::Column)
                .with_background(red())
        ),
        [
            (
                Property::GridAutoFlow,
                Value::GridAutoFlow(GridAutoFlow::Column)
            ),
            (Property::Background, Value::Background(red().into())),
        ]
    );
}

#[test]
fn grid_methods() {
    let text = Text::new()
        .with_text("a")
        .with_grid_rows(1..3)
        .unwrap()
        .with_grid_columns(2..5)
        .unwrap();
    assert_eq!(
        declarations(&text),
        [
            (Property::GridRowStart, Value::Integer(1)),
            (Property::GridRowEnd, Value::Integer(3)),
            (Property::GridColumnStart, Value::Integer(2)),
            (Property::GridColumnEnd, Value::Integer(5)),
        ]
    );

    // An inclusive range contains numbers of rows or columns.
    let text = Text::new()
        .with_text("a")
        .with_grid_rows(1..=2)
        .unwrap()
        .with_grid_columns(3..=3)
        .unwrap();
    assert_eq!(
        declarations(&text),
        [
            (Property::GridRowStart, Value::Integer(1)),
            (Property::GridRowEnd, Value::Integer(3)),
            (Property::GridColumnStart, Value::Integer(3)),
            (Property::GridColumnEnd, Value::Integer(4)),
        ]
    );

    // A single row or column resets the end line set earlier.
    let text = text.with_grid_row(2).with_grid_column(4);
    assert_eq!(
        declarations(&text),
        [
            (Property::GridRowStart, Value::Integer(2)),
            (Property::GridRowEnd, Value::Unset),
            (Property::GridColumnStart, Value::Integer(4)),
            (Property::GridColumnEnd, Value::Unset),
        ]
    );

    let text = Text::new()
        .with_text("a")
        .with_grid_row_start(1)
        .with_grid_row_end(2)
        .with_grid_column_start(3)
        .with_grid_column_end(-1);
    assert_eq!(
        declarations(&text),
        [
            (Property::GridRowStart, Value::Integer(1)),
            (Property::GridRowEnd, Value::Integer(2)),
            (Property::GridColumnStart, Value::Integer(3)),
            (Property::GridColumnEnd, Value::Integer(-1)),
        ]
    );
}

#[test]
fn background_method() {
    let background = Value::Background(Background::Color(red()));
    assert_eq!(
        declarations(&Block::new().with_background(red())),
        [(Property::Background, background.clone())]
    );
    assert_eq!(
        declarations(&Window::new("title").with_background(Background::Color(red()))),
        [(Property::Background, background)]
    );
}

#[test]
fn padding_methods() {
    let layout = Block::new().with_padding(10.lpx());
    assert_eq!(
        declarations(&layout),
        [
            (Property::PaddingTop, px(10.0)),
            (Property::PaddingRight, px(10.0)),
            (Property::PaddingBottom, px(10.0)),
            (Property::PaddingLeft, px(10.0)),
        ]
    );

    let layout = Block::new()
        .with_padding_top(1.lpx())
        .with_padding_right(2.lpx())
        .with_padding_bottom(3.lpx())
        .with_padding_left(0.5.em());
    assert_eq!(
        declarations(&layout),
        [
            (Property::PaddingTop, px(1.0)),
            (Property::PaddingRight, px(2.0)),
            (Property::PaddingBottom, px(3.0)),
            (Property::PaddingLeft, Value::Length(Length::Em(0.5.em()))),
        ]
    );
}

#[test]
fn later_method_replaces_earlier_one() {
    let layout = Block::new()
        .with_padding_left(1.lpx())
        .with_padding(2.lpx())
        .with_padding_top(3.lpx());
    assert_eq!(
        declarations(&layout),
        [
            (Property::PaddingRight, px(2.0)),
            (Property::PaddingBottom, px(2.0)),
            (Property::PaddingLeft, px(2.0)),
            (Property::PaddingTop, px(3.0)),
        ]
    );
}

/// The properties with the same value, in the order of the properties.
fn all(properties: [Property; 4], value: Value) -> Vec<(Property, Value)> {
    properties
        .into_iter()
        .map(|property| (property, value.clone()))
        .collect()
}

#[test]
fn border_methods() {
    let layout = Block::new().with_border(2.lpx(), BorderStyle::Solid, red());
    assert_eq!(
        declarations(&layout),
        [
            all(BORDER_WIDTHS, px(2.0)),
            all(BORDER_STYLES, Value::BorderStyle(BorderStyle::Solid)),
            all(BORDER_COLORS, Value::Color(red())),
        ]
        .concat()
    );

    let layout = Block::new()
        .with_border_width(1.lpx())
        .with_border_style(BorderStyle::None)
        .with_border_color(red())
        .with_border_radius(4.lpx());
    assert_eq!(
        declarations(&layout),
        [
            all(BORDER_WIDTHS, px(1.0)),
            all(BORDER_STYLES, Value::BorderStyle(BorderStyle::None)),
            all(BORDER_COLORS, Value::Color(red())),
            all(BORDER_RADII, px(4.0)),
        ]
        .concat()
    );
}

#[test]
fn gap_and_alignment_methods() {
    let layout = Block::new().with_gap(5.lpx());
    assert_eq!(
        declarations(&layout),
        [(Property::RowGap, px(5.0)), (Property::ColumnGap, px(5.0))]
    );

    let layout = Block::new()
        .with_row_gap(1.lpx())
        .with_column_gap(2.lpx())
        .with_text_align(Alignment::Middle)
        .with_vertical_align(Alignment::End)
        .with_border_collapse(true)
        .with_layout_ignores_border(false)
        .with_grid_auto_flow(GridAutoFlow::Column);
    assert_eq!(
        declarations(&layout),
        [
            (Property::RowGap, px(1.0)),
            (Property::ColumnGap, px(2.0)),
            (Property::TextAlign, Value::Alignment(Alignment::Middle)),
            (Property::VerticalAlign, Value::Alignment(Alignment::End)),
            (Property::BorderCollapse, Value::Bool(true)),
            (Property::LayoutIgnoresBorder, Value::Bool(false)),
            (
                Property::GridAutoFlow,
                Value::GridAutoFlow(GridAutoFlow::Column)
            ),
        ]
    );
}

#[test]
fn set_properties_are_independent_of_classes_and_inline_style() {
    let layout = Block::new()
        .with_style("padding: 1px")
        .with_padding(2.lpx())
        .with_class("a")
        .with_style("gap: 3px");
    assert_eq!(declarations(&layout).len(), 4);
    assert_eq!(
        AsRef::<Style>::as_ref(&layout).inline(),
        "padding: 1px;gap: 3px"
    );
    assert!(AsRef::<Style>::as_ref(&layout).has_class("a"));
}

#[test]
fn grid_lines_from_ranges() {
    assert_eq!((2..5).grid_lines().unwrap(), (2, 5));
    assert_eq!((2..=5).grid_lines().unwrap(), (2, 6));
    assert_eq!((1..2).grid_lines().unwrap(), (1, 2));
    assert_eq!((3..=3).grid_lines().unwrap(), (3, 4));
    assert_eq!((1..i32::MAX).grid_lines().unwrap(), (1, i32::MAX));
}

#[test]
#[allow(clippy::reversed_empty_ranges)]
fn invalid_grid_ranges() {
    let error = |range: &dyn GridRange| range.grid_lines().unwrap_err().to_string();
    assert_eq!(
        error(&(0..2)),
        "invalid grid range 0..2: bounds must be positive"
    );
    assert_eq!(
        error(&(0..=2)),
        "invalid grid range 0..=2: bounds must be positive"
    );
    assert_eq!(
        error(&(-3..-1)),
        "invalid grid range -3..-1: bounds must be positive"
    );
    assert_eq!(
        error(&(-2..=-1)),
        "invalid grid range -2..=-1: bounds must be positive"
    );
    assert_eq!(
        error(&(1..-1)),
        "invalid grid range 1..-1: bounds must be positive"
    );
    assert_eq!(
        error(&(1..=0)),
        "invalid grid range 1..=0: bounds must be positive"
    );
    assert_eq!(error(&(3..1)), "invalid grid range 3..1: range is inverted");
    assert_eq!(
        error(&(3..=1)),
        "invalid grid range 3..=1: range is inverted"
    );
    assert_eq!(error(&(2..2)), "invalid grid range 2..2: range is empty");
    assert_eq!(
        error(&(1..=i32::MAX)),
        "invalid grid range 1..=2147483647: end is too large"
    );
}

#[test]
#[allow(clippy::reversed_empty_ranges)]
fn invalid_grid_range_is_rejected_by_methods() {
    assert!(Text::new().with_text("a").with_grid_rows(0..2).is_err());
    assert!(Text::new().with_text("a").with_grid_rows(2..=1).is_err());
    assert!(
        Text::new()
            .with_text("a")
            .with_grid_columns(-2..=-1)
            .is_err()
    );
    assert!(Text::new().with_text("a").with_grid_columns(3..1).is_err());
}

#[test]
fn default_padding_is_a_class() {
    let layout = Block::new().with_default_padding();
    assert!(AsRef::<Style>::as_ref(&layout).has_class(DEFAULT_PADDING_CLASS));
    assert_eq!(declarations(&layout), []);
    let window = Window::new("title").with_default_padding();
    assert!(AsRef::<Style>::as_ref(&window).has_class("default_padding"));
}
