//! Supported CSS properties and their typed values.

use {
    super::{
        convert,
        resource::StyleUrl,
        values::{
            Alignment, Background, BorderStyle, GridAutoFlow, Length, LineHeight, Position,
            SizePolicy,
        },
    },
    anyhow::{Context, Result, anyhow, bail},
    lightningcss::{
        declaration::DeclarationBlock,
        properties::{
            Property as CssProperty,
            border::{GenericBorder, LineStyle},
            custom::{CustomProperty, CustomPropertyName, Token, TokenList, TokenOrValue},
            display::{Display, DisplayKeyword},
        },
        stylesheet::{ParserOptions, StyleAttribute},
        traits::IntoOwned,
        values::{color::CssColor, length::LengthPercentage, size::Size2D},
    },
    std::collections::HashMap,
    tiny_skia::Color,
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// A supported CSS property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Property {
    Color,
    FontSize,
    LineHeight,
    Display,
    /// `background` and `background-color`.
    Background,
    PaddingTop,
    PaddingRight,
    PaddingBottom,
    PaddingLeft,
    BorderTopWidth,
    BorderRightWidth,
    BorderBottomWidth,
    BorderLeftWidth,
    BorderTopStyle,
    BorderRightStyle,
    BorderBottomStyle,
    BorderLeftStyle,
    BorderTopColor,
    BorderRightColor,
    BorderBottomColor,
    BorderLeftColor,
    BorderTopLeftRadius,
    BorderTopRightRadius,
    BorderBottomRightRadius,
    BorderBottomLeftRadius,
    RowGap,
    ColumnGap,
    TextAlign,
    VerticalAlign,
    BorderCollapse,
    LayoutIgnoresBorder,
    GridAutoFlow,
    Width,
    Height,
    Zoom,
    GridRowStart,
    GridRowEnd,
    GridColumnStart,
    GridColumnEnd,
    SizePolicyX,
    SizePolicyY,
    AlignSelf,
    Position,
    Left,
    Top,
    Content,
}

/// Widths of the sides of the border: top, right, bottom, left.
pub(crate) const BORDER_WIDTHS: [Property; 4] = [
    Property::BorderTopWidth,
    Property::BorderRightWidth,
    Property::BorderBottomWidth,
    Property::BorderLeftWidth,
];

/// Styles of the sides of the border: top, right, bottom, left.
pub(crate) const BORDER_STYLES: [Property; 4] = [
    Property::BorderTopStyle,
    Property::BorderRightStyle,
    Property::BorderBottomStyle,
    Property::BorderLeftStyle,
];

/// Colors of the sides of the border: top, right, bottom, left.
pub(crate) const BORDER_COLORS: [Property; 4] = [
    Property::BorderTopColor,
    Property::BorderRightColor,
    Property::BorderBottomColor,
    Property::BorderLeftColor,
];

/// Radii of the corners of the border: top left, top right, bottom right, bottom left.
pub(crate) const BORDER_RADII: [Property; 4] = [
    Property::BorderTopLeftRadius,
    Property::BorderTopRightRadius,
    Property::BorderBottomRightRadius,
    Property::BorderBottomLeftRadius,
];

/// Returns supported properties that are set by the property with the given name,
/// or `None` if the property is not supported.
fn desugar_shorthands(name: &str) -> Option<&'static [Property]> {
    Some(match name {
        "color" => &[Property::Color],
        "font-size" => &[Property::FontSize],
        "line-height" => &[Property::LineHeight],
        "font" => &[Property::FontSize, Property::LineHeight],
        "display" => &[Property::Display],
        "background" | "background-color" => &[Property::Background],
        "padding" => &[
            Property::PaddingTop,
            Property::PaddingRight,
            Property::PaddingBottom,
            Property::PaddingLeft,
        ],
        "padding-top" => &[Property::PaddingTop],
        "padding-right" => &[Property::PaddingRight],
        "padding-bottom" => &[Property::PaddingBottom],
        "padding-left" => &[Property::PaddingLeft],
        "border" => &[
            Property::BorderTopWidth,
            Property::BorderRightWidth,
            Property::BorderBottomWidth,
            Property::BorderLeftWidth,
            Property::BorderTopStyle,
            Property::BorderRightStyle,
            Property::BorderBottomStyle,
            Property::BorderLeftStyle,
            Property::BorderTopColor,
            Property::BorderRightColor,
            Property::BorderBottomColor,
            Property::BorderLeftColor,
        ],
        "border-top" => &[
            Property::BorderTopWidth,
            Property::BorderTopStyle,
            Property::BorderTopColor,
        ],
        "border-right" => &[
            Property::BorderRightWidth,
            Property::BorderRightStyle,
            Property::BorderRightColor,
        ],
        "border-bottom" => &[
            Property::BorderBottomWidth,
            Property::BorderBottomStyle,
            Property::BorderBottomColor,
        ],
        "border-left" => &[
            Property::BorderLeftWidth,
            Property::BorderLeftStyle,
            Property::BorderLeftColor,
        ],
        "border-width" => &BORDER_WIDTHS,
        "border-style" => &BORDER_STYLES,
        "border-color" => &BORDER_COLORS,
        "border-radius" => &BORDER_RADII,
        "border-top-width" => &[Property::BorderTopWidth],
        "border-right-width" => &[Property::BorderRightWidth],
        "border-bottom-width" => &[Property::BorderBottomWidth],
        "border-left-width" => &[Property::BorderLeftWidth],
        "border-top-style" => &[Property::BorderTopStyle],
        "border-right-style" => &[Property::BorderRightStyle],
        "border-bottom-style" => &[Property::BorderBottomStyle],
        "border-left-style" => &[Property::BorderLeftStyle],
        "border-top-color" => &[Property::BorderTopColor],
        "border-right-color" => &[Property::BorderRightColor],
        "border-bottom-color" => &[Property::BorderBottomColor],
        "border-left-color" => &[Property::BorderLeftColor],
        "border-top-left-radius" => &[Property::BorderTopLeftRadius],
        "border-top-right-radius" => &[Property::BorderTopRightRadius],
        "border-bottom-right-radius" => &[Property::BorderBottomRightRadius],
        "border-bottom-left-radius" => &[Property::BorderBottomLeftRadius],
        "gap" => &[Property::RowGap, Property::ColumnGap],
        "row-gap" => &[Property::RowGap],
        "column-gap" => &[Property::ColumnGap],
        "text-align" => &[Property::TextAlign],
        "vertical-align" => &[Property::VerticalAlign],
        "border-collapse" => &[Property::BorderCollapse],
        "layout-ignores-border" => &[Property::LayoutIgnoresBorder],
        "grid-auto-flow" => &[Property::GridAutoFlow],
        "width" => &[Property::Width],
        "height" => &[Property::Height],
        "zoom" => &[Property::Zoom],
        "grid-row-start" => &[Property::GridRowStart],
        "grid-row-end" => &[Property::GridRowEnd],
        "grid-column-start" => &[Property::GridColumnStart],
        "grid-column-end" => &[Property::GridColumnEnd],
        "size-policy-x" => &[Property::SizePolicyX],
        "size-policy-y" => &[Property::SizePolicyY],
        "align-self" => &[Property::AlignSelf],
        "position" => &[Property::Position],
        "left" => &[Property::Left],
        "top" => &[Property::Top],
        "content" => &[Property::Content],
        _ => return None,
    })
}

/// Typed value of a property.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// The property is reset: it takes the inherited value if the property is inherited,
    /// or the initial value otherwise. Also used for `auto` and `currentColor`
    /// in properties where that is the initial value.
    Unset,
    Color(Color),
    Length(Length),
    LineHeight(LineHeight),
    /// `display: none`.
    DisplayNone,
    Background(Background),
    BorderStyle(BorderStyle),
    Alignment(Alignment),
    /// Value of `border-collapse` (true for `collapse`) and `layout-ignores-border`.
    Bool(bool),
    /// Value of `zoom`. 1.0 means 100%.
    Number(f32),
    /// Grid line number.
    Integer(i32),
    SizePolicy(SizePolicy),
    Position(Position),
    GridAutoFlow(GridAutoFlow),
    /// Value of `content`.
    Url(StyleUrl),
}

/// A supported property with a value.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Declaration {
    pub property: Property,
    pub value: Value,
    /// Whether the declaration was marked with `!important`.
    pub important: bool,
}

/// Result of parsing a single CSS property.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ParsedProperty {
    /// Supported property with a valid value, with desugared shorthands.
    Declarations(Vec<Declaration>),
    /// Property that references variables (`var(--name)`).
    Deferred(DeferredProperty),
    /// Definition of a variable (`--name: value`).
    Variable {
        /// Name of the variable, including the leading `--`.
        name: String,
        value: VariableValue,
    },
}

/// Property that references variables. Its value is unknown until
/// the [variables](Variables) are known.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DeferredProperty {
    property: CssProperty<'static>,
    important: bool,
}

impl DeferredProperty {
    /// Name of the property as written in CSS.
    pub(super) fn name(&self) -> String {
        self.property.property_id().name().to_string()
    }

    /// Substitutes variables and parses the resulting value.
    ///
    /// Fails if a referenced variable is not defined and the reference has no fallback value,
    /// or if the resulting value is not supported.
    pub(super) fn resolve(&self, variables: &VariableLookup<'_>) -> Result<Vec<Declaration>> {
        let resolved = match &self.property {
            CssProperty::Unparsed(property) => property
                .clone()
                .substitute_variables(&variables.0)
                .map_err(|()| anyhow!("invalid value after variable substitution"))?,
            CssProperty::Custom(property) => {
                let mut value = property.value.clone();
                value.substitute_variables(&variables.0);
                CssProperty::Custom(CustomProperty {
                    name: property.name.clone(),
                    value,
                })
            }
            _ => bail!("unexpected deferred property"),
        };
        match parse_property(&resolved, self.important)? {
            ParsedProperty::Declarations(declarations) => Ok(declarations),
            ParsedProperty::Deferred(_) => bail!("undefined variable"),
            ParsedProperty::Variable { .. } => bail!("unexpected variable definition"),
        }
    }
}

/// Value of a variable.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VariableValue(TokenList<'static>);

/// Defined variables.
#[derive(Debug, Clone, Default)]
pub(super) struct Variables {
    values: HashMap<String, VariableValue>,
}

impl Variables {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Defines a variable or replaces its value. `name` must include the leading `--`.
    pub(super) fn set(&mut self, name: impl Into<String>, value: VariableValue) {
        self.values.insert(name.into(), value);
    }

    /// Prepares the variables for resolving [deferred properties](DeferredProperty).
    pub(super) fn lookup(&self) -> VariableLookup<'_> {
        VariableLookup(
            self.values
                .iter()
                .map(|(name, value)| (name.as_str(), value.0.clone()))
                .collect(),
        )
    }
}

/// Variables in the form that is used for substitution. Created by [`Variables::lookup`].
#[derive(Debug)]
pub(super) struct VariableLookup<'a>(HashMap<&'a str, TokenList<'static>>);

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<ParsedProperty>();
    assert_send_sync::<Variables>();
};

/// Parses the content of a `style` attribute (`name: value; name: value`).
///
/// Unsupported properties and values are skipped with a warning.
pub(crate) fn parse_inline(css: &str) -> Result<Vec<ParsedProperty>> {
    let attribute = StyleAttribute::parse(css, ParserOptions::default())
        .map_err(|err| anyhow!("invalid CSS: {err}"))?;
    Ok(parse_declaration_block(&attribute.declarations))
}

/// Parses all properties of a declaration block.
///
/// Unsupported properties and values are skipped with a warning.
pub(super) fn parse_declaration_block(block: &DeclarationBlock<'_>) -> Vec<ParsedProperty> {
    let normal = block.declarations.iter().map(|property| (property, false));
    let important = block
        .important_declarations
        .iter()
        .map(|property| (property, true));
    let mut output = Vec::new();
    for (property, important) in normal.chain(important) {
        match parse_property(property, important) {
            Ok(parsed) => output.push(parsed),
            Err(err) => {
                let id = property.property_id();
                warn!("ignored CSS property `{}`: {err:#}", id.name());
            }
        }
    }
    output
}

/// Parses a single CSS property.
///
/// Fails if the property or its value is not supported.
fn parse_property(property: &CssProperty<'_>, important: bool) -> Result<ParsedProperty> {
    let values = match property {
        CssProperty::Custom(custom) => match &custom.name {
            CustomPropertyName::Custom(name) => {
                return Ok(ParsedProperty::Variable {
                    name: name.0.to_string(),
                    value: VariableValue(custom.value.clone().into_owned()),
                });
            }
            CustomPropertyName::Unknown(name) => {
                let ids = desugar_shorthands(&name.0).context("unsupported property")?;
                if is_unset(&custom.value) {
                    unset(ids)
                } else if contains_var(&custom.value) {
                    return Ok(deferred(property, important));
                } else {
                    vec![(ids[0], custom_value(ids[0], &custom.value)?)]
                }
            }
        },
        CssProperty::Unparsed(unparsed) => {
            let ids =
                desugar_shorthands(unparsed.property_id.name()).context("unsupported property")?;
            if is_unset(&unparsed.value) {
                unset(ids)
            } else if contains_var(&unparsed.value) {
                return Ok(deferred(property, important));
            } else {
                bail!("unsupported value");
            }
        }
        _ => typed_values(property)?,
    };
    Ok(ParsedProperty::Declarations(
        values
            .into_iter()
            .map(|(property, value)| Declaration {
                property,
                value,
                important,
            })
            .collect(),
    ))
}

fn deferred(property: &CssProperty<'_>, important: bool) -> ParsedProperty {
    ParsedProperty::Deferred(DeferredProperty {
        property: property.clone().into_owned(),
        important,
    })
}

fn unset(ids: &[Property]) -> Vec<(Property, Value)> {
    ids.iter().map(|id| (*id, Value::Unset)).collect()
}

fn significant_tokens<'a, 'i>(
    tokens: &'a TokenList<'i>,
) -> impl Iterator<Item = &'a TokenOrValue<'i>> {
    tokens.0.iter().filter(|token| !token.is_whitespace())
}

/// Returns the only token of the value, ignoring whitespace.
fn single_token<'a, 'i>(tokens: &'a TokenList<'i>) -> Result<&'a TokenOrValue<'i>> {
    let mut iter = significant_tokens(tokens);
    let token = iter.next().context("empty value")?;
    if iter.next().is_some() {
        bail!("expected a single value");
    }
    Ok(token)
}

fn single_ident<'a>(tokens: &'a TokenList<'_>) -> Result<&'a str> {
    if let TokenOrValue::Token(Token::Ident(ident)) = single_token(tokens)? {
        Ok(ident)
    } else {
        bail!("expected a keyword");
    }
}

fn is_unset(tokens: &TokenList<'_>) -> bool {
    single_ident(tokens).is_ok_and(|ident| ident.eq_ignore_ascii_case("unset"))
}

fn contains_var(tokens: &TokenList<'_>) -> bool {
    tokens.0.iter().any(|token| match token {
        // Unresolved color is a color function with variables in its arguments.
        TokenOrValue::Var(_) | TokenOrValue::UnresolvedColor(_) => true,
        TokenOrValue::Function(function) => contains_var(&function.arguments),
        _ => false,
    })
}

/// Converts the value of a property that is not known to `lightningcss`.
fn custom_value(id: Property, tokens: &TokenList<'_>) -> Result<Value> {
    match id {
        Property::Zoom => {
            let zoom = match single_token(tokens)? {
                TokenOrValue::Token(Token::Percentage { unit_value, .. }) => *unit_value,
                TokenOrValue::Token(Token::Number { value, .. }) => *value,
                _ => bail!("expected a number or a percentage"),
            };
            if zoom <= 0.0 {
                bail!("zoom must be positive");
            }
            Ok(Value::Number(zoom))
        }
        Property::Content => {
            if let TokenOrValue::Url(url) = single_token(tokens)? {
                Ok(Value::Url(StyleUrl::new(url.url.to_string())))
            } else {
                bail!("expected url()");
            }
        }
        Property::BorderCollapse => match single_ident(tokens)? {
            "collapse" => Ok(Value::Bool(true)),
            "separate" => Ok(Value::Bool(false)),
            _ => bail!("expected collapse or separate"),
        },
        Property::LayoutIgnoresBorder => match single_ident(tokens)? {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            _ => bail!("expected true or false"),
        },
        Property::SizePolicyX | Property::SizePolicyY => match single_ident(tokens)? {
            "fixed" => Ok(Value::SizePolicy(SizePolicy::Fixed)),
            "expanding" => Ok(Value::SizePolicy(SizePolicy::Expanding)),
            _ => bail!("expected fixed or expanding"),
        },
        _ => bail!("unsupported value"),
    }
}

fn length_or_unset(value: Option<Length>) -> Value {
    value.map_or(Value::Unset, Value::Length)
}

fn integer_or_unset(value: Option<i32>) -> Value {
    value.map_or(Value::Unset, Value::Integer)
}

fn border_color(value: &CssColor) -> Result<Value> {
    if let CssColor::CurrentColor = value {
        Ok(Value::Unset)
    } else {
        Ok(Value::Color(convert::color(value)?))
    }
}

/// Returns the width, the style and the color of the sides of the border
/// that have these properties, in this order.
fn border_values<const P: u8>(
    widths: &[Property],
    styles: &[Property],
    colors: &[Property],
    border: &GenericBorder<LineStyle, P>,
) -> Result<Vec<(Property, Value)>> {
    let width = Value::Length(convert::border_width(&border.width)?);
    let style = Value::BorderStyle(convert::border_style(&border.style)?);
    let color = border_color(&border.color)?;
    let widths = widths.iter().map(|id| (*id, width.clone()));
    let styles = styles.iter().map(|id| (*id, style.clone()));
    let colors = colors.iter().map(|id| (*id, color.clone()));
    Ok(widths.chain(styles).chain(colors).collect())
}

/// Returns the radius of a corner of the border. The corner must be round.
fn border_radius(id: Property, radius: &Size2D<LengthPercentage>) -> Result<(Property, Value)> {
    if radius.0 != radius.1 {
        bail!("elliptical border radius is not supported");
    }
    Ok((id, Value::Length(convert::length_percentage(&radius.0)?)))
}

/// Converts the value of a property that was parsed by `lightningcss`.
fn typed_values(property: &CssProperty<'_>) -> Result<Vec<(Property, Value)>> {
    let values = match property {
        CssProperty::Color(value) => vec![(Property::Color, Value::Color(convert::color(value)?))],
        CssProperty::FontSize(value) => {
            vec![(
                Property::FontSize,
                Value::Length(convert::font_size(value)?),
            )]
        }
        CssProperty::LineHeight(value) => vec![(
            Property::LineHeight,
            Value::LineHeight(convert::line_height(value)?),
        )],
        // The size and the line height are the only parts of a font that are supported.
        // A shorthand without a line height sets it to `normal`, as in CSS.
        CssProperty::Font(font) => vec![
            (
                Property::FontSize,
                Value::Length(convert::font_size(&font.size)?),
            ),
            (
                Property::LineHeight,
                Value::LineHeight(convert::line_height(&font.line_height)?),
            ),
        ],
        CssProperty::Display(value) => {
            if let Display::Keyword(DisplayKeyword::None) = value {
                vec![(Property::Display, Value::DisplayNone)]
            } else {
                bail!("unsupported display (use none or unset)");
            }
        }
        CssProperty::BackgroundColor(value) => vec![(
            Property::Background,
            Value::Background(Background::Color(convert::color(value)?)),
        )],
        CssProperty::Background(values) => {
            if values.len() != 1 {
                bail!("multiple backgrounds are not supported");
            }
            vec![(
                Property::Background,
                Value::Background(convert::background(&values[0])?),
            )]
        }
        CssProperty::Padding(value) => vec![
            (
                Property::PaddingTop,
                Value::Length(convert::padding(&value.top)?),
            ),
            (
                Property::PaddingRight,
                Value::Length(convert::padding(&value.right)?),
            ),
            (
                Property::PaddingBottom,
                Value::Length(convert::padding(&value.bottom)?),
            ),
            (
                Property::PaddingLeft,
                Value::Length(convert::padding(&value.left)?),
            ),
        ],
        CssProperty::PaddingTop(value) => {
            vec![(
                Property::PaddingTop,
                Value::Length(convert::padding(value)?),
            )]
        }
        CssProperty::PaddingRight(value) => {
            vec![(
                Property::PaddingRight,
                Value::Length(convert::padding(value)?),
            )]
        }
        CssProperty::PaddingBottom(value) => vec![(
            Property::PaddingBottom,
            Value::Length(convert::padding(value)?),
        )],
        CssProperty::PaddingLeft(value) => {
            vec![(
                Property::PaddingLeft,
                Value::Length(convert::padding(value)?),
            )]
        }
        CssProperty::Border(value) => {
            border_values(&BORDER_WIDTHS, &BORDER_STYLES, &BORDER_COLORS, value)?
        }
        CssProperty::BorderTop(value) => border_values(
            &[Property::BorderTopWidth],
            &[Property::BorderTopStyle],
            &[Property::BorderTopColor],
            value,
        )?,
        CssProperty::BorderRight(value) => border_values(
            &[Property::BorderRightWidth],
            &[Property::BorderRightStyle],
            &[Property::BorderRightColor],
            value,
        )?,
        CssProperty::BorderBottom(value) => border_values(
            &[Property::BorderBottomWidth],
            &[Property::BorderBottomStyle],
            &[Property::BorderBottomColor],
            value,
        )?,
        CssProperty::BorderLeft(value) => border_values(
            &[Property::BorderLeftWidth],
            &[Property::BorderLeftStyle],
            &[Property::BorderLeftColor],
            value,
        )?,
        CssProperty::BorderWidth(value) => {
            let sides = [&value.top, &value.right, &value.bottom, &value.left];
            let mut values = Vec::new();
            for (id, side) in BORDER_WIDTHS.into_iter().zip(sides) {
                values.push((id, Value::Length(convert::border_width(side)?)));
            }
            values
        }
        CssProperty::BorderStyle(value) => {
            let sides = [&value.top, &value.right, &value.bottom, &value.left];
            let mut values = Vec::new();
            for (id, side) in BORDER_STYLES.into_iter().zip(sides) {
                values.push((id, Value::BorderStyle(convert::border_style(side)?)));
            }
            values
        }
        CssProperty::BorderColor(value) => {
            let sides = [&value.top, &value.right, &value.bottom, &value.left];
            let mut values = Vec::new();
            for (id, side) in BORDER_COLORS.into_iter().zip(sides) {
                values.push((id, border_color(side)?));
            }
            values
        }
        CssProperty::BorderRadius(value, _prefix) => {
            let corners = [
                &value.top_left,
                &value.top_right,
                &value.bottom_right,
                &value.bottom_left,
            ];
            let mut values = Vec::new();
            for (id, corner) in BORDER_RADII.into_iter().zip(corners) {
                values.push(border_radius(id, corner)?);
            }
            values
        }
        CssProperty::BorderTopWidth(value) => vec![(
            Property::BorderTopWidth,
            Value::Length(convert::border_width(value)?),
        )],
        CssProperty::BorderTopStyle(value) => vec![(
            Property::BorderTopStyle,
            Value::BorderStyle(convert::border_style(value)?),
        )],
        CssProperty::BorderTopColor(value) => {
            vec![(Property::BorderTopColor, border_color(value)?)]
        }
        CssProperty::BorderRightWidth(value) => vec![(
            Property::BorderRightWidth,
            Value::Length(convert::border_width(value)?),
        )],
        CssProperty::BorderRightStyle(value) => vec![(
            Property::BorderRightStyle,
            Value::BorderStyle(convert::border_style(value)?),
        )],
        CssProperty::BorderRightColor(value) => {
            vec![(Property::BorderRightColor, border_color(value)?)]
        }
        CssProperty::BorderBottomWidth(value) => vec![(
            Property::BorderBottomWidth,
            Value::Length(convert::border_width(value)?),
        )],
        CssProperty::BorderBottomStyle(value) => vec![(
            Property::BorderBottomStyle,
            Value::BorderStyle(convert::border_style(value)?),
        )],
        CssProperty::BorderBottomColor(value) => {
            vec![(Property::BorderBottomColor, border_color(value)?)]
        }
        CssProperty::BorderLeftWidth(value) => vec![(
            Property::BorderLeftWidth,
            Value::Length(convert::border_width(value)?),
        )],
        CssProperty::BorderLeftStyle(value) => vec![(
            Property::BorderLeftStyle,
            Value::BorderStyle(convert::border_style(value)?),
        )],
        CssProperty::BorderLeftColor(value) => {
            vec![(Property::BorderLeftColor, border_color(value)?)]
        }
        CssProperty::BorderTopLeftRadius(value, _prefix) => {
            vec![border_radius(Property::BorderTopLeftRadius, value)?]
        }
        CssProperty::BorderTopRightRadius(value, _prefix) => {
            vec![border_radius(Property::BorderTopRightRadius, value)?]
        }
        CssProperty::BorderBottomRightRadius(value, _prefix) => {
            vec![border_radius(Property::BorderBottomRightRadius, value)?]
        }
        CssProperty::BorderBottomLeftRadius(value, _prefix) => {
            vec![border_radius(Property::BorderBottomLeftRadius, value)?]
        }
        CssProperty::Gap(value) => vec![
            (Property::RowGap, Value::Length(convert::gap(&value.row)?)),
            (
                Property::ColumnGap,
                Value::Length(convert::gap(&value.column)?),
            ),
        ],
        CssProperty::RowGap(value) => vec![(Property::RowGap, Value::Length(convert::gap(value)?))],
        CssProperty::ColumnGap(value) => {
            vec![(Property::ColumnGap, Value::Length(convert::gap(value)?))]
        }
        CssProperty::TextAlign(value) => vec![(
            Property::TextAlign,
            Value::Alignment(convert::text_align(value)?),
        )],
        CssProperty::VerticalAlign(value) => vec![(
            Property::VerticalAlign,
            Value::Alignment(convert::vertical_align(value)?),
        )],
        CssProperty::Width(value) => {
            vec![(Property::Width, length_or_unset(convert::size(value)?))]
        }
        CssProperty::Height(value) => {
            vec![(Property::Height, length_or_unset(convert::size(value)?))]
        }
        CssProperty::GridRowStart(value) => vec![(
            Property::GridRowStart,
            integer_or_unset(convert::grid_line(value)?),
        )],
        CssProperty::GridRowEnd(value) => vec![(
            Property::GridRowEnd,
            integer_or_unset(convert::grid_line(value)?),
        )],
        CssProperty::GridColumnStart(value) => vec![(
            Property::GridColumnStart,
            integer_or_unset(convert::grid_line(value)?),
        )],
        CssProperty::GridColumnEnd(value) => vec![(
            Property::GridColumnEnd,
            integer_or_unset(convert::grid_line(value)?),
        )],
        CssProperty::GridAutoFlow(value) => vec![(
            Property::GridAutoFlow,
            Value::GridAutoFlow(convert::grid_auto_flow(value)?),
        )],
        CssProperty::AlignSelf(value, _) => vec![(
            Property::AlignSelf,
            convert::align_self(value)?.map_or(Value::Unset, Value::Alignment),
        )],
        CssProperty::Position(value) => {
            vec![(
                Property::Position,
                Value::Position(convert::position(value)?),
            )]
        }
        CssProperty::Left(value) => vec![(
            Property::Left,
            length_or_unset(convert::length_percentage_or_auto(value)?),
        )],
        CssProperty::Top(value) => vec![(
            Property::Top,
            length_or_unset(convert::length_percentage_or_auto(value)?),
        )],
        _ => bail!("unsupported property"),
    };
    Ok(values)
}
