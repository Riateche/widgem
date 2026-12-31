use {
    super::*,
    crate::{
        style::values::{EmSuffix, LinearGradient, RelativePoint},
        types::LpxSuffix,
    },
    tiny_skia::GradientStop,
    tracing_test::traced_test,
};

/// Parses an inline style that consists of valid non-important declarations.
fn values(css: &str) -> Vec<(Property, Value)> {
    let mut output = Vec::new();
    for parsed in parse_inline(css).unwrap() {
        let ParsedProperty::Declarations(declarations) = parsed else {
            panic!("expected declarations, got {parsed:?}");
        };
        for declaration in declarations {
            assert!(!declaration.important);
            output.push((declaration.property, declaration.value));
        }
    }
    output
}

/// Parses an inline style that consists of a single valid non-important declaration.
fn value(css: &str) -> (Property, Value) {
    let values = values(css);
    assert_eq!(values.len(), 1, "{values:?}");
    values.into_iter().next().unwrap()
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

fn px(value: f32) -> Value {
    Value::Length(Length::Px(value.lpx()))
}

fn em(value: f32) -> Value {
    Value::Length(Length::Em(value.em()))
}

fn variables(css: &str) -> Variables {
    let mut variables = Variables::new();
    for parsed in parse_inline(css).unwrap() {
        let ParsedProperty::Variable { name, value } = parsed else {
            panic!("expected variable, got {parsed:?}");
        };
        variables.set(name, value);
    }
    variables
}

/// Parses an inline style that consists of a single property with `var()`
/// and resolves it using variables defined in `variables_css`.
fn resolve(css: &str, variables_css: &str) -> Result<Vec<(Property, Value)>> {
    let parsed = parse_inline(css).unwrap();
    assert_eq!(parsed.len(), 1, "{parsed:?}");
    let ParsedProperty::Deferred(deferred) = &parsed[0] else {
        panic!("expected deferred property, got {parsed:?}");
    };
    let variables = variables(variables_css);
    let declarations = deferred.resolve(&variables.lookup())?;
    Ok(declarations
        .into_iter()
        .map(|declaration| (declaration.property, declaration.value))
        .collect())
}

#[test]
fn color() {
    assert_eq!(
        value("color: #ff8000"),
        (Property::Color, Value::Color(rgb(255, 128, 0)))
    );
    assert_eq!(
        value("color: rgb(1, 2, 3)"),
        (Property::Color, Value::Color(rgb(1, 2, 3)))
    );
    assert_eq!(
        value("color: red"),
        (Property::Color, Value::Color(rgb(255, 0, 0)))
    );
}

#[test]
fn font_size_and_line_height() {
    assert_eq!(value("font-size: 13px"), (Property::FontSize, px(13.0)));
    assert_eq!(
        value("line-height: 18px"),
        (
            Property::LineHeight,
            Value::LineHeight(LineHeight::Length(Length::Px(18.0.lpx())))
        )
    );
    assert_eq!(
        value("line-height: 1.5em"),
        (
            Property::LineHeight,
            Value::LineHeight(LineHeight::Length(Length::Em(1.5.em())))
        )
    );
    assert_eq!(
        value("line-height: 1.5"),
        (
            Property::LineHeight,
            Value::LineHeight(LineHeight::Number(1.5))
        )
    );
    assert_eq!(
        value("line-height: 150%"),
        (
            Property::LineHeight,
            Value::LineHeight(LineHeight::Number(1.5))
        )
    );
    assert_eq!(
        value("line-height: normal"),
        (Property::LineHeight, Value::LineHeight(LineHeight::Normal))
    );
}

#[test]
fn font_sets_font_size_and_line_height() {
    assert_eq!(
        values("font: 20px sans-serif"),
        [
            (Property::FontSize, px(20.0)),
            (Property::LineHeight, Value::LineHeight(LineHeight::Normal)),
        ]
    );
    assert_eq!(
        values("font: bold 15px/2 'Some Font', serif"),
        [
            (Property::FontSize, px(15.0)),
            (
                Property::LineHeight,
                Value::LineHeight(LineHeight::Number(2.0))
            ),
        ]
    );
}

#[test]
fn display() {
    assert_eq!(
        value("display: none"),
        (Property::Display, Value::DisplayNone)
    );
    assert_eq!(value("display: unset"), (Property::Display, Value::Unset));
}

#[test]
fn background() {
    let color = Value::Background(Background::Color(rgb(1, 2, 3)));
    assert_eq!(
        value("background-color: #010203"),
        (Property::Background, color.clone())
    );
    assert_eq!(
        value("background: #010203"),
        (Property::Background, color.clone())
    );

    let gradient = |start, end| {
        Value::Background(Background::LinearGradient(LinearGradient {
            start,
            end,
            stops: vec![
                GradientStop::new(0.0, rgb(255, 255, 255)),
                GradientStop::new(1.0, rgb(0, 0, 0)),
            ],
        }))
    };
    assert_eq!(
        value("background: linear-gradient(#ffffff 0%, #000000 100%)"),
        (
            Property::Background,
            gradient(RelativePoint::new(0.0, 0.0), RelativePoint::new(0.0, 1.0))
        )
    );
    assert_eq!(
        value("background: linear-gradient(to right, #ffffff 0%, #000000 100%)"),
        (
            Property::Background,
            gradient(RelativePoint::new(0.0, 0.0), RelativePoint::new(1.0, 0.0))
        )
    );
    assert_eq!(
        value("background: linear-gradient(to top left, #ffffff 0%, #000000 100%)"),
        (
            Property::Background,
            gradient(RelativePoint::new(1.0, 1.0), RelativePoint::new(0.0, 0.0))
        )
    );
}

#[test]
fn padding() {
    assert_eq!(
        values("padding: 1px 2em"),
        [
            (Property::PaddingTop, px(1.0)),
            (Property::PaddingRight, em(2.0)),
            (Property::PaddingBottom, px(1.0)),
            (Property::PaddingLeft, em(2.0)),
        ]
    );
    assert_eq!(
        values("padding: 1px 2px 3px 4px"),
        [
            (Property::PaddingTop, px(1.0)),
            (Property::PaddingRight, px(2.0)),
            (Property::PaddingBottom, px(3.0)),
            (Property::PaddingLeft, px(4.0)),
        ]
    );
    assert_eq!(
        values("padding: 0"),
        [
            (Property::PaddingTop, px(0.0)),
            (Property::PaddingRight, px(0.0)),
            (Property::PaddingBottom, px(0.0)),
            (Property::PaddingLeft, px(0.0)),
        ]
    );
    assert_eq!(value("padding-top: 1px"), (Property::PaddingTop, px(1.0)));
    assert_eq!(
        value("padding-right: 2px"),
        (Property::PaddingRight, px(2.0))
    );
    assert_eq!(
        value("padding-bottom: 3px"),
        (Property::PaddingBottom, px(3.0))
    );
    assert_eq!(value("padding-left: 4em"), (Property::PaddingLeft, em(4.0)));
}

/// The properties with the same value, in the order of the properties.
fn all(properties: [Property; 4], value: Value) -> Vec<(Property, Value)> {
    properties
        .into_iter()
        .map(|property| (property, value.clone()))
        .collect()
}

/// The widths, the styles and the colors of all sides of a border.
fn border_of(width: Value, style: Value, color: Value) -> Vec<(Property, Value)> {
    [
        all(BORDER_WIDTHS, width),
        all(BORDER_STYLES, style),
        all(BORDER_COLORS, color),
    ]
    .concat()
}

fn solid() -> Value {
    Value::BorderStyle(BorderStyle::Solid)
}

#[test]
fn border() {
    assert_eq!(
        values("border: 1px solid #ffffff"),
        border_of(px(1.0), solid(), Value::Color(rgb(255, 255, 255)))
    );
    // Without an explicit color, the border has the text color.
    assert_eq!(
        values("border: 2px solid"),
        border_of(px(2.0), solid(), Value::Unset)
    );
    assert_eq!(values("border-width: 3px"), all(BORDER_WIDTHS, px(3.0)));
    assert_eq!(
        values("border-style: none"),
        all(BORDER_STYLES, Value::BorderStyle(BorderStyle::None))
    );
    assert_eq!(
        values("border-color: #010203"),
        all(BORDER_COLORS, Value::Color(rgb(1, 2, 3)))
    );
    assert_eq!(values("border-radius: 4px"), all(BORDER_RADII, px(4.0)));
}

#[test]
fn border_with_different_sides() {
    assert_eq!(
        values("border-width: 1px 2px"),
        [
            (Property::BorderTopWidth, px(1.0)),
            (Property::BorderRightWidth, px(2.0)),
            (Property::BorderBottomWidth, px(1.0)),
            (Property::BorderLeftWidth, px(2.0)),
        ]
    );
    assert_eq!(
        values("border-width: 1px 2px 3px 4px"),
        [
            (Property::BorderTopWidth, px(1.0)),
            (Property::BorderRightWidth, px(2.0)),
            (Property::BorderBottomWidth, px(3.0)),
            (Property::BorderLeftWidth, px(4.0)),
        ]
    );
    assert_eq!(
        values("border-style: solid none"),
        [
            (Property::BorderTopStyle, solid()),
            (
                Property::BorderRightStyle,
                Value::BorderStyle(BorderStyle::None)
            ),
            (Property::BorderBottomStyle, solid()),
            (
                Property::BorderLeftStyle,
                Value::BorderStyle(BorderStyle::None)
            ),
        ]
    );
    assert_eq!(
        values("border-color: #010203 #040506 currentColor"),
        [
            (Property::BorderTopColor, Value::Color(rgb(1, 2, 3))),
            (Property::BorderRightColor, Value::Color(rgb(4, 5, 6))),
            (Property::BorderBottomColor, Value::Unset),
            (Property::BorderLeftColor, Value::Color(rgb(4, 5, 6))),
        ]
    );
}

#[test]
fn border_side() {
    assert_eq!(
        values("border-top: 1px solid #010203"),
        [
            (Property::BorderTopWidth, px(1.0)),
            (Property::BorderTopStyle, solid()),
            (Property::BorderTopColor, Value::Color(rgb(1, 2, 3))),
        ]
    );
    assert_eq!(
        values("border-right: 2px solid"),
        [
            (Property::BorderRightWidth, px(2.0)),
            (Property::BorderRightStyle, solid()),
            (Property::BorderRightColor, Value::Unset),
        ]
    );
    assert_eq!(
        values("border-bottom: 1em solid #010203"),
        [
            (Property::BorderBottomWidth, em(1.0)),
            (Property::BorderBottomStyle, solid()),
            (Property::BorderBottomColor, Value::Color(rgb(1, 2, 3))),
        ]
    );
    assert_eq!(
        values("border-left: 4px none #010203"),
        [
            (Property::BorderLeftWidth, px(4.0)),
            (
                Property::BorderLeftStyle,
                Value::BorderStyle(BorderStyle::None)
            ),
            (Property::BorderLeftColor, Value::Color(rgb(1, 2, 3))),
        ]
    );
}

#[test]
fn border_side_properties() {
    assert_eq!(
        value("border-top-width: 1px"),
        (Property::BorderTopWidth, px(1.0))
    );
    assert_eq!(
        value("border-right-width: 2px"),
        (Property::BorderRightWidth, px(2.0))
    );
    assert_eq!(
        value("border-bottom-width: 0"),
        (Property::BorderBottomWidth, px(0.0))
    );
    assert_eq!(
        value("border-left-width: 4em"),
        (Property::BorderLeftWidth, em(4.0))
    );
    assert_eq!(
        value("border-top-style: solid"),
        (Property::BorderTopStyle, solid())
    );
    assert_eq!(
        value("border-right-style: solid"),
        (Property::BorderRightStyle, solid())
    );
    assert_eq!(
        value("border-bottom-style: none"),
        (
            Property::BorderBottomStyle,
            Value::BorderStyle(BorderStyle::None)
        )
    );
    assert_eq!(
        value("border-left-style: solid"),
        (Property::BorderLeftStyle, solid())
    );
    assert_eq!(
        value("border-top-color: #010203"),
        (Property::BorderTopColor, Value::Color(rgb(1, 2, 3)))
    );
    assert_eq!(
        value("border-right-color: #010203"),
        (Property::BorderRightColor, Value::Color(rgb(1, 2, 3)))
    );
    assert_eq!(
        value("border-bottom-color: currentColor"),
        (Property::BorderBottomColor, Value::Unset)
    );
    assert_eq!(
        value("border-left-color: #010203"),
        (Property::BorderLeftColor, Value::Color(rgb(1, 2, 3)))
    );
}

#[test]
fn border_radius_of_corners() {
    assert_eq!(
        values("border-radius: 1px 2px 3px 4px"),
        [
            (Property::BorderTopLeftRadius, px(1.0)),
            (Property::BorderTopRightRadius, px(2.0)),
            (Property::BorderBottomRightRadius, px(3.0)),
            (Property::BorderBottomLeftRadius, px(4.0)),
        ]
    );
    assert_eq!(
        values("border-radius: 2px 2px 0 0"),
        [
            (Property::BorderTopLeftRadius, px(2.0)),
            (Property::BorderTopRightRadius, px(2.0)),
            (Property::BorderBottomRightRadius, px(0.0)),
            (Property::BorderBottomLeftRadius, px(0.0)),
        ]
    );
    assert_eq!(
        value("border-top-left-radius: 1px"),
        (Property::BorderTopLeftRadius, px(1.0))
    );
    assert_eq!(
        value("border-top-right-radius: 2em"),
        (Property::BorderTopRightRadius, em(2.0))
    );
    assert_eq!(
        value("border-bottom-right-radius: 3px"),
        (Property::BorderBottomRightRadius, px(3.0))
    );
    assert_eq!(
        value("border-bottom-left-radius: 4px"),
        (Property::BorderBottomLeftRadius, px(4.0))
    );
}

#[test]
#[traced_test]
fn unsupported_border_is_ignored() {
    assert_eq!(parse_inline("border-radius: 1px / 2px").unwrap(), []);
    assert!(logs_contain(
        "ignored CSS property `border-radius`: elliptical border radius is not supported"
    ));
    assert_eq!(parse_inline("border-top-left-radius: 1px 2px").unwrap(), []);
    assert_eq!(parse_inline("border-style: dashed").unwrap(), []);
    assert_eq!(parse_inline("border-left-style: dotted").unwrap(), []);
    assert_eq!(parse_inline("border-width: thin").unwrap(), []);
    // One unsupported side makes the whole property ignored.
    assert_eq!(parse_inline("border-style: solid dashed").unwrap(), []);
}

#[test]
fn gap() {
    assert_eq!(
        values("gap: 1px 2em"),
        [(Property::RowGap, px(1.0)), (Property::ColumnGap, em(2.0))]
    );
    assert_eq!(
        values("gap: 3px"),
        [(Property::RowGap, px(3.0)), (Property::ColumnGap, px(3.0))]
    );
    assert_eq!(value("row-gap: 4px"), (Property::RowGap, px(4.0)));
    assert_eq!(value("column-gap: 5px"), (Property::ColumnGap, px(5.0)));
}

#[test]
fn alignment() {
    assert_eq!(
        value("text-align: start"),
        (Property::TextAlign, Value::Alignment(Alignment::Start))
    );
    assert_eq!(
        value("text-align: center"),
        (Property::TextAlign, Value::Alignment(Alignment::Middle))
    );
    assert_eq!(
        value("text-align: end"),
        (Property::TextAlign, Value::Alignment(Alignment::End))
    );
    assert_eq!(
        value("vertical-align: top"),
        (Property::VerticalAlign, Value::Alignment(Alignment::Start))
    );
    assert_eq!(
        value("vertical-align: middle"),
        (Property::VerticalAlign, Value::Alignment(Alignment::Middle))
    );
    assert_eq!(
        value("vertical-align: bottom"),
        (Property::VerticalAlign, Value::Alignment(Alignment::End))
    );
}

#[test]
fn layout_flags() {
    assert_eq!(
        value("border-collapse: collapse"),
        (Property::BorderCollapse, Value::Bool(true))
    );
    assert_eq!(
        value("border-collapse: separate"),
        (Property::BorderCollapse, Value::Bool(false))
    );
    assert_eq!(
        value("layout-ignores-border: true"),
        (Property::LayoutIgnoresBorder, Value::Bool(true))
    );
    assert_eq!(
        value("layout-ignores-border: false"),
        (Property::LayoutIgnoresBorder, Value::Bool(false))
    );
}

#[test]
fn size() {
    assert_eq!(value("width: 10px"), (Property::Width, px(10.0)));
    assert_eq!(value("height: 6.5em"), (Property::Height, em(6.5)));
    assert_eq!(value("width: auto"), (Property::Width, Value::Unset));
    assert_eq!(value("height: unset"), (Property::Height, Value::Unset));
}

#[test]
fn zoom() {
    assert_eq!(value("zoom: 150%"), (Property::Zoom, Value::Number(1.5)));
    assert_eq!(value("zoom: 1.5"), (Property::Zoom, Value::Number(1.5)));
    assert_eq!(value("zoom: 2"), (Property::Zoom, Value::Number(2.0)));
    assert_eq!(value("zoom: unset"), (Property::Zoom, Value::Unset));
}

#[test]
fn grid() {
    assert_eq!(
        value("grid-row-start: 2"),
        (Property::GridRowStart, Value::Integer(2))
    );
    assert_eq!(
        value("grid-row-end: 3"),
        (Property::GridRowEnd, Value::Integer(3))
    );
    assert_eq!(
        value("grid-column-start: 4"),
        (Property::GridColumnStart, Value::Integer(4))
    );
    assert_eq!(
        value("grid-column-end: -1"),
        (Property::GridColumnEnd, Value::Integer(-1))
    );
    assert_eq!(
        value("grid-row-start: auto"),
        (Property::GridRowStart, Value::Unset)
    );
}

#[test]
fn size_policy() {
    assert_eq!(
        value("size-policy-x: fixed"),
        (Property::SizePolicyX, Value::SizePolicy(SizePolicy::Fixed))
    );
    assert_eq!(
        value("size-policy-y: expanding"),
        (
            Property::SizePolicyY,
            Value::SizePolicy(SizePolicy::Expanding)
        )
    );
}

#[test]
fn align_self() {
    for (css, alignment) in [
        ("align-self: start", Alignment::Start),
        ("align-self: center", Alignment::Middle),
        ("align-self: end", Alignment::End),
    ] {
        assert_eq!(
            value(css),
            (Property::AlignSelf, Value::Alignment(alignment)),
            "{css}"
        );
    }
    assert_eq!(
        value("align-self: auto"),
        (Property::AlignSelf, Value::Unset)
    );
    assert_eq!(
        value("align-self: unset"),
        (Property::AlignSelf, Value::Unset)
    );
}

#[test]
fn position() {
    assert_eq!(
        value("position: absolute"),
        (Property::Position, Value::Position(Position::Absolute))
    );
    assert_eq!(
        value("position: static"),
        (Property::Position, Value::Position(Position::Static))
    );
    assert_eq!(value("left: 5px"), (Property::Left, px(5.0)));
    assert_eq!(value("top: -1.5em"), (Property::Top, em(-1.5)));
    assert_eq!(value("left: auto"), (Property::Left, Value::Unset));
}

#[test]
fn grid_auto_flow() {
    assert_eq!(
        value("grid-auto-flow: row"),
        (
            Property::GridAutoFlow,
            Value::GridAutoFlow(GridAutoFlow::Row)
        )
    );
    assert_eq!(
        value("grid-auto-flow: column"),
        (
            Property::GridAutoFlow,
            Value::GridAutoFlow(GridAutoFlow::Column)
        )
    );
    assert_eq!(
        value("grid-auto-flow: unset"),
        (Property::GridAutoFlow, Value::Unset)
    );
}

#[test]
fn content() {
    assert_eq!(
        value("content: url('icons/a.svg')"),
        (Property::Content, Value::Url(StyleUrl::new("icons/a.svg")))
    );
}

#[test]
fn unset_shorthand_resets_all_its_properties() {
    assert_eq!(
        values("padding: unset"),
        [
            (Property::PaddingTop, Value::Unset),
            (Property::PaddingRight, Value::Unset),
            (Property::PaddingBottom, Value::Unset),
            (Property::PaddingLeft, Value::Unset),
        ]
    );
    assert_eq!(
        values("border: unset"),
        border_of(Value::Unset, Value::Unset, Value::Unset)
    );
    assert_eq!(
        values("border-bottom: unset"),
        [
            (Property::BorderBottomWidth, Value::Unset),
            (Property::BorderBottomStyle, Value::Unset),
            (Property::BorderBottomColor, Value::Unset),
        ]
    );
    assert_eq!(
        values("border-radius: unset"),
        all(BORDER_RADII, Value::Unset)
    );
    assert_eq!(
        value("border-top-left-radius: unset"),
        (Property::BorderTopLeftRadius, Value::Unset)
    );
}

#[test]
fn multiple_properties_keep_order() {
    assert_eq!(
        values("width: 1px; color: #000000; width: 2px"),
        [
            (Property::Width, px(1.0)),
            (Property::Color, Value::Color(rgb(0, 0, 0))),
            (Property::Width, px(2.0)),
        ]
    );
}

#[test]
fn important() {
    let parsed = parse_inline("width: 1px; padding: 2px !important; height: 3px").unwrap();
    let declarations: Vec<_> = parsed
        .into_iter()
        .flat_map(|parsed| match parsed {
            ParsedProperty::Declarations(declarations) => declarations,
            other => panic!("unexpected {other:?}"),
        })
        .map(|declaration| (declaration.property, declaration.important))
        .collect();
    // Important declarations are listed after normal ones.
    assert_eq!(
        declarations,
        [
            (Property::Width, false),
            (Property::Height, false),
            (Property::PaddingTop, true),
            (Property::PaddingRight, true),
            (Property::PaddingBottom, true),
            (Property::PaddingLeft, true),
        ]
    );
}

#[test]
#[traced_test]
fn unsupported_properties_and_values_are_ignored() {
    assert_eq!(parse_inline("width: banana").unwrap(), []);
    assert!(logs_contain(
        "ignored CSS property `width`: unsupported value"
    ));
    assert_eq!(parse_inline("float: left").unwrap(), []);
    assert!(logs_contain(
        "ignored CSS property `float`: unsupported property"
    ));
    assert_eq!(parse_inline("frobnicate: 1").unwrap(), []);
    assert!(logs_contain(
        "ignored CSS property `frobnicate`: unsupported property"
    ));

    for css in [
        "width: 50%",
        "width: 1rem",
        "width: calc(1px + 1em)",
        "font-size: 1.5em",
        "font-size: 120%",
        "font-size: large",
        "width: min-content",
        "padding: auto",
        "color: currentColor",
        "color: lab(50% 40 59.5)",
        "display: block",
        "position: relative",
        "position: fixed",
        "grid-auto-flow: dense",
        "grid-auto-flow: column dense",
        "grid-auto-flow: diagonal",
        "text-align: justify",
        "vertical-align: baseline",
        "align-self: stretch",
        "align-self: baseline",
        "align-self: flex-start",
        "align-self: safe center",
        "align-self: middle",
        "background: url('a.png')",
        "background: linear-gradient(45deg, #ffffff 0%, #000000 100%)",
        "background: linear-gradient(#ffffff, #000000)",
        "background: radial-gradient(#ffffff 0%, #000000 100%)",
        "border-width: thin",
        "grid-row-start: span 2",
        "grid-row-start: header",
        "zoom: 0",
        "zoom: -50%",
        "zoom: big",
        "zoom: 1 2",
        "content: 'text'",
        "border-collapse: maybe",
        "layout-ignores-border: 1",
        "size-policy-x: huge",
    ] {
        assert_eq!(parse_inline(css).unwrap(), [], "{css}");
    }
}

#[test]
fn one_invalid_property_does_not_affect_others() {
    assert_eq!(
        values("width: banana; height: 2px"),
        [(Property::Height, px(2.0))]
    );
}

#[test]
fn variable_definition() {
    let parsed = parse_inline("--main-color: #ff0000").unwrap();
    assert_eq!(parsed.len(), 1);
    let ParsedProperty::Variable { name, .. } = &parsed[0] else {
        panic!("expected variable, got {parsed:?}");
    };
    assert_eq!(name, "--main-color");
}

#[test]
fn variable_in_typed_property() {
    assert_eq!(
        resolve("width: var(--w)", "--w: 12px").unwrap(),
        [(Property::Width, px(12.0))]
    );
    assert_eq!(
        resolve("color: var(--fg)", "--fg: #010203").unwrap(),
        [(Property::Color, Value::Color(rgb(1, 2, 3)))]
    );
}

#[test]
fn variable_in_shorthand() {
    assert_eq!(
        resolve("padding: var(--y) var(--x)", "--x: 2px; --y: 1em").unwrap(),
        [
            (Property::PaddingTop, em(1.0)),
            (Property::PaddingRight, px(2.0)),
            (Property::PaddingBottom, em(1.0)),
            (Property::PaddingLeft, px(2.0)),
        ]
    );
    assert_eq!(
        resolve("border: 1px solid var(--c)", "--c: #010203").unwrap(),
        border_of(px(1.0), solid(), Value::Color(rgb(1, 2, 3)))
    );
    assert_eq!(
        resolve("border-bottom: 1px solid var(--c)", "--c: #010203").unwrap(),
        [
            (Property::BorderBottomWidth, px(1.0)),
            (Property::BorderBottomStyle, solid()),
            (Property::BorderBottomColor, Value::Color(rgb(1, 2, 3))),
        ]
    );
    assert_eq!(
        resolve("border-bottom-color: var(--c)", "--c: #010203").unwrap(),
        [(Property::BorderBottomColor, Value::Color(rgb(1, 2, 3)))]
    );
}

#[test]
fn variable_in_function() {
    assert_eq!(
        resolve(
            "background: linear-gradient(var(--from) 0%, var(--to) 100%)",
            "--from: #ffffff; --to: #000000"
        )
        .unwrap(),
        [(
            Property::Background,
            Value::Background(Background::LinearGradient(LinearGradient {
                start: RelativePoint::new(0.0, 0.0),
                end: RelativePoint::new(0.0, 1.0),
                stops: vec![
                    GradientStop::new(0.0, rgb(255, 255, 255)),
                    GradientStop::new(1.0, rgb(0, 0, 0)),
                ],
            }))
        )]
    );
}

#[test]
fn variable_in_custom_property() {
    assert_eq!(
        resolve("zoom: var(--z)", "--z: 150%").unwrap(),
        [(Property::Zoom, Value::Number(1.5))]
    );
    assert_eq!(
        resolve("size-policy-x: var(--policy)", "--policy: fixed").unwrap(),
        [(Property::SizePolicyX, Value::SizePolicy(SizePolicy::Fixed))]
    );
}

#[test]
fn variable_referencing_another_variable() {
    assert_eq!(
        resolve("width: var(--a)", "--a: var(--b); --b: 7px").unwrap(),
        [(Property::Width, px(7.0))]
    );
}

#[test]
fn variable_fallback() {
    assert_eq!(
        resolve("width: var(--missing, 3px)", "").unwrap(),
        [(Property::Width, px(3.0))]
    );
    // The fallback is not used if the variable is defined.
    assert_eq!(
        resolve("width: var(--w, 3px)", "--w: 4px").unwrap(),
        [(Property::Width, px(4.0))]
    );
}

#[test]
fn variable_resolving_to_unset() {
    assert_eq!(
        resolve("width: var(--w)", "--w: unset").unwrap(),
        [(Property::Width, Value::Unset)]
    );
}

#[test]
fn undefined_or_invalid_variable_fails() {
    assert!(resolve("width: var(--missing)", "").is_err());
    assert!(resolve("zoom: var(--missing)", "").is_err());
    assert!(resolve("width: var(--w)", "--w: banana").is_err());
    assert!(resolve("zoom: var(--z)", "--z: banana").is_err());
    assert!(resolve("width: var(--a)", "--a: var(--a)").is_err());
}

#[test]
fn important_is_preserved_in_deferred_property() {
    let parsed = parse_inline("width: var(--w) !important").unwrap();
    let ParsedProperty::Deferred(deferred) = &parsed[0] else {
        panic!("expected deferred property, got {parsed:?}");
    };
    let declarations = deferred.resolve(&variables("--w: 1px").lookup()).unwrap();
    assert_eq!(
        declarations,
        [Declaration {
            property: Property::Width,
            value: px(1.0),
            important: true
        }]
    );
}

#[test]
#[traced_test]
fn unsupported_property_with_variable_is_ignored() {
    assert_eq!(parse_inline("float: var(--f)").unwrap(), []);
    assert_eq!(parse_inline("frobnicate: var(--f)").unwrap(), []);
}

#[test]
fn variables_can_be_redefined() {
    let mut variables = variables("--w: 1px");
    let parsed = parse_inline("--w: 2px").unwrap();
    let ParsedProperty::Variable { name, value } = parsed.into_iter().next().unwrap() else {
        panic!("expected variable");
    };
    variables.set(name, value);

    let parsed = parse_inline("width: var(--w)").unwrap();
    let ParsedProperty::Deferred(deferred) = &parsed[0] else {
        panic!("expected deferred property");
    };
    assert_eq!(
        deferred.resolve(&variables.lookup()).unwrap(),
        [Declaration {
            property: Property::Width,
            value: px(2.0),
            important: false
        }]
    );
}
