//! Final, typed styles of widgets.
//!
//! Every widget has an [`InheritedStyle`]: the properties that propagate to descendants.
//! Atomic widgets also have a style of a type that is specific to the type of the widget
//! (e.g. [`LayoutStyle`]), created by the [`StyleComputer`] of the widget.
//!
//! All lengths are in logical pixels, with `em` already resolved. They are not scaled by
//! [zoom](InheritedStyle::zoom).

use {
    super::{
        cascade::Cascade,
        declaration::{Property, Value},
        resource::StyleUrl,
        values::{Alignment, Background, BorderStyle, Length, LineHeight, Position, SizePolicy},
    },
    crate::types::{LogicalPixels, LpxSuffix},
    std::{any::Any, fmt::Debug, sync::Arc},
    tiny_skia::Color,
};

#[cfg(test)]
mod tests;

/// Width of a border that has a style but no specified width (`medium` in CSS).
const DEFAULT_BORDER_WIDTH: f32 = 3.0;

/// Style properties that propagate from a widget to its descendants.
#[derive(Debug, Clone, PartialEq)]
pub struct InheritedStyle {
    pub font_size: LogicalPixels,
    /// Specified line height. It's never in `em`. Use [`line_height`](Self::line_height)
    /// to get the value in pixels.
    pub line_height_value: LineHeight,
    /// Text color.
    pub color: Color,
    /// Whether the widget is not displayed: the widget or any of its ancestors
    /// has `display: none`.
    pub is_hidden: bool,
    /// Scale of the widget: the product of `zoom` of the widget and all its ancestors.
    pub zoom: f32,
    /// Text color of the selected text. `None` if not specified.
    pub selection_color: Option<Color>,
    /// Background color of the selected text. `None` if not specified.
    pub selection_background: Option<Color>,
}

impl Default for InheritedStyle {
    /// Style of the root widget if no properties are set.
    fn default() -> Self {
        Self {
            font_size: 13.0.lpx(),
            line_height_value: LineHeight::Normal,
            color: Color::BLACK,
            is_hidden: false,
            zoom: 1.0,
            selection_color: None,
            selection_background: None,
        }
    }
}

impl InheritedStyle {
    /// Calculates the style of a widget from the style of its parent (`None` for the root)
    /// and the properties of the widget.
    ///
    /// If the result is the same as the style of the parent, the parent's `Arc` is returned,
    /// so `Arc::ptr_eq` can be used to detect that the widget doesn't change anything.
    pub fn compute(parent: Option<&Arc<Self>>, cascade: &Cascade<'_>) -> Arc<Self> {
        let mut style = match parent {
            Some(parent) => Self::clone(parent),
            None => Self::default(),
        };
        if let Some(Value::Length(value)) = cascade.value(Property::FontSize) {
            style.font_size = value.resolve(style.font_size);
        }
        if let Some(Value::LineHeight(value)) = cascade.value(Property::LineHeight) {
            style.line_height_value = match value {
                // `em` refers to the font size of the widget that specifies the line height,
                // not to the font size of the descendant that inherits it.
                LineHeight::Length(length) => {
                    LineHeight::Length(Length::Px(length.resolve(style.font_size)))
                }
                LineHeight::Normal | LineHeight::Number(_) => *value,
            };
        }
        if let Some(Value::Color(value)) = cascade.value(Property::Color) {
            style.color = *value;
        }
        // There is no way to display a widget inside a parent that is not displayed.
        if let Some(Value::DisplayNone) = cascade.value(Property::Display) {
            style.is_hidden = true;
        }
        if let Some(Value::Number(value)) = cascade.value(Property::Zoom) {
            style.zoom *= value;
        }
        if let Some(Value::Color(value)) = cascade.selection_value(Property::Color) {
            style.selection_color = Some(*value);
        }
        if let Some(Value::Background(Background::Color(value))) =
            cascade.selection_value(Property::Background)
        {
            style.selection_background = Some(*value);
        }

        if let Some(parent) = parent {
            if **parent == style {
                return Arc::clone(parent);
            }
        }
        Arc::new(style)
    }

    /// Line height in logical pixels.
    pub fn line_height(&self) -> LogicalPixels {
        self.line_height_value.resolve(self.font_size)
    }
}

/// Everything the style of a widget is calculated from.
///
/// It doesn't give access to the widget itself: the style can only depend
/// on the CSS properties.
#[derive(Debug, Clone, Copy)]
pub struct StyleInput<'a> {
    cascade: &'a Cascade<'a>,
    inherited: &'a InheritedStyle,
}

impl<'a> StyleInput<'a> {
    /// `inherited` is the inherited style of the same widget.
    pub fn new(cascade: &'a Cascade<'a>, inherited: &'a InheritedStyle) -> Self {
        Self { cascade, inherited }
    }

    /// Returns the value of the property, or `None` if it's not set.
    pub fn value(&self, property: Property) -> Option<&'a Value> {
        self.cascade.value(property)
    }

    /// Returns the value of the property that is used for calculating
    /// the minimal size of the widget (it can be changed with the `:min` pseudo-class),
    /// or `None` if it's not set.
    pub fn min_value(&self, property: Property) -> Option<&'a Value> {
        self.cascade.min_value(property)
    }

    /// Inherited style of the widget.
    pub fn inherited(&self) -> &'a InheritedStyle {
        self.inherited
    }

    fn resolve_length(&self, value: Option<&Value>) -> Option<LogicalPixels> {
        if let Some(Value::Length(length)) = value {
            Some(length.resolve(self.inherited.font_size))
        } else {
            None
        }
    }

    /// Returns the value of a length property in logical pixels.
    pub fn length(&self, property: Property) -> Option<LogicalPixels> {
        self.resolve_length(self.value(property))
    }

    /// Returns the value of a length property that is used for calculating
    /// the minimal size of the widget, in logical pixels.
    pub fn min_length(&self, property: Property) -> Option<LogicalPixels> {
        self.resolve_length(self.min_value(property))
    }

    /// Returns the normal value of a length property or the one for calculating
    /// the minimal size. Zero if not set.
    fn length_for(&self, property: Property, min: bool) -> LogicalPixels {
        let value = if min {
            self.min_length(property)
        } else {
            self.length(property)
        };
        value.unwrap_or_default()
    }

    fn integer(&self, property: Property) -> Option<i32> {
        if let Some(Value::Integer(value)) = self.value(property) {
            Some(*value)
        } else {
            None
        }
    }

    fn size_policy(&self, property: Property) -> Option<SizePolicy> {
        if let Some(Value::SizePolicy(value)) = self.value(property) {
            Some(*value)
        } else {
            None
        }
    }

    fn alignment(&self, property: Property) -> Alignment {
        if let Some(Value::Alignment(value)) = self.value(property) {
            *value
        } else {
            Alignment::Start
        }
    }

    fn bool(&self, property: Property) -> bool {
        matches!(self.value(property), Some(Value::Bool(true)))
    }

    fn background(&self) -> Option<Background> {
        if let Some(Value::Background(value)) = self.value(Property::Background) {
            Some(value.clone())
        } else {
            None
        }
    }
}

/// A style of a widget of a particular type.
///
/// Implemented automatically for suitable types.
pub trait ComputedStyle: Any + Debug + Send + Sync {
    /// Returns `true` if `other` has the same type and is equal to `self`.
    fn dyn_eq(&self, other: &dyn ComputedStyle) -> bool;
}

impl<T: Any + Debug + Send + Sync + PartialEq> ComputedStyle for T {
    fn dyn_eq(&self, other: &dyn ComputedStyle) -> bool {
        other.downcast_ref::<T>() == Some(self)
    }
}

impl dyn ComputedStyle {
    pub fn downcast_ref<S: ComputedStyle>(&self) -> Option<&S> {
        let any: &dyn Any = self;
        any.downcast_ref()
    }
}

/// Data of `Widget::style_changed`: the new style of the widget.
#[derive(Debug, Clone, Copy)]
pub struct StyleChange<'a> {
    inherited: &'a InheritedStyle,
    computed: Option<&'a dyn ComputedStyle>,
}

impl<'a> StyleChange<'a> {
    pub(crate) fn new(
        inherited: &'a InheritedStyle,
        computed: Option<&'a dyn ComputedStyle>,
    ) -> Self {
        Self {
            inherited,
            computed,
        }
    }

    /// Inherited style of the widget.
    pub fn inherited(&self) -> &'a InheritedStyle {
        self.inherited
    }

    /// Style created by the `StyleComputer` of the widget, if it has one.
    pub fn computed(&self) -> Option<&'a dyn ComputedStyle> {
        self.computed
    }

    /// Style created by the `StyleComputer` of the widget, if it has the type `S`.
    pub fn style<S: ComputedStyle>(&self) -> Option<&'a S> {
        self.computed?.downcast_ref()
    }
}

/// A function that calculates the style of a widget. See `Widget::style_computer`.
pub type StyleComputer = fn(&StyleInput<'_>) -> Arc<dyn ComputedStyle>;

/// Position of a widget in the grid of its parent. Lines are numbered from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GridPlacement {
    pub row_start: Option<i32>,
    pub row_end: Option<i32>,
    pub column_start: Option<i32>,
    pub column_end: Option<i32>,
}

/// Style properties of a widget as an item of the layout of its parent.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ItemStyle {
    /// Fixed width. `None` if the width is chosen by the layout.
    pub width: Option<LogicalPixels>,
    /// Fixed height. `None` if the height is chosen by the layout.
    pub height: Option<LogicalPixels>,
    /// Value of `width` for calculating the minimal size.
    pub min_width: Option<LogicalPixels>,
    /// Value of `height` for calculating the minimal size.
    pub min_height: Option<LogicalPixels>,
    pub grid: GridPlacement,
    /// `None` if the policy is chosen by the widget.
    pub size_policy_x: Option<SizePolicy>,
    /// `None` if the policy is chosen by the widget.
    pub size_policy_y: Option<SizePolicy>,
    /// Horizontal shift from the normal position (`left` with `position: relative`).
    pub offset_x: LogicalPixels,
    /// Vertical shift from the normal position (`top` with `position: relative`).
    pub offset_y: LogicalPixels,
}

impl ItemStyle {
    pub fn new(input: &StyleInput<'_>) -> Self {
        let is_relative = matches!(
            input.value(Property::Position),
            Some(Value::Position(Position::Relative))
        );
        let offset = |property| {
            if is_relative {
                input.length(property).unwrap_or_default()
            } else {
                LogicalPixels::default()
            }
        };
        Self {
            width: input.length(Property::Width),
            height: input.length(Property::Height),
            min_width: input.min_length(Property::Width),
            min_height: input.min_length(Property::Height),
            grid: GridPlacement {
                row_start: input.integer(Property::GridRowStart),
                row_end: input.integer(Property::GridRowEnd),
                column_start: input.integer(Property::GridColumnStart),
                column_end: input.integer(Property::GridColumnEnd),
            },
            size_policy_x: input.size_policy(Property::SizePolicyX),
            size_policy_y: input.size_policy(Property::SizePolicyY),
            offset_x: offset(Property::Left),
            offset_y: offset(Property::Top),
        }
    }
}

/// Space between the border of a widget and its content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Padding {
    pub top: LogicalPixels,
    pub right: LogicalPixels,
    pub bottom: LogicalPixels,
    pub left: LogicalPixels,
}

/// Space between the children of a widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gap {
    /// Space between rows.
    pub row: LogicalPixels,
    /// Space between columns.
    pub column: LogicalPixels,
}

/// Border of a widget. All sides are the same.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Border {
    /// Zero if there is no border.
    pub width: LogicalPixels,
    pub color: Color,
    /// Radius of the corners.
    pub radius: LogicalPixels,
}

/// Style of a `Layout`.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutStyle {
    pub item: ItemStyle,
    pub background: Option<Background>,
    pub padding: Padding,
    /// Padding for calculating the minimal size.
    pub min_padding: Padding,
    pub border: Border,
    pub gap: Gap,
    /// Gap for calculating the minimal size.
    pub min_gap: Gap,
    /// Horizontal alignment of the content.
    pub text_align: Alignment,
    /// Vertical alignment of the content.
    pub vertical_align: Alignment,
    /// Whether borders of adjacent children are merged.
    pub border_collapse: bool,
    /// Whether the border doesn't take any space in the layout.
    pub layout_ignores_border: bool,
}

impl LayoutStyle {
    pub fn new(input: &StyleInput<'_>) -> Self {
        let padding = |min: bool| Padding {
            top: input.length_for(Property::PaddingTop, min),
            right: input.length_for(Property::PaddingRight, min),
            bottom: input.length_for(Property::PaddingBottom, min),
            left: input.length_for(Property::PaddingLeft, min),
        };
        let gap = |min: bool| Gap {
            row: input.length_for(Property::RowGap, min),
            column: input.length_for(Property::ColumnGap, min),
        };
        let has_border = matches!(
            input.value(Property::BorderStyle),
            Some(Value::BorderStyle(BorderStyle::Solid))
        );
        let border_width = if has_border {
            input
                .length(Property::BorderWidth)
                .unwrap_or(DEFAULT_BORDER_WIDTH.lpx())
        } else {
            LogicalPixels::default()
        };
        let border_color = if let Some(Value::Color(color)) = input.value(Property::BorderColor) {
            *color
        } else {
            input.inherited().color
        };
        Self {
            item: ItemStyle::new(input),
            background: input.background(),
            padding: padding(false),
            min_padding: padding(true),
            border: Border {
                width: border_width,
                color: border_color,
                radius: input.length(Property::BorderRadius).unwrap_or_default(),
            },
            gap: gap(false),
            min_gap: gap(true),
            text_align: input.alignment(Property::TextAlign),
            vertical_align: input.alignment(Property::VerticalAlign),
            border_collapse: input.bool(Property::BorderCollapse),
            layout_ignores_border: input.bool(Property::LayoutIgnoresBorder),
        }
    }

    /// The `StyleComputer` of `Layout`.
    pub fn compute(input: &StyleInput<'_>) -> Arc<dyn ComputedStyle> {
        Arc::new(Self::new(input))
    }
}

/// Style of a `Text`.
///
/// The font and the color of the text are in the `InheritedStyle` of the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    pub item: ItemStyle,
    /// Text color of the selected text. `None` if not specified.
    pub selection_color: Option<Color>,
    /// Background color of the selected text. `None` if not specified.
    pub selection_background: Option<Color>,
}

impl TextStyle {
    pub fn new(input: &StyleInput<'_>) -> Self {
        Self {
            item: ItemStyle::new(input),
            selection_color: input.inherited().selection_color,
            selection_background: input.inherited().selection_background,
        }
    }

    /// The `StyleComputer` of `Text`.
    pub fn compute(input: &StyleInput<'_>) -> Arc<dyn ComputedStyle> {
        Arc::new(Self::new(input))
    }
}

/// Style of an `Image`.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageStyle {
    pub item: ItemStyle,
    /// The image that is displayed instead of the image specified by the widget
    /// (`content: url(..)`).
    pub content: Option<StyleUrl>,
}

impl ImageStyle {
    pub fn new(input: &StyleInput<'_>) -> Self {
        let content = if let Some(Value::Url(url)) = input.value(Property::Content) {
            Some(url.clone())
        } else {
            None
        };
        Self {
            item: ItemStyle::new(input),
            content,
        }
    }

    /// The `StyleComputer` of `Image`.
    pub fn compute(input: &StyleInput<'_>) -> Arc<dyn ComputedStyle> {
        Arc::new(Self::new(input))
    }
}

/// Style of a `Window`.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowStyle {
    pub background: Option<Background>,
}

impl WindowStyle {
    pub fn new(input: &StyleInput<'_>) -> Self {
        Self {
            background: input.background(),
        }
    }

    /// The `StyleComputer` of `Window`.
    pub fn compute(input: &StyleInput<'_>) -> Arc<dyn ComputedStyle> {
        Arc::new(Self::new(input))
    }
}
