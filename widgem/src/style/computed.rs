//! Final, typed styles of widgets.
//!
//! Every widget has an [`InheritedStyle`]: the properties that propagate to descendants.
//! Every widget that takes part in the layout has an [`ItemStyle`]
//! and a [`CommonStyle`]. Some widgets also have
//! a style of a type that is specific to the type of the widget (e.g. [`TextStyle`]),
//! created by the [`StyleComputer`] of the widget.
//!
//! Lengths of [`ItemStyle`] and [`CommonStyle`] are in physical pixels: `em` is resolved,
//! and the result is scaled by the [total scale](InheritedStyle::total_scale) of the widget.
//! The font size and the line height of [`InheritedStyle`] are in logical pixels
//! and are not scaled.

use {
    super::{
        cascade::Cascade,
        declaration::{Property, Value},
        resource::StyleUrl,
        values::{
            Alignment, Background, BorderStyle, GridAutoFlow, Length, LineHeight, Position,
            SizePolicy,
        },
    },
    crate::types::{LogicalPixels, LpxSuffix, PhysicalPixels, PpxSuffix},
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
    /// The product of `zoom` of the widget and all its ancestors.
    pub zoom: f32,
    /// Scale of the window that contains the widget (see `Window::scale`): the number
    /// of physical pixels in a logical pixel at `zoom: 1`. It is 1.0 for a widget
    /// that is not in a window. It cannot be changed through CSS.
    pub scale: f32,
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
            scale: 1.0,
            selection_color: None,
            selection_background: None,
        }
    }
}

impl InheritedStyle {
    /// Returns `true` if the content of a widget with this style (e.g. a text)
    /// can have a different size than with the style `old`: the font size,
    /// the line height, the zoom or the scale is different.
    pub(crate) fn affects_content_size(&self, old: &Self) -> bool {
        let Self {
            font_size,
            line_height_value,
            color: _,
            is_hidden: _,
            zoom,
            scale,
            selection_color: _,
            selection_background: _,
        } = self;
        *font_size != old.font_size
            || *line_height_value != old.line_height_value
            || *zoom != old.zoom
            || *scale != old.scale
    }

    /// Number of physical pixels in a logical pixel for this widget:
    /// the product of the zoom and the scale of the window.
    pub fn total_scale(&self) -> f32 {
        self.zoom * self.scale
    }

    /// Calculates the style of a widget from the style of its parent (`None` for the root)
    /// and the properties of the widget.
    ///
    /// `window_scale` is the scale of the widget if it is a `Window` and `None` otherwise.
    /// It replaces the scale of the parent, so the content of a nested window
    /// only depends on the scale of that window.
    ///
    /// If the result is the same as the style of the parent, the parent's `Arc` is returned,
    /// so `Arc::ptr_eq` can be used to detect that the widget doesn't change anything.
    pub(crate) fn compute(
        parent: Option<&Arc<Self>>,
        cascade: &Cascade<'_>,
        window_scale: Option<f32>,
    ) -> Arc<Self> {
        let mut style = match parent {
            Some(parent) => Self::clone(parent),
            None => Self::default(),
        };
        if let Some(window_scale) = window_scale {
            style.scale = window_scale;
        }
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
    pub(crate) fn new(cascade: &'a Cascade<'a>, inherited: &'a InheritedStyle) -> Self {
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

    /// Converts a length to physical pixels using the zoom of the widget
    /// and the scale of its window.
    pub fn to_physical(&self, length: LogicalPixels) -> PhysicalPixels {
        length.to_physical(self.inherited.total_scale())
    }

    /// Returns the value of a length property in physical pixels.
    pub fn physical_length(&self, property: Property) -> Option<PhysicalPixels> {
        self.length(property).map(|length| self.to_physical(length))
    }

    /// Returns the value of a length property that is used for calculating
    /// the minimal size of the widget, in physical pixels.
    pub fn min_physical_length(&self, property: Property) -> Option<PhysicalPixels> {
        self.min_length(property)
            .map(|length| self.to_physical(length))
    }

    /// Returns the normal value of a length property or the one for calculating
    /// the minimal size, in physical pixels. Zero if not set.
    fn physical_length_for(&self, property: Property, min: bool) -> PhysicalPixels {
        let value = if min {
            self.min_physical_length(property)
        } else {
            self.physical_length(property)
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

    fn grid_auto_flow(&self) -> GridAutoFlow {
        if let Some(Value::GridAutoFlow(value)) = self.value(Property::GridAutoFlow) {
            *value
        } else {
            GridAutoFlow::default()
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

/// The style of a widget: what the widget gets in everything that happens after
/// the styles are calculated (see `Event::style`, `WidgetWithSizeHint::size_hint`,
/// `ArrangeContext::style` and `DrawContext::style`).
#[derive(Debug, Clone, Copy)]
pub struct WidgetStyle<'a> {
    inherited: &'a InheritedStyle,
    computed: Option<&'a dyn ComputedStyle>,
    item: &'a ItemStyle,
    common: &'a CommonStyle,
}

impl<'a> WidgetStyle<'a> {
    /// Creates the style of a widget that only has an inherited style
    /// that is not the default one.
    #[cfg(test)]
    pub(crate) fn for_tests(inherited: &'a InheritedStyle) -> Self {
        static ITEM: std::sync::OnceLock<ItemStyle> = std::sync::OnceLock::new();
        static COMMON: std::sync::OnceLock<CommonStyle> = std::sync::OnceLock::new();
        Self::new(
            inherited,
            None,
            ITEM.get_or_init(ItemStyle::default),
            COMMON.get_or_init(CommonStyle::default),
        )
    }

    pub(crate) fn new(
        inherited: &'a InheritedStyle,
        computed: Option<&'a dyn ComputedStyle>,
        item: &'a ItemStyle,
        common: &'a CommonStyle,
    ) -> Self {
        Self {
            inherited,
            computed,
            item,
            common,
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

    /// Style of the widget as an item of the layout.
    pub fn item(&self) -> &'a ItemStyle {
        self.item
    }

    /// Style of any widget: background, border, paddings
    /// and how the widgets it contains are arranged.
    pub fn common(&self) -> &'a CommonStyle {
        self.common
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
///
/// Every widget has it. Lengths are in physical pixels.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ItemStyle {
    /// Fixed width. `None` if the width is chosen by the layout.
    pub width: Option<PhysicalPixels>,
    /// Fixed height. `None` if the height is chosen by the layout.
    pub height: Option<PhysicalPixels>,
    /// Value of `width` for calculating the minimal size.
    pub min_width: Option<PhysicalPixels>,
    /// Value of `height` for calculating the minimal size.
    pub min_height: Option<PhysicalPixels>,
    pub grid: GridPlacement,
    /// `None` if the policy is chosen by the widget.
    pub size_policy_x: Option<SizePolicy>,
    /// `None` if the policy is chosen by the widget.
    pub size_policy_y: Option<SizePolicy>,
    /// Vertical position of the widget in its cell of the grid (`align-self`),
    /// if the widget doesn't take the whole height of the cell.
    pub align_self: Alignment,
    pub position: Position,
    /// Horizontal position in the parent (`left`). Zero unless `position`
    /// is `Position::Absolute`.
    pub left: PhysicalPixels,
    /// Vertical position in the parent (`top`). Zero unless `position`
    /// is `Position::Absolute`.
    pub top: PhysicalPixels,
}

impl ItemStyle {
    pub(crate) fn new(input: &StyleInput<'_>) -> Self {
        let position = if let Some(Value::Position(position)) = input.value(Property::Position) {
            *position
        } else {
            Position::default()
        };
        let offset = |property| match position {
            Position::Static => PhysicalPixels::ZERO,
            Position::Absolute => input.physical_length(property).unwrap_or_default(),
        };
        Self {
            width: input.physical_length(Property::Width),
            height: input.physical_length(Property::Height),
            min_width: input.min_physical_length(Property::Width),
            min_height: input.min_physical_length(Property::Height),
            grid: GridPlacement {
                row_start: input.integer(Property::GridRowStart),
                row_end: input.integer(Property::GridRowEnd),
                column_start: input.integer(Property::GridColumnStart),
                column_end: input.integer(Property::GridColumnEnd),
            },
            size_policy_x: input.size_policy(Property::SizePolicyX),
            size_policy_y: input.size_policy(Property::SizePolicyY),
            align_self: input.alignment(Property::AlignSelf),
            position,
            left: offset(Property::Left),
            top: offset(Property::Top),
        }
    }
}

/// Space between the border of a widget and its content, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Padding {
    pub top: PhysicalPixels,
    pub right: PhysicalPixels,
    pub bottom: PhysicalPixels,
    pub left: PhysicalPixels,
}

/// Space between the children of a widget, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gap {
    /// Space between rows.
    pub row: PhysicalPixels,
    /// Space between columns.
    pub column: PhysicalPixels,
}

/// A value for each side of a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sides<T> {
    pub top: T,
    pub right: T,
    pub bottom: T,
    pub left: T,
}

impl<T: Copy> Sides<T> {
    /// All sides have this value.
    pub const fn all(value: T) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    /// The values in the order of CSS: top, right, bottom, left.
    pub const fn to_array(self) -> [T; 4] {
        [self.top, self.right, self.bottom, self.left]
    }
}

impl<T: Copy + PartialEq> Sides<T> {
    /// Whether all sides have the same value.
    pub fn is_uniform(&self) -> bool {
        self.top == self.right && self.top == self.bottom && self.top == self.left
    }
}

/// A value for each corner of a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Corners<T> {
    pub top_left: T,
    pub top_right: T,
    pub bottom_right: T,
    pub bottom_left: T,
}

impl<T: Copy> Corners<T> {
    /// All corners have this value.
    pub const fn all(value: T) -> Self {
        Self {
            top_left: value,
            top_right: value,
            bottom_right: value,
            bottom_left: value,
        }
    }
}

impl<T: Copy + PartialEq> Corners<T> {
    /// Whether all corners have the same value.
    pub fn is_uniform(&self) -> bool {
        self.top_left == self.top_right
            && self.top_left == self.bottom_right
            && self.top_left == self.bottom_left
    }
}

/// Border of a widget. Each side has its own width and color,
/// and each corner has its own radius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Border {
    /// Widths of the sides in physical pixels. Zero if the side has no border.
    pub width: Sides<PhysicalPixels>,
    /// Colors of the sides.
    pub color: Sides<Color>,
    /// Radii of the corners in physical pixels.
    pub radius: Corners<PhysicalPixels>,
}

impl Default for Border {
    /// No border.
    fn default() -> Self {
        Self::uniform(
            PhysicalPixels::ZERO,
            Color::TRANSPARENT,
            PhysicalPixels::ZERO,
        )
    }
}

impl Border {
    /// Creates a border that has the same width and color on all sides
    /// and the same radius of all corners.
    pub const fn uniform(width: PhysicalPixels, color: Color, radius: PhysicalPixels) -> Self {
        Self {
            width: Sides::all(width),
            color: Sides::all(color),
            radius: Corners::all(radius),
        }
    }

    /// Whether all sides have the same width and color and all corners
    /// have the same radius.
    pub fn is_uniform(&self) -> bool {
        self.width.is_uniform() && self.color.is_uniform() && self.radius.is_uniform()
    }

    /// Whether no side has a border.
    pub fn is_empty(&self) -> bool {
        self.width == Sides::all(PhysicalPixels::ZERO)
    }
}

/// Style properties of a widget as a box that has content: the widgets it builds
/// or content of its own (see `WidgetWithSizeHint`).
///
/// Every widget has it. The properties that arrange the content in a grid only
/// matter for a widget that contains other widgets. Lengths are in physical pixels.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CommonStyle {
    pub background: Option<Background>,
    pub border: Border,
    pub padding: Padding,
    /// Padding for calculating the minimal size.
    pub min_padding: Padding,
    pub gap: Gap,
    /// Gap for calculating the minimal size.
    pub min_gap: Gap,
    /// How children without an explicit position are placed in the grid.
    pub flow: GridAutoFlow,
    /// Horizontal alignment of the content.
    pub text_align: Alignment,
    /// Vertical alignment of the content.
    pub vertical_align: Alignment,
    /// Whether borders of adjacent children are merged.
    pub border_collapse: bool,
    /// Whether the border doesn't take any space in the layout.
    pub layout_ignores_border: bool,
}

impl CommonStyle {
    /// Returns `true` if the layout of a widget with this style can be different
    /// from the layout of a widget with the style `old`: something other than
    /// the background, the colors and the radii of the border is different.
    pub(crate) fn affects_layout(&self, old: &Self) -> bool {
        let Self {
            background: _,
            border,
            padding,
            min_padding,
            gap,
            min_gap,
            flow,
            text_align,
            vertical_align,
            border_collapse,
            layout_ignores_border,
        } = self;
        border.width != old.border.width
            || *padding != old.padding
            || *min_padding != old.min_padding
            || *gap != old.gap
            || *min_gap != old.min_gap
            || *flow != old.flow
            || *text_align != old.text_align
            || *vertical_align != old.vertical_align
            || *border_collapse != old.border_collapse
            || *layout_ignores_border != old.layout_ignores_border
    }

    pub(crate) fn new(input: &StyleInput<'_>) -> Self {
        let padding = |min: bool| Padding {
            top: input.physical_length_for(Property::PaddingTop, min),
            right: input.physical_length_for(Property::PaddingRight, min),
            bottom: input.physical_length_for(Property::PaddingBottom, min),
            left: input.physical_length_for(Property::PaddingLeft, min),
        };
        let gap = |min: bool| Gap {
            row: input.physical_length_for(Property::RowGap, min),
            column: input.physical_length_for(Property::ColumnGap, min),
        };
        let border_width = |style: Property, width: Property| {
            let has_border = matches!(
                input.value(style),
                Some(Value::BorderStyle(BorderStyle::Solid))
            );
            if !has_border {
                return PhysicalPixels::ZERO;
            }
            let width = input.length(width).unwrap_or(DEFAULT_BORDER_WIDTH.lpx());
            let physical_width = input.to_physical(width);
            if width > LogicalPixels::default() {
                // A border must not disappear when it is zoomed out.
                physical_width.max(1.ppx())
            } else {
                physical_width
            }
        };
        let border_color = |property: Property| {
            if let Some(Value::Color(color)) = input.value(property) {
                *color
            } else {
                input.inherited().color
            }
        };
        let border_radius =
            |property: Property| input.physical_length(property).unwrap_or_default();
        Self {
            background: input.background(),
            border: Border {
                width: Sides {
                    top: border_width(Property::BorderTopStyle, Property::BorderTopWidth),
                    right: border_width(Property::BorderRightStyle, Property::BorderRightWidth),
                    bottom: border_width(Property::BorderBottomStyle, Property::BorderBottomWidth),
                    left: border_width(Property::BorderLeftStyle, Property::BorderLeftWidth),
                },
                color: Sides {
                    top: border_color(Property::BorderTopColor),
                    right: border_color(Property::BorderRightColor),
                    bottom: border_color(Property::BorderBottomColor),
                    left: border_color(Property::BorderLeftColor),
                },
                radius: Corners {
                    top_left: border_radius(Property::BorderTopLeftRadius),
                    top_right: border_radius(Property::BorderTopRightRadius),
                    bottom_right: border_radius(Property::BorderBottomRightRadius),
                    bottom_left: border_radius(Property::BorderBottomLeftRadius),
                },
            },
            padding: padding(false),
            min_padding: padding(true),
            gap: gap(false),
            min_gap: gap(true),
            flow: input.grid_auto_flow(),
            text_align: input.alignment(Property::TextAlign),
            vertical_align: input.alignment(Property::VerticalAlign),
            border_collapse: input.bool(Property::BorderCollapse),
            layout_ignores_border: input.bool(Property::LayoutIgnoresBorder),
        }
    }
}

/// Style of a `Text`.
///
/// The font and the color of the text are in the `InheritedStyle` of the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    /// Text color of the selected text. `None` if not specified.
    pub selection_color: Option<Color>,
    /// Background color of the selected text. `None` if not specified.
    pub selection_background: Option<Color>,
}

impl TextStyle {
    pub fn new(input: &StyleInput<'_>) -> Self {
        Self {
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
        Self { content }
    }

    /// The `StyleComputer` of `Image`.
    pub fn compute(input: &StyleInput<'_>) -> Arc<dyn ComputedStyle> {
        Arc::new(Self::new(input))
    }
}
