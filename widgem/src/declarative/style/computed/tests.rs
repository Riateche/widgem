use {
    super::*,
    crate::declarative::{
        style::{
            test_utils::{Chain, inline, items, sheets},
            values::{LinearGradient, RelativePoint},
        },
        test_widgets::test_pixmap,
        widget::Widget,
        widgets::{Button, Image, Layout, Line, Text, TextInput, WidgetVec, Window},
    },
};

fn red() -> Color {
    Color::from_rgba8(255, 0, 0, 255)
}

fn green() -> Color {
    Color::from_rgba8(0, 255, 0, 255)
}

fn blue() -> Color {
    Color::from_rgba8(0, 0, 255, 255)
}

/// Styles of the last widget of a chain.
struct Styles {
    /// Inherited styles of all widgets of the chain, starting from the root.
    inherited: Vec<Arc<InheritedStyle>>,
    computed: Option<Arc<dyn ComputedStyle>>,
}

impl Styles {
    fn inherited(&self) -> &InheritedStyle {
        self.inherited.last().unwrap()
    }
}

/// Calculates styles of the last widget of `chain` (see `test_utils::items`).
/// `inline_css` is the inline style of that widget.
fn styles(
    sources: &[&str],
    chain: &str,
    inline_css: &str,
    computer: Option<StyleComputer>,
) -> Styles {
    let sheets = sheets(sources);
    let items = items(chain);
    let inline = inline(inline_css);
    let mut inherited = Vec::<Arc<InheritedStyle>>::new();
    let mut computed = None;
    for index in 0..items.len() {
        let is_last = index + 1 == items.len();
        let element = Chain {
            items: &items[..=index],
        };
        let inline = if is_last { inline.as_slice() } else { &[] };
        let cascade = Cascade::new(&sheets, &element, inline);
        let style = InheritedStyle::compute(inherited.last(), &cascade);
        if is_last {
            if let Some(computer) = computer {
                computed = Some(computer(&StyleInput::new(&cascade, &style)));
            }
        }
        inherited.push(style);
    }
    Styles {
        inherited,
        computed,
    }
}

fn inherited(sources: &[&str], chain: &str) -> InheritedStyle {
    styles(sources, chain, "", None).inherited().clone()
}

fn typed<S: ComputedStyle + Clone>(
    sources: &[&str],
    chain: &str,
    inline_css: &str,
    computer: StyleComputer,
) -> S {
    styles(sources, chain, inline_css, Some(computer))
        .computed
        .unwrap()
        .downcast_ref::<S>()
        .expect("unexpected type of style")
        .clone()
}

fn layout(sources: &[&str], chain: &str, inline_css: &str) -> LayoutStyle {
    typed(sources, chain, inline_css, LayoutStyle::compute)
}

fn text(sources: &[&str], chain: &str, inline_css: &str) -> TextStyle {
    typed(sources, chain, inline_css, TextStyle::compute)
}

fn image(sources: &[&str], chain: &str, inline_css: &str) -> ImageStyle {
    typed(sources, chain, inline_css, ImageStyle::compute)
}

fn window(sources: &[&str], chain: &str, inline_css: &str) -> WindowStyle {
    typed(sources, chain, inline_css, WindowStyle::compute)
}

fn padding(top: f32, right: f32, bottom: f32, left: f32) -> Padding {
    Padding {
        top: top.lpx(),
        right: right.lpx(),
        bottom: bottom.lpx(),
        left: left.lpx(),
    }
}

fn gap(row: f32, column: f32) -> Gap {
    Gap {
        row: row.lpx(),
        column: column.lpx(),
    }
}

// Inherited style.

#[test]
fn default_inherited_style() {
    let style = inherited(&[], "Window");
    assert_eq!(style, InheritedStyle::default());
    assert_eq!(style.font_size, 13.0.lpx());
    assert_eq!(style.line_height_value, LineHeight::Normal);
    assert_eq!(style.line_height(), (13.0 * 1.2).lpx());
    assert_eq!(style.color, Color::BLACK);
    assert!(!style.is_hidden);
    assert_eq!(style.zoom, 1.0);
    assert_eq!(style.selection_color, None);
    assert_eq!(style.selection_background, None);
}

#[test]
fn root_properties() {
    let style = inherited(
        &[":root { font-size: 20px; line-height: 30px; color: #ff0000 }"],
        "Window",
    );
    assert_eq!(style.font_size, 20.0.lpx());
    assert_eq!(style.line_height(), 30.0.lpx());
    assert_eq!(style.color, red());
}

#[test]
fn properties_are_inherited() {
    let sources = ["Window { font-size: 20px; line-height: 30px; color: #ff0000 }"];
    let style = inherited(&sources, "Window Layout Button Text");
    assert_eq!(style.font_size, 20.0.lpx());
    assert_eq!(style.line_height(), 30.0.lpx());
    assert_eq!(style.color, red());
}

#[test]
fn descendant_overrides_inherited_properties() {
    let sources = ["\
        Window { font-size: 20px; color: #ff0000 } \
        Button { font-size: 10px } \
        Text { color: #00ff00 }"];
    let styles = styles(&sources, "Window Button Layout Text", "", None);
    let values: Vec<(f32, Color)> = styles
        .inherited
        .iter()
        .map(|style| (style.font_size.to_f32(), style.color))
        .collect();
    assert_eq!(
        values,
        [(20.0, red()), (10.0, red()), (10.0, red()), (10.0, green())]
    );
}

#[test]
fn inline_style_sets_inherited_properties() {
    let sources = ["Text { color: #ff0000 }"];
    let style = styles(
        &sources,
        "Window Text",
        "color: #0000ff; font-size: 7px",
        None,
    );
    assert_eq!(style.inherited().color, blue());
    assert_eq!(style.inherited().font_size, 7.0.lpx());
}

#[test]
fn unset_inherits() {
    let sources = ["\
        Window { color: #ff0000 } \
        Text { color: #00ff00 } \
        Text.plain { color: unset }"];
    assert_eq!(inherited(&sources, "Window Text").color, green());
    assert_eq!(inherited(&sources, "Window Text.plain").color, red());
}

#[test]
fn unchanged_style_is_shared_with_parent() {
    let sources = ["\
        Window { color: #ff0000 } \
        Button { color: #ff0000; zoom: 1 } \
        Text { width: 5px; color: unset }"];
    let styles = styles(&sources, "Window Layout Button Text", "", None);
    let [window, layout, button, text] = styles.inherited.as_slice() else {
        panic!("unexpected number of styles");
    };
    assert!(Arc::ptr_eq(window, layout));
    // The button sets the values it would inherit anyway.
    assert!(Arc::ptr_eq(layout, button));
    assert!(Arc::ptr_eq(button, text));
}

#[test]
fn changed_style_is_not_shared_with_parent() {
    let sources = ["Button { color: #ff0000 }"];
    let styles = styles(&sources, "Window Button Text", "", None);
    let [window, button, text] = styles.inherited.as_slice() else {
        panic!("unexpected number of styles");
    };
    assert!(!Arc::ptr_eq(window, button));
    assert!(Arc::ptr_eq(button, text));
}

#[test]
fn line_height_number_follows_font_size() {
    let sources = ["\
        Window { font-size: 10px; line-height: 2 } \
        Text { font-size: 30px }"];
    assert_eq!(inherited(&sources, "Window").line_height(), 20.0.lpx());
    assert_eq!(inherited(&sources, "Window Text").line_height(), 60.0.lpx());
}

#[test]
fn line_height_normal_follows_font_size() {
    let sources = ["Text { font-size: 30px }"];
    assert_eq!(inherited(&sources, "Window Text").line_height(), 36.0.lpx());
    let sources = ["\
        Window { line-height: 50px }
        Text { line-height: normal; font-size: 10px }"];
    assert_eq!(inherited(&sources, "Window Text").line_height(), 12.0.lpx());
}

#[test]
fn line_height_length_is_inherited_as_is() {
    let sources = ["\
        Window { font-size: 10px; line-height: 15px } \
        Text { font-size: 30px }"];
    assert_eq!(inherited(&sources, "Window Text").line_height(), 15.0.lpx());
}

#[test]
fn line_height_em_uses_font_size_of_the_widget_that_sets_it() {
    let sources = ["\
        Window { font-size: 10px } \
        Button { font-size: 20px; line-height: 1.5em } \
        Text { font-size: 40px }"];
    let button = inherited(&sources, "Window Button");
    assert_eq!(button.line_height(), 30.0.lpx());
    assert_eq!(
        button.line_height_value,
        LineHeight::Length(Length::Px(30.0.lpx()))
    );
    assert_eq!(
        inherited(&sources, "Window Button Text").line_height(),
        30.0.lpx()
    );
}

#[test]
fn zoom_accumulates() {
    let sources = ["\
        Window { zoom: 2 } \
        Button { zoom: 150% } \
        Text.small { zoom: 0.5 } \
        Text.same { zoom: unset }"];
    assert_eq!(inherited(&sources, "Window").zoom, 2.0);
    assert_eq!(inherited(&sources, "Window Layout").zoom, 2.0);
    assert_eq!(inherited(&sources, "Window Button").zoom, 3.0);
    assert_eq!(inherited(&sources, "Window Button Layout Text").zoom, 3.0);
    assert_eq!(inherited(&sources, "Window Button Text.small").zoom, 1.5);
    assert_eq!(inherited(&sources, "Window Button Text.same").zoom, 3.0);
    assert_eq!(inherited(&sources, "Layout Text.small").zoom, 0.5);
}

#[test]
fn zoom_does_not_scale_lengths() {
    let sources = ["\
        Window { zoom: 2; font-size: 10px } \
        Layout { padding: 1em; width: 5px }"];
    let styles = styles(&sources, "Window Layout", "", Some(LayoutStyle::compute));
    assert_eq!(styles.inherited().zoom, 2.0);
    assert_eq!(styles.inherited().font_size, 10.0.lpx());
    let style = styles.computed.unwrap();
    let style = style.downcast_ref::<LayoutStyle>().unwrap();
    assert_eq!(style.padding, padding(10.0, 10.0, 10.0, 10.0));
    assert_eq!(style.item.width, Some(5.0.lpx()));
}

#[test]
fn display_none_hides_descendants() {
    let sources = ["Button { display: none }"];
    assert!(!inherited(&sources, "Window").is_hidden);
    assert!(!inherited(&sources, "Window Text").is_hidden);
    assert!(inherited(&sources, "Window Button").is_hidden);
    assert!(inherited(&sources, "Window Button Layout Text").is_hidden);
}

#[test]
fn hidden_parent_cannot_be_overridden() {
    let sources = ["\
        Button { display: none } \
        Text { display: unset }"];
    assert!(inherited(&sources, "Window Button Layout Text").is_hidden);
    assert!(!inherited(&sources, "Window Layout Text").is_hidden);
}

#[test]
fn display_unset_shows_the_widget() {
    let sources = ["\
        Button { display: none } \
        Button.visible { display: unset }"];
    assert!(inherited(&sources, "Window Button").is_hidden);
    assert!(!inherited(&sources, "Window Button.visible").is_hidden);
    assert!(!inherited(&sources, "Window Button.visible Text").is_hidden);
}

#[test]
fn selection_style_is_inherited() {
    let sources = ["\
        ::selection { color: #ff0000; background: #00ff00 } \
        TextInput::selection { color: #0000ff }"];
    let root = inherited(&sources, "Window");
    assert_eq!(root.selection_color, Some(red()));
    assert_eq!(root.selection_background, Some(green()));
    let text = inherited(&sources, "Window Layout Text");
    assert_eq!(text.selection_color, Some(red()));
    assert_eq!(text.selection_background, Some(green()));
    let input_text = inherited(&sources, "Window TextInput Layout Text");
    assert_eq!(input_text.selection_color, Some(blue()));
    assert_eq!(input_text.selection_background, Some(green()));
}

#[test]
fn selection_style_does_not_affect_normal_style() {
    let sources = ["Text::selection { color: #ff0000; background-color: #00ff00 }"];
    let style = inherited(&sources, "Window Text");
    assert_eq!(style.color, Color::BLACK);
    assert_eq!(style.selection_color, Some(red()));
    assert_eq!(style.selection_background, Some(green()));
    assert_eq!(inherited(&sources, "Window Image").selection_color, None);
}

#[test]
fn selection_background_must_be_a_color() {
    let sources = ["Text::selection { background: linear-gradient(#ff0000 0%, #00ff00 100%) }"];
    assert_eq!(
        inherited(&sources, "Window Text").selection_background,
        None
    );
}

// Layout.

#[test]
fn default_layout_style() {
    let style = layout(&[], "Layout", "");
    assert_eq!(
        style,
        LayoutStyle {
            item: ItemStyle::default(),
            background: None,
            padding: Padding::default(),
            min_padding: Padding::default(),
            border: Border {
                width: 0.0.lpx(),
                color: Color::BLACK,
                radius: 0.0.lpx(),
            },
            gap: Gap::default(),
            min_gap: Gap::default(),
            text_align: Alignment::Start,
            vertical_align: Alignment::Start,
            border_collapse: false,
            layout_ignores_border: false,
        }
    );
    assert_eq!(
        style.item,
        ItemStyle {
            width: None,
            height: None,
            min_width: None,
            min_height: None,
            grid: GridPlacement {
                row_start: None,
                row_end: None,
                column_start: None,
                column_end: None,
            },
            size_policy_x: None,
            size_policy_y: None,
            offset_x: 0.0.lpx(),
            offset_y: 0.0.lpx(),
        }
    );
}

#[test]
fn layout_properties() {
    let sources = ["Layout {
        background: #ff0000;
        padding: 1px 2px 3px 4px;
        border: 5px solid #00ff00;
        border-radius: 6px;
        gap: 7px 8px;
        text-align: center;
        vertical-align: bottom;
        border-collapse: collapse;
        layout-ignores-border: true;
        width: 9px;
        height: 10px;
        grid-row-start: 1;
        grid-row-end: 2;
        grid-column-start: 3;
        grid-column-end: 4;
        size-policy-x: fixed;
        size-policy-y: expanding;
        position: relative;
        left: 11px;
        top: 12px;
    }"];
    assert_eq!(
        layout(&sources, "Window Layout", ""),
        LayoutStyle {
            item: ItemStyle {
                width: Some(9.0.lpx()),
                height: Some(10.0.lpx()),
                min_width: Some(9.0.lpx()),
                min_height: Some(10.0.lpx()),
                grid: GridPlacement {
                    row_start: Some(1),
                    row_end: Some(2),
                    column_start: Some(3),
                    column_end: Some(4),
                },
                size_policy_x: Some(SizePolicy::Fixed),
                size_policy_y: Some(SizePolicy::Expanding),
                offset_x: 11.0.lpx(),
                offset_y: 12.0.lpx(),
            },
            background: Some(Background::Color(red())),
            padding: padding(1.0, 2.0, 3.0, 4.0),
            min_padding: padding(1.0, 2.0, 3.0, 4.0),
            border: Border {
                width: 5.0.lpx(),
                color: green(),
                radius: 6.0.lpx(),
            },
            gap: gap(7.0, 8.0),
            min_gap: gap(7.0, 8.0),
            text_align: Alignment::Middle,
            vertical_align: Alignment::End,
            border_collapse: true,
            layout_ignores_border: true,
        }
    );
}

#[test]
fn layout_properties_are_not_inherited() {
    let sources = ["Layout.outer { padding: 5px; background: #ff0000; width: 9px; gap: 1px }"];
    assert_eq!(
        layout(&sources, "Layout.outer Layout", ""),
        layout(&[], "Layout", "")
    );
}

#[test]
fn gradient_background() {
    let style = layout(
        &[],
        "Layout",
        "background: linear-gradient(to bottom, #ff0000 0%, #0000ff 100%)",
    );
    let Some(Background::LinearGradient(LinearGradient { start, end, stops })) = style.background
    else {
        panic!("unexpected background: {:?}", style.background);
    };
    assert_eq!(start, RelativePoint::new(0.0, 0.0));
    assert_eq!(end, RelativePoint::new(0.0, 1.0));
    assert_eq!(stops.len(), 2);
}

#[test]
fn em_uses_font_size_of_the_widget() {
    let sources = ["\
        Window { font-size: 10px } \
        Layout { padding: 1em 2em; gap: 0.5em; width: 3em; border-radius: 1em } \
        Layout.big { font-size: 20px }"];
    let style = layout(&sources, "Window Layout", "");
    assert_eq!(style.padding, padding(10.0, 20.0, 10.0, 20.0));
    assert_eq!(style.gap, gap(5.0, 5.0));
    assert_eq!(style.item.width, Some(30.0.lpx()));
    assert_eq!(style.border.radius, 10.0.lpx());

    // The font size that is set on the widget itself is used.
    let style = layout(&sources, "Window Layout.big", "");
    assert_eq!(style.padding, padding(20.0, 40.0, 20.0, 40.0));
    assert_eq!(style.gap, gap(10.0, 10.0));
    assert_eq!(style.item.width, Some(60.0.lpx()));

    let style = layout(&sources, "Window Layout", "font-size: 30px; height: 2em");
    assert_eq!(style.item.width, Some(90.0.lpx()));
    assert_eq!(style.item.height, Some(60.0.lpx()));
}

#[test]
fn border_needs_a_style() {
    let width = |css| layout(&[], "Layout", css).border.width;
    assert_eq!(width("border-width: 5px"), 0.0.lpx());
    assert_eq!(width("border-width: 5px; border-style: none"), 0.0.lpx());
    assert_eq!(width("border: 5px none #ff0000"), 0.0.lpx());
    assert_eq!(width("border-width: 5px; border-style: solid"), 5.0.lpx());
    assert_eq!(width("border-style: solid"), 3.0.lpx());
    assert_eq!(width("border: 2px solid; border-style: unset"), 0.0.lpx());
}

#[test]
fn border_color_defaults_to_text_color() {
    let sources = ["Window { color: #ff0000 }"];
    let color = |css| layout(&sources, "Window Layout", css).border.color;
    assert_eq!(color("border: 1px solid"), red());
    assert_eq!(color("border: 1px solid; color: #0000ff"), blue());
    assert_eq!(color("border: 1px solid #00ff00"), green());
    assert_eq!(
        color("border: 1px solid #00ff00; border-color: currentColor"),
        red()
    );
}

#[test]
fn min_values_default_to_normal_values() {
    let style = layout(
        &[],
        "Layout",
        "padding: 1px 2px; gap: 3px 4px; width: 5px; height: 6px",
    );
    assert_eq!(style.min_padding, style.padding);
    assert_eq!(style.min_padding, padding(1.0, 2.0, 1.0, 2.0));
    assert_eq!(style.min_gap, style.gap);
    assert_eq!(style.min_gap, gap(3.0, 4.0));
    assert_eq!(style.item.min_width, Some(5.0.lpx()));
    assert_eq!(style.item.min_height, Some(6.0.lpx()));
}

#[test]
fn min_rules_change_min_values() {
    let sources = [
        "Layout { padding: 10px; gap: 20px; width: 30px; height: 40px } \
        Layout:min { padding-left: 1px; padding-top: 0; row-gap: 2px; width: 3px; height: unset }",
    ];
    let style = layout(&sources, "Window Layout", "");
    assert_eq!(style.padding, padding(10.0, 10.0, 10.0, 10.0));
    assert_eq!(style.min_padding, padding(0.0, 10.0, 10.0, 1.0));
    assert_eq!(style.gap, gap(20.0, 20.0));
    assert_eq!(style.min_gap, gap(2.0, 20.0));
    assert_eq!(style.item.width, Some(30.0.lpx()));
    assert_eq!(style.item.min_width, Some(3.0.lpx()));
    assert_eq!(style.item.height, Some(40.0.lpx()));
    assert_eq!(style.item.min_height, None);
}

#[test]
fn min_rules_do_not_change_other_values() {
    let sources = ["Layout:min { \
        background: #ff0000; \
        border: 1px solid; \
        text-align: right; \
        left: 5px; \
        position: relative; \
        grid-row-start: 2; \
        color: #00ff00 \
    }"];
    let styles = styles(&sources, "Layout", "", Some(LayoutStyle::compute));
    assert_eq!(styles.inherited(), &InheritedStyle::default());
    assert!(styles.computed.unwrap().dyn_eq(&layout(&[], "Layout", "")));
}

#[test]
fn min_values_use_em() {
    let sources = ["Layout { font-size: 10px } Layout:min { padding: 1em; width: 2em }"];
    let style = layout(&sources, "Layout", "");
    assert_eq!(style.min_padding, padding(10.0, 10.0, 10.0, 10.0));
    assert_eq!(style.item.min_width, Some(20.0.lpx()));
    assert_eq!(style.padding, Padding::default());
}

#[test]
fn offset_needs_relative_position() {
    let offset = |css| {
        let item = layout(&[], "Layout", css).item;
        (item.offset_x.to_f32(), item.offset_y.to_f32())
    };
    assert_eq!(offset("left: 5px; top: 6px"), (0.0, 0.0));
    assert_eq!(offset("left: 5px; top: 6px; position: static"), (0.0, 0.0));
    assert_eq!(
        offset("left: 5px; top: 6px; position: relative"),
        (5.0, 6.0)
    );
    assert_eq!(offset("position: relative"), (0.0, 0.0));
    assert_eq!(offset("position: relative; top: -2px"), (0.0, -2.0));
    assert_eq!(
        offset("position: relative; left: 1em; font-size: 10px"),
        (10.0, 0.0)
    );
}

// Other types.

#[test]
fn text_style() {
    let sources = ["\
        ::selection { color: #ff0000; background: #00ff00 } \
        Text { width: 5px; size-policy-x: expanding; grid-column-start: 2; \
        padding: 3px; background: #0000ff; content: url('a.png') }"];
    assert_eq!(
        text(&sources, "Window Text", "height: 6px"),
        TextStyle {
            item: ItemStyle {
                width: Some(5.0.lpx()),
                height: Some(6.0.lpx()),
                min_width: Some(5.0.lpx()),
                min_height: Some(6.0.lpx()),
                grid: GridPlacement {
                    column_start: Some(2),
                    ..GridPlacement::default()
                },
                size_policy_x: Some(SizePolicy::Expanding),
                ..ItemStyle::default()
            },
            selection_color: Some(red()),
            selection_background: Some(green()),
        }
    );
    assert_eq!(
        text(&[], "Text", ""),
        TextStyle {
            item: ItemStyle::default(),
            selection_color: None,
            selection_background: None,
        }
    );
}

#[test]
fn text_selection_style_of_the_widget_itself() {
    let sources = ["\
        ::selection { color: #ff0000 } \
        Text.a::selection { color: #0000ff }"];
    assert_eq!(
        text(&sources, "Window Text.a", "").selection_color,
        Some(blue())
    );
    assert_eq!(
        text(&sources, "Window Text", "").selection_color,
        Some(red())
    );
}

#[test]
fn image_style() {
    let sources = ["Image { \
        content: url('icons/ok.png'); \
        width: 16px; \
        height: 1em; \
        position: relative; \
        top: 1px; \
        background: #0000ff; \
    }"];
    assert_eq!(
        image(&sources, "Window Image", "font-size: 20px"),
        ImageStyle {
            item: ItemStyle {
                width: Some(16.0.lpx()),
                height: Some(20.0.lpx()),
                min_width: Some(16.0.lpx()),
                min_height: Some(20.0.lpx()),
                offset_y: 1.0.lpx(),
                ..ItemStyle::default()
            },
            content: Some(StyleUrl::new("icons/ok.png")),
        }
    );
    assert_eq!(
        image(&sources, "Window Image", "content: unset").content,
        None
    );
    assert_eq!(
        image(&[], "Image", ""),
        ImageStyle {
            item: ItemStyle::default(),
            content: None,
        }
    );
}

#[test]
fn window_style() {
    let sources = ["Window { background: #ff0000; padding: 5px; width: 100px }"];
    assert_eq!(
        window(&sources, "Window", ""),
        WindowStyle {
            background: Some(Background::Color(red())),
        }
    );
    assert_eq!(window(&[], "Window", ""), WindowStyle { background: None });
    assert!(matches!(
        window(
            &[],
            "Window",
            "background: linear-gradient(#ff0000 0%, #00ff00 100%)"
        )
        .background,
        Some(Background::LinearGradient(_))
    ));
}

// Type erasure.

#[test]
fn dyn_eq_compares_type_and_value() {
    let plain = LayoutStyle::compute;
    let first = styles(&[], "Layout", "width: 1px", Some(plain))
        .computed
        .unwrap();
    let same = styles(&["Layout { width: 1px }"], "Layout", "", Some(plain))
        .computed
        .unwrap();
    let other = styles(&[], "Layout", "width: 2px", Some(plain))
        .computed
        .unwrap();
    assert!(first.dyn_eq(&*same));
    assert!(same.dyn_eq(&*first));
    assert!(!first.dyn_eq(&*other));

    // Styles of different types are never equal.
    let text = styles(&[], "Text", "", Some(TextStyle::compute))
        .computed
        .unwrap();
    let image = styles(&[], "Image", "", Some(ImageStyle::compute))
        .computed
        .unwrap();
    assert!(!text.dyn_eq(&*image));
    assert!(!image.dyn_eq(&*text));
    assert!(text.dyn_eq(&*text));
}

#[test]
fn downcast_checks_type() {
    let style = styles(&[], "Text", "", Some(TextStyle::compute))
        .computed
        .unwrap();
    assert!(style.downcast_ref::<TextStyle>().is_some());
    assert!(style.downcast_ref::<LayoutStyle>().is_none());
    assert!(style.downcast_ref::<ImageStyle>().is_none());
}

// Widgets.

/// Returns the name of the type of the style that the computer produces.
fn style_type(computer: Option<StyleComputer>) -> Option<&'static str> {
    let style = styles(&[], "Any", "", Some(computer?)).computed.unwrap();
    let name = if style.downcast_ref::<LayoutStyle>().is_some() {
        "LayoutStyle"
    } else if style.downcast_ref::<TextStyle>().is_some() {
        "TextStyle"
    } else if style.downcast_ref::<ImageStyle>().is_some() {
        "ImageStyle"
    } else if style.downcast_ref::<WindowStyle>().is_some() {
        "WindowStyle"
    } else {
        panic!("unexpected type of style: {style:?}");
    };
    Some(name)
}

#[test]
fn atomic_widgets_have_style_computers() {
    assert_eq!(
        style_type(Layout::new().style_computer()),
        Some("LayoutStyle")
    );
    assert_eq!(
        style_type(Text::new("a").style_computer()),
        Some("TextStyle")
    );
    assert_eq!(
        style_type(Image::new(test_pixmap()).style_computer()),
        Some("ImageStyle")
    );
    assert_eq!(
        style_type(Window::new("a").style_computer()),
        Some("WindowStyle")
    );
    // Type-erased widgets.
    assert_eq!(
        style_type(Text::new("a").arc().style_computer()),
        Some("TextStyle")
    );
    assert_eq!(
        style_type(Layout::new().boxed().style_computer()),
        Some("LayoutStyle")
    );
}

#[test]
fn other_widgets_do_not_have_style_computers() {
    assert_eq!(style_type(Button::new("a").style_computer()), None);
    assert_eq!(style_type(TextInput::new().style_computer()), None);
    assert_eq!(style_type(Line::new().style_computer()), None);
    assert_eq!(style_type(WidgetVec::new().style_computer()), None);
}
