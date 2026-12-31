use {
    super::*,
    crate::{
        style::{
            test_utils::{Chain, inline, items, sheets},
            values::{LinearGradient, RelativePoint},
        },
        test_widgets::test_pixmap,
        widget::Widget,
        widgets::{Block, Button, Image, Text, TextInput, Window},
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
    item: ItemStyle,
    common: CommonStyle,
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
    let mut last = None;
    for index in 0..items.len() {
        let is_last = index + 1 == items.len();
        let element = Chain {
            items: &items[..=index],
        };
        let inline = if is_last { inline.as_slice() } else { &[] };
        let cascade = Cascade::new(&sheets, &element, inline);
        let style = InheritedStyle::compute(inherited.last(), &cascade, None);
        if is_last {
            let input = StyleInput::new(&cascade, &style);
            last = Some((
                computer.map(|computer| computer(&input)),
                ItemStyle::new(&input),
                CommonStyle::new(&input),
            ));
        }
        inherited.push(style);
    }
    let (computed, item, common) = last.unwrap();
    Styles {
        inherited,
        computed,
        item,
        common,
    }
}

fn inherited(sources: &[&str], chain: &str) -> InheritedStyle {
    styles(sources, chain, "", None).inherited().clone()
}

fn item(sources: &[&str], chain: &str, inline_css: &str) -> ItemStyle {
    styles(sources, chain, inline_css, None).item
}

fn common(sources: &[&str], chain: &str, inline_css: &str) -> CommonStyle {
    styles(sources, chain, inline_css, None).common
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

fn text(sources: &[&str], chain: &str, inline_css: &str) -> TextStyle {
    typed(sources, chain, inline_css, TextStyle::compute)
}

fn image(sources: &[&str], chain: &str, inline_css: &str) -> ImageStyle {
    typed(sources, chain, inline_css, ImageStyle::compute)
}

fn padding(top: i32, right: i32, bottom: i32, left: i32) -> Padding {
    Padding {
        top: top.ppx(),
        right: right.ppx(),
        bottom: bottom.ppx(),
        left: left.ppx(),
    }
}

fn gap(row: i32, column: i32) -> Gap {
    Gap {
        row: row.ppx(),
        column: column.ppx(),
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

// Item and common style.

#[test]
fn default_item_style() {
    let style = item(&[], "Layout", "");
    assert_eq!(style, ItemStyle::default());
    assert_eq!(
        style,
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
            align_self: Alignment::Start,
            position: Position::Static,
            left: 0.ppx(),
            top: 0.ppx(),
        }
    );
}

#[test]
fn default_common_style() {
    assert_eq!(
        common(&[], "Layout", ""),
        CommonStyle {
            background: None,
            border: Border::uniform(0.ppx(), Color::BLACK, 0.ppx()),
            padding: Padding::default(),
            min_padding: Padding::default(),
            gap: Gap::default(),
            min_gap: Gap::default(),
            flow: GridAutoFlow::Row,
            text_align: Alignment::Start,
            vertical_align: Alignment::Start,
            border_collapse: false,
            layout_ignores_border: false,
        }
    );
}

const ALL_PROPERTIES: &str = "Layout {
    background: #ff0000;
    padding: 1px 2px 3px 4px;
    border: 5px solid #00ff00;
    border-radius: 6px;
    gap: 7px 8px;
    grid-auto-flow: column;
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
    align-self: center;
    position: absolute;
    left: 11px;
    top: 12px;
}";

#[test]
fn item_properties() {
    assert_eq!(
        item(&[ALL_PROPERTIES], "Window Layout", ""),
        ItemStyle {
            width: Some(9.ppx()),
            height: Some(10.ppx()),
            min_width: Some(9.ppx()),
            min_height: Some(10.ppx()),
            grid: GridPlacement {
                row_start: Some(1),
                row_end: Some(2),
                column_start: Some(3),
                column_end: Some(4),
            },
            size_policy_x: Some(SizePolicy::Fixed),
            size_policy_y: Some(SizePolicy::Expanding),
            align_self: Alignment::Middle,
            position: Position::Absolute,
            left: 11.ppx(),
            top: 12.ppx(),
        }
    );
}

#[test]
fn common_properties() {
    assert_eq!(
        common(&[ALL_PROPERTIES], "Window Layout", ""),
        CommonStyle {
            background: Some(Background::Color(red())),
            border: Border::uniform(5.ppx(), green(), 6.ppx()),
            padding: padding(1, 2, 3, 4),
            min_padding: padding(1, 2, 3, 4),
            gap: gap(7, 8),
            min_gap: gap(7, 8),
            flow: GridAutoFlow::Column,
            text_align: Alignment::Middle,
            vertical_align: Alignment::End,
            border_collapse: true,
            layout_ignores_border: true,
        }
    );
}

#[test]
fn item_and_common_properties_are_not_inherited() {
    let sources = ["Layout.outer {
        padding: 5px;
        background: #ff0000;
        width: 9px;
        gap: 1px;
        grid-auto-flow: column;
        position: absolute;
        left: 3px;
    }"];
    assert_eq!(
        item(&sources, "Layout.outer Layout", ""),
        ItemStyle::default()
    );
    assert_eq!(
        common(&sources, "Layout.outer Layout", ""),
        common(&[], "Layout", "")
    );
}

#[test]
fn styles_do_not_depend_on_the_type_of_the_widget() {
    let sources = ["* { width: 5px; padding: 2px; background: #ff0000 }"];
    for chain in ["Window", "Window Button", "Window Text", "Window Any"] {
        assert_eq!(item(&sources, chain, "").width, Some(5.ppx()), "{chain}");
        let common = common(&sources, chain, "");
        assert_eq!(common.padding, padding(2, 2, 2, 2), "{chain}");
        assert_eq!(common.background, Some(Background::Color(red())), "{chain}");
    }
}

#[test]
fn grid_auto_flow() {
    let sources = ["\
        Layout { grid-auto-flow: column } \
        Layout.rows { grid-auto-flow: row } \
        Layout.default { grid-auto-flow: unset }"];
    let flow = |chain| common(&sources, chain, "").flow;
    assert_eq!(flow("Window"), GridAutoFlow::Row);
    assert_eq!(flow("Window Layout"), GridAutoFlow::Column);
    assert_eq!(flow("Window Layout.rows"), GridAutoFlow::Row);
    assert_eq!(flow("Window Layout.default"), GridAutoFlow::Row);
    // The direction is not inherited.
    assert_eq!(flow("Window Layout Button"), GridAutoFlow::Row);
}

#[test]
fn gradient_background() {
    let style = common(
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
    let style = common(&sources, "Window Layout", "");
    assert_eq!(style.padding, padding(10, 20, 10, 20));
    assert_eq!(style.gap, gap(5, 5));
    assert_eq!(style.border.radius, Corners::all(10.ppx()));
    assert_eq!(item(&sources, "Window Layout", "").width, Some(30.ppx()));

    // The font size that is set on the widget itself is used.
    let style = common(&sources, "Window Layout.big", "");
    assert_eq!(style.padding, padding(20, 40, 20, 40));
    assert_eq!(style.gap, gap(10, 10));
    assert_eq!(
        item(&sources, "Window Layout.big", "").width,
        Some(60.ppx())
    );

    let style = item(&sources, "Window Layout", "font-size: 30px; height: 2em");
    assert_eq!(style.width, Some(90.ppx()));
    assert_eq!(style.height, Some(60.ppx()));
}

#[test]
fn lengths_are_rounded_to_physical_pixels() {
    let style = item(&[], "Layout", "width: 1.4px; height: 1.5px");
    assert_eq!(style.width, Some(1.ppx()));
    assert_eq!(style.height, Some(2.ppx()));
    let style = common(&[], "Layout", "padding: 0.4px 0.6px; gap: 2.5px 7.49px");
    assert_eq!(style.padding, padding(0, 1, 0, 1));
    assert_eq!(style.gap, gap(3, 7));
    let style = item(
        &[],
        "Layout",
        "position: absolute; left: -1.6px; top: -0.4px",
    );
    assert_eq!((style.left, style.top), ((-2).ppx(), 0.ppx()));
}

#[test]
fn zoom_scales_lengths() {
    let sources = ["\
        Window { zoom: 2; font-size: 10px } \
        Layout { \
            padding: 1em 3px; \
            gap: 1.3px 4px; \
            border: 1px solid; \
            border-radius: 0.5em; \
            width: 5px; \
            height: 2em; \
            position: absolute; \
            left: 7px; \
            top: -1px; \
        } \
        Layout:min { padding: 1px; gap: 2px; width: 3px; height: 1em } \
        Layout.small { zoom: 25% }"];
    let styles = styles(&sources, "Window Layout", "", None);
    assert_eq!(styles.inherited().zoom, 2.0);
    // The font size is not scaled.
    assert_eq!(styles.inherited().font_size, 10.0.lpx());
    assert_eq!(
        styles.item,
        ItemStyle {
            width: Some(10.ppx()),
            height: Some(40.ppx()),
            min_width: Some(6.ppx()),
            min_height: Some(20.ppx()),
            position: Position::Absolute,
            left: 14.ppx(),
            top: (-2).ppx(),
            ..ItemStyle::default()
        }
    );
    let style = styles.common;
    assert_eq!(style.padding, padding(20, 6, 20, 6));
    assert_eq!(style.min_padding, padding(2, 2, 2, 2));
    // 1.3 * 2 is rounded.
    assert_eq!(style.gap, gap(3, 8));
    assert_eq!(style.min_gap, gap(4, 4));
    assert_eq!(style.border.width, Sides::all(2.ppx()));
    assert_eq!(style.border.radius, Corners::all(10.ppx()));

    // The zoom of the widget itself is applied to its lengths.
    let styles = self::styles(&sources, "Window Layout.small", "", None);
    assert_eq!(styles.inherited().zoom, 0.5);
    assert_eq!(styles.item.width, Some(3.ppx()));
    assert_eq!(styles.item.height, Some(10.ppx()));
    assert_eq!(styles.common.padding, padding(5, 2, 5, 2));
}

#[test]
fn border_does_not_disappear_when_zoomed_out() {
    let width = |css| common(&[], "Layout", css).border.width.top;
    assert_eq!(width("zoom: 0.25; border: 1px solid"), 1.ppx());
    assert_eq!(width("zoom: 0.25; border: 6px solid"), 2.ppx());
    assert_eq!(width("zoom: 0.25; border: 0 solid"), 0.ppx());
    assert_eq!(width("zoom: 0.25; border: 1px none"), 0.ppx());
    assert_eq!(width("border: 0.2px solid"), 1.ppx());
}

#[test]
fn border_needs_a_style() {
    let width = |css| common(&[], "Layout", css).border.width.top;
    assert_eq!(width("border-width: 5px"), 0.ppx());
    assert_eq!(width("border-width: 5px; border-style: none"), 0.ppx());
    assert_eq!(width("border: 5px none #ff0000"), 0.ppx());
    assert_eq!(width("border-width: 5px; border-style: solid"), 5.ppx());
    assert_eq!(width("border-style: solid"), 3.ppx());
    assert_eq!(width("border: 2px solid; border-style: unset"), 0.ppx());
}

#[test]
fn border_color_defaults_to_text_color() {
    let sources = ["Window { color: #ff0000 }"];
    let color = |css| common(&sources, "Window Layout", css).border.color.top;
    assert_eq!(color("border: 1px solid"), red());
    assert_eq!(color("border: 1px solid; color: #0000ff"), blue());
    assert_eq!(color("border: 1px solid #00ff00"), green());
    assert_eq!(
        color("border: 1px solid #00ff00; border-color: currentColor"),
        red()
    );
}

#[test]
fn border_sides_and_corners_are_independent() {
    let css = "border: 1px solid #ff0000; \
        border-bottom-width: 0; \
        border-left: 3px solid #0000ff; \
        border-top-color: #00ff00; \
        border-right-style: none; \
        border-radius: 2px 4px 0 0; \
        border-bottom-left-radius: 5px";
    let border = common(&[], "Layout", css).border;
    assert_eq!(
        border.width,
        Sides {
            top: 1.ppx(),
            right: 0.ppx(),
            bottom: 0.ppx(),
            left: 3.ppx(),
        }
    );
    assert_eq!(
        border.color,
        Sides {
            top: green(),
            right: red(),
            bottom: red(),
            left: blue(),
        }
    );
    assert_eq!(
        border.radius,
        Corners {
            top_left: 2.ppx(),
            top_right: 4.ppx(),
            bottom_right: 0.ppx(),
            bottom_left: 5.ppx(),
        }
    );
    assert!(!border.is_uniform());
    assert!(!border.is_empty());
}

#[test]
fn border_side_needs_its_own_style() {
    let width = |css| common(&[], "Layout", css).border.width;
    assert_eq!(
        width("border-top-width: 5px; border-bottom: 5px solid"),
        Sides {
            top: 0.ppx(),
            right: 0.ppx(),
            bottom: 5.ppx(),
            left: 0.ppx(),
        }
    );
    // A side with a style and without a width has the default width.
    assert_eq!(
        width("border-left-style: solid"),
        Sides {
            top: 0.ppx(),
            right: 0.ppx(),
            bottom: 0.ppx(),
            left: 3.ppx(),
        }
    );
}

#[test]
fn uniform_and_empty_borders() {
    let border = |css| common(&[], "Layout", css).border;
    assert!(border("").is_uniform());
    assert!(border("").is_empty());
    assert!(border("border: 1px solid; border-radius: 2px").is_uniform());
    assert!(!border("border: 1px solid").is_empty());
    assert!(!border("border: 1px solid; border-top-width: 2px").is_uniform());
    assert!(!border("border: 1px solid; border-top-color: #ff0000").is_uniform());
    assert!(!border("border: 1px solid; border-top-left-radius: 2px").is_uniform());
    assert!(!border("border-bottom: 1px solid").is_empty());
    assert_eq!(Sides::all(1).to_array(), [1, 1, 1, 1]);
}

#[test]
fn only_border_widths_affect_layout() {
    let old = common(&[], "Layout", "border: 1px solid #ff0000");
    let same_layout = [
        "border: 1px solid #00ff00",
        "border: 1px solid #ff0000; border-left-color: #00ff00",
        "border: 1px solid #ff0000; border-radius: 2px",
        "border: 1px solid #ff0000; border-top-right-radius: 2px",
    ];
    for css in same_layout {
        assert!(!common(&[], "Layout", css).affects_layout(&old), "{css}");
    }
    for side in ["top", "right", "bottom", "left"] {
        let css = format!("border: 1px solid #ff0000; border-{side}-width: 2px");
        assert!(common(&[], "Layout", &css).affects_layout(&old), "{css}");
        let css = format!("border: 1px solid #ff0000; border-{side}-style: none");
        assert!(common(&[], "Layout", &css).affects_layout(&old), "{css}");
    }
}

#[test]
fn min_values_default_to_normal_values() {
    let css = "padding: 1px 2px; gap: 3px 4px; width: 5px; height: 6px";
    let style = common(&[], "Layout", css);
    assert_eq!(style.min_padding, style.padding);
    assert_eq!(style.min_padding, padding(1, 2, 1, 2));
    assert_eq!(style.min_gap, style.gap);
    assert_eq!(style.min_gap, gap(3, 4));
    let style = item(&[], "Layout", css);
    assert_eq!(style.min_width, Some(5.ppx()));
    assert_eq!(style.min_height, Some(6.ppx()));
}

#[test]
fn min_rules_change_min_values() {
    let sources = [
        "Layout { padding: 10px; gap: 20px; width: 30px; height: 40px } \
        Layout:min { padding-left: 1px; padding-top: 0; row-gap: 2px; width: 3px; height: unset }",
    ];
    let style = common(&sources, "Window Layout", "");
    assert_eq!(style.padding, padding(10, 10, 10, 10));
    assert_eq!(style.min_padding, padding(0, 10, 10, 1));
    assert_eq!(style.gap, gap(20, 20));
    assert_eq!(style.min_gap, gap(2, 20));
    let style = item(&sources, "Window Layout", "");
    assert_eq!(style.width, Some(30.ppx()));
    assert_eq!(style.min_width, Some(3.ppx()));
    assert_eq!(style.height, Some(40.ppx()));
    assert_eq!(style.min_height, None);
}

#[test]
fn min_rules_do_not_change_other_values() {
    let sources = ["Layout:min { \
        background: #ff0000; \
        border: 1px solid; \
        text-align: right; \
        grid-auto-flow: column; \
        left: 5px; \
        position: absolute; \
        grid-row-start: 2; \
        color: #00ff00 \
    }"];
    let styles = styles(&sources, "Layout", "", None);
    assert_eq!(styles.inherited(), &InheritedStyle::default());
    assert_eq!(styles.item, ItemStyle::default());
    assert_eq!(styles.common, common(&[], "Layout", ""));
}

#[test]
fn min_values_use_em() {
    let sources = ["Layout { font-size: 10px } Layout:min { padding: 1em; width: 2em }"];
    let style = common(&sources, "Layout", "");
    assert_eq!(style.min_padding, padding(10, 10, 10, 10));
    assert_eq!(style.padding, Padding::default());
    assert_eq!(item(&sources, "Layout", "").min_width, Some(20.ppx()));
}

#[test]
fn left_and_top_need_absolute_position() {
    let position = |css| {
        let item = item(&[], "Layout", css);
        (item.position, item.left.to_i32(), item.top.to_i32())
    };
    assert_eq!(position("left: 5px; top: 6px"), (Position::Static, 0, 0));
    assert_eq!(
        position("left: 5px; top: 6px; position: static"),
        (Position::Static, 0, 0)
    );
    assert_eq!(
        position("left: 5px; top: 6px; position: absolute"),
        (Position::Absolute, 5, 6)
    );
    assert_eq!(position("position: absolute"), (Position::Absolute, 0, 0));
    assert_eq!(
        position("position: absolute; top: -2px"),
        (Position::Absolute, 0, -2)
    );
    assert_eq!(
        position("position: absolute; left: 1em; font-size: 10px"),
        (Position::Absolute, 10, 0)
    );
    assert_eq!(
        position("position: absolute; position: unset; left: 5px"),
        (Position::Static, 0, 0)
    );
}

// Other types.

#[test]
fn text_style() {
    let sources = ["\
        ::selection { color: #ff0000; background: #00ff00 } \
        Text { width: 5px; padding: 3px; background: #0000ff; content: url('a.png') }"];
    assert_eq!(
        text(&sources, "Window Text", "height: 6px"),
        TextStyle {
            selection_color: Some(red()),
            selection_background: Some(green()),
        }
    );
    assert_eq!(
        text(&[], "Text", ""),
        TextStyle {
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
        background: #0000ff; \
    }"];
    assert_eq!(
        image(&sources, "Window Image", "font-size: 20px"),
        ImageStyle {
            content: Some(StyleUrl::new("icons/ok.png")),
        }
    );
    assert_eq!(
        image(&sources, "Window Image", "content: unset").content,
        None
    );
    assert_eq!(image(&[], "Image", ""), ImageStyle { content: None });
}

// Type erasure.

#[test]
fn dyn_eq_compares_type_and_value() {
    let computed = |sources: &[&str], chain, computer| {
        styles(sources, chain, "", Some(computer)).computed.unwrap()
    };
    let first = computed(
        &["Text::selection { color: #ff0000 }"],
        "Text",
        TextStyle::compute,
    );
    let same = computed(
        &["::selection { color: #ff0000 }"],
        "Window Text",
        TextStyle::compute,
    );
    let other = computed(
        &["Text::selection { color: #00ff00 }"],
        "Text",
        TextStyle::compute,
    );
    assert!(first.dyn_eq(&*same));
    assert!(same.dyn_eq(&*first));
    assert!(!first.dyn_eq(&*other));

    // Styles of different types are never equal.
    let text = computed(&[], "Text", TextStyle::compute);
    let image = computed(&[], "Image", ImageStyle::compute);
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
    assert!(style.downcast_ref::<ImageStyle>().is_none());
}

#[test]
fn style_change_gives_access_to_all_styles() {
    let styles = styles(
        &["Text::selection { color: #ff0000 }"],
        "Text",
        "width: 5px; padding: 2px",
        Some(TextStyle::compute),
    );
    let change = WidgetStyle::new(
        styles.inherited(),
        styles.computed.as_deref(),
        &styles.item,
        &styles.common,
    );
    assert_eq!(change.inherited(), styles.inherited());
    assert!(change.computed().is_some());
    assert_eq!(
        change.style::<TextStyle>().unwrap().selection_color,
        Some(red())
    );
    assert!(change.style::<ImageStyle>().is_none());
    assert_eq!(change.item().width, Some(5.ppx()));
    assert_eq!(change.common().padding, padding(2, 2, 2, 2));

    let change = WidgetStyle::new(styles.inherited(), None, &styles.item, &styles.common);
    assert!(change.computed().is_none());
    assert!(change.style::<TextStyle>().is_none());
}

// Widgets.

/// Returns the name of the type of the style that the computer produces.
fn style_type(computer: Option<StyleComputer>) -> Option<&'static str> {
    let style = styles(&[], "Any", "", Some(computer?)).computed.unwrap();
    let name = if style.downcast_ref::<TextStyle>().is_some() {
        "TextStyle"
    } else if style.downcast_ref::<ImageStyle>().is_some() {
        "ImageStyle"
    } else {
        panic!("unexpected type of style: {style:?}");
    };
    Some(name)
}

#[test]
fn widgets_with_specific_styles_have_style_computers() {
    assert_eq!(
        style_type(Text::new().with_text("a").style_computer()),
        Some("TextStyle")
    );
    assert_eq!(
        style_type(Image::new(test_pixmap()).style_computer()),
        Some("ImageStyle")
    );
    // Type-erased widgets.
    assert_eq!(
        style_type(Text::new().with_text("a").arc().style_computer()),
        Some("TextStyle")
    );
    assert_eq!(
        style_type(Image::new(test_pixmap()).boxed().style_computer()),
        Some("ImageStyle")
    );
}

#[test]
fn other_widgets_do_not_have_style_computers() {
    assert_eq!(style_type(Block::new().style_computer()), None);
    assert_eq!(style_type(Window::new("a").style_computer()), None);
    assert_eq!(style_type(Button::new("a").style_computer()), None);
    assert_eq!(style_type(TextInput::new().style_computer()), None);
}
