//! Style-related data of a widget.

use {
    super::{
        declaration::{
            BORDER_COLORS, BORDER_RADII, BORDER_STYLES, BORDER_WIDTHS, Declaration, Property, Value,
        },
        values::{
            Alignment, Background, BorderStyle, GridAutoFlow, Length, LineHeight, Position,
            SizePolicy,
        },
    },
    crate::{
        types::LogicalPixels,
        widget::{UpdateFlags, Widget},
    },
    anyhow::bail,
    std::{
        borrow::Cow,
        fmt::{self, Debug},
        ops::{Range, RangeInclusive},
    },
    tiny_skia::Color,
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// The class added by `WidgetWithLayoutStyle::with_default_padding`.
pub(super) const DEFAULT_PADDING_CLASS: &str = "default_padding";

/// CSS classes, individually set properties and inline style of a widget:
/// the state required for the `WidgetWithStyle` extension trait.
///
/// Widgets that can be styled store this in a field and implement `WidgetWithStyle`.
/// `#[derive(Widget)]` does the latter for a field of this type marked with `#[derive_extension]`.
///
/// The content can be set but cannot be read by the widget. A change of the content
/// affects the calculated style of the widget and its descendants, but it doesn't cause
/// the widget to be built again, so the output of `build` must not depend on it.
#[derive(Clone, Default)]
pub struct Style {
    classes: Vec<Cow<'static, str>>,
    /// Properties set individually (not as CSS text). There is at most one declaration
    /// for each property. Inline CSS declarations take priority over them.
    declarations: Vec<Declaration>,
    /// Inline CSS declarations. Empty if not set.
    inline: String,
}

impl Style {
    /// Adds a CSS class.
    pub fn add_class(&mut self, class: impl Into<Cow<'static, str>>) {
        let class = class.into();
        if !self.classes.contains(&class) {
            self.classes.push(class);
        }
    }

    /// Removes a CSS class. Nothing happens if the widget doesn't have it.
    pub fn remove_class(&mut self, class: &str) {
        self.classes.retain(|existing| existing != class);
    }

    /// Adds the CSS class if `is_set` is `true` and removes it otherwise.
    pub fn set_class(&mut self, class: impl Into<Cow<'static, str>>, is_set: bool) {
        let class = class.into();
        if is_set {
            self.add_class(class);
        } else {
            self.remove_class(&class);
        }
    }

    /// Sets the value of a property of this widget, replacing the value that was set
    /// by a previous call. The value takes priority over stylesheets (except for
    /// `!important` declarations), but not over the declarations added with `add_style`.
    ///
    /// `value` must be of the kind that the property expects, otherwise it has no effect.
    /// The builder methods of `WidgetWithStyle` and of the traits based on it
    /// are a type-safe way to call this.
    pub fn set_property(&mut self, property: Property, value: Value) {
        self.declarations
            .retain(|declaration| declaration.property != property);
        self.declarations.push(Declaration {
            property,
            value,
            important: false,
        });
    }

    /// Adds CSS declarations (`name: value; name: value`) that apply to this widget,
    /// like the `style` attribute in HTML. They take priority over previously added
    /// declarations, over the values set with `set_property` and over stylesheets.
    pub fn add_style(&mut self, css: &str) {
        if !self.inline.is_empty() {
            self.inline.push(';');
        }
        self.inline.push_str(css);
    }

    /// Replaces the classes, the individually set properties and the inline style
    /// with the ones from `new`.
    /// Returns `UpdateFlags::style_modified` if the content was modified.
    ///
    /// To be called from `Widget::update`, which must include the result in its own result.
    pub fn update(&mut self, new: &Self) -> UpdateFlags {
        if self.classes == new.classes && self.has_same_inline(new) {
            return UpdateFlags::empty();
        }
        self.classes.clone_from(&new.classes);
        self.declarations.clone_from(&new.declarations);
        self.inline.clone_from(&new.inline);
        UpdateFlags::style_modified
    }

    pub(crate) fn classes(&self) -> &[Cow<'static, str>] {
        &self.classes
    }

    pub(crate) fn has_class(&self, class: &str) -> bool {
        self.classes.iter().any(|item| item == class)
    }

    /// Returns the classes that only one of `self` and `other` has.
    pub(crate) fn changed_classes<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = &'a str> {
        let only_in = |first: &'a Self, second: &'a Self| {
            first
                .classes
                .iter()
                .map(|class| &**class)
                .filter(|class| !second.has_class(class))
        };
        only_in(self, other).chain(only_in(other, self))
    }

    /// Returns `true` if the individually set properties and the inline CSS declarations
    /// are the same.
    pub(crate) fn has_same_inline(&self, other: &Self) -> bool {
        self.declarations == other.declarations && self.inline == other.inline
    }

    /// Returns the individually set properties in the order of increasing priority.
    pub(crate) fn declarations(&self) -> &[Declaration] {
        &self.declarations
    }

    /// Returns the inline CSS declarations. Empty if not set.
    pub(crate) fn inline(&self) -> &str {
        &self.inline
    }
}

/// Doesn't show the content: it's not available to the widget.
impl Debug for Style {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Style")
    }
}

/// Widget extension trait for widgets that can be styled.
/// It adds the builder methods that set the classes, the inline style
/// and the CSS properties that every widget has.
///
/// The widget stores the state required for this trait (`Style`) in a field
/// and provides access to it with `AsRef` and `AsMut`. The trait has no required methods.
/// `Widget::as_widget_with_style`
/// of the widget must return `Some(self)`, and `Widget::update` must update the field
/// with `Style::update`. `#[derive(Widget)]` does all of this and implements the trait
/// for a field of type `Style` marked with `#[derive_extension]`.
///
/// # Setting CSS properties
///
/// Methods like `with_color` set the value of a single CSS property (or of a few
/// related properties) of the widget using a typed value. A later call replaces
/// the value set by an earlier call. These values take priority over stylesheets
/// (except for `!important` declarations). The declarations added with `with_style`
/// take priority over these values, regardless of the order of the calls.
///
/// This trait has the methods for the properties that are supported by all widgets.
/// These properties are inherited by the descendants of the widget.
/// The properties that are only supported by some widgets are set by the methods
/// of `WidgetWithItemStyle`, `WidgetWithBackground` and `WidgetWithLayoutStyle`.
pub trait WidgetWithStyle: Widget + AsRef<Style> + AsMut<Style> {
    /// Adds a CSS class.
    fn with_class(mut self, class: impl Into<Cow<'static, str>>) -> Self
    where
        Self: Sized,
    {
        self.as_mut().add_class(class);
        self
    }

    /// Adds CSS declarations (`name: value; name: value`) that apply to this widget,
    /// like the `style` attribute in HTML. They take priority over previously added
    /// declarations, over the values set by the methods that set a single property
    /// (like `with_color`) and over stylesheets.
    fn with_style(mut self, css: impl AsRef<str>) -> Self
    where
        Self: Sized,
    {
        self.as_mut().add_style(css.as_ref());
        self
    }

    /// Sets the text color (`color`).
    fn with_color(mut self, color: Color) -> Self
    where
        Self: Sized,
    {
        self.as_mut()
            .set_property(Property::Color, Value::Color(color));
        self
    }

    /// Sets the font size (`font-size`) in logical pixels (`14.lpx()`).
    /// A font size cannot be relative.
    fn with_font_size(mut self, size: LogicalPixels) -> Self
    where
        Self: Sized,
    {
        self.as_mut()
            .set_property(Property::FontSize, Value::Length(Length::Px(size)));
        self
    }

    /// Sets the height of a line of text (`line-height`).
    fn with_line_height(mut self, line_height: LineHeight) -> Self
    where
        Self: Sized,
    {
        self.as_mut()
            .set_property(Property::LineHeight, Value::LineHeight(line_height));
        self
    }

    /// Sets whether the widget is displayed (`display`).
    ///
    /// `false` hides the widget and all its descendants (`display: none`).
    /// `true` cancels `display: none` set for this widget by stylesheets. The widget
    /// is still not displayed if any of its ancestors is not displayed.
    fn with_visible(mut self, visible: bool) -> Self
    where
        Self: Sized,
    {
        let value = if visible {
            Value::Unset
        } else {
            Value::DisplayNone
        };
        self.as_mut().set_property(Property::Display, value);
        self
    }

    /// Sets the scale of the widget and its descendants (`zoom`). 1.0 means 100%.
    /// It is multiplied by the scale of the parent.
    ///
    /// A value that is not positive is ignored with a warning.
    fn with_zoom(mut self, zoom: f32) -> Self
    where
        Self: Sized,
    {
        if zoom > 0.0 {
            self.as_mut()
                .set_property(Property::Zoom, Value::Number(zoom));
        } else {
            warn!("ignored zoom {zoom}: zoom must be positive");
        }
        self
    }
}

mod sealed {
    pub trait Sealed {}
}

/// A range of rows or columns of a grid, accepted by `with_grid_rows` and
/// `with_grid_columns` of `WidgetWithItemStyle`.
///
/// It is implemented for `a..b` and `a..=b` ranges of `i32`. Ranges without a start
/// or an end (`a..`, `..b`, `..`) don't implement it, so they are rejected at compile time.
/// The trait cannot be implemented for other types.
///
/// ```compile_fail
/// use widgem::{style::WidgetWithItemStyle, widgets::Text};
///
/// let _ = Text::new().with_text("a").with_grid_rows(2..);
/// ```
pub trait GridRange: sealed::Sealed {
    /// Returns the numbers of the grid lines where the range starts and ends.
    ///
    /// Grid lines are numbered from 1: the row `n` is between the lines `n` and `n + 1`.
    /// The bounds of `a..b` are line numbers. The end of `a..=b` is the number of
    /// the last row, so the end line is `b + 1`.
    ///
    /// Returns an error if any bound is zero or negative or if the range is empty
    /// or inverted.
    fn grid_lines(&self) -> anyhow::Result<(i32, i32)>;
}

impl sealed::Sealed for Range<i32> {}

impl GridRange for Range<i32> {
    fn grid_lines(&self) -> anyhow::Result<(i32, i32)> {
        if self.start < 1 || self.end < 1 {
            bail!("invalid grid range {self:?}: bounds must be positive");
        }
        if self.start > self.end {
            bail!("invalid grid range {self:?}: range is inverted");
        }
        if self.start == self.end {
            bail!("invalid grid range {self:?}: range is empty");
        }
        Ok((self.start, self.end))
    }
}

impl sealed::Sealed for RangeInclusive<i32> {}

impl GridRange for RangeInclusive<i32> {
    fn grid_lines(&self) -> anyhow::Result<(i32, i32)> {
        let (first, last) = (*self.start(), *self.end());
        if first < 1 || last < 1 {
            bail!("invalid grid range {self:?}: bounds must be positive");
        }
        if first > last {
            bail!("invalid grid range {self:?}: range is inverted");
        }
        let Some(end) = last.checked_add(1) else {
            bail!("invalid grid range {self:?}: end is too large");
        };
        Ok((first, end))
    }
}

/// Widget extension trait for widgets that are items of the layout of their parent
/// (see `ItemStyle`). It adds the builder methods that set the CSS properties
/// of an item: size, position in the grid, size policy and position in the parent.
///
/// See `WidgetWithStyle` for the priority of the values set by these methods.
///
/// The trait has no required methods: it uses the state required for `WidgetWithStyle`.
pub trait WidgetWithItemStyle: WidgetWithStyle + Sized {
    /// Sets the fixed width of the widget (`width`). The value is a length in logical pixels (`10.lpx()`), a length relative
    /// to the font size (`1.5.em()`) or a `Length`.
    fn with_width(mut self, width: impl Into<Length>) -> Self {
        self.as_mut()
            .set_property(Property::Width, Value::Length(width.into()));
        self
    }

    /// Sets the fixed height of the widget (`height`). The value is a length in logical pixels (`10.lpx()`), a length relative
    /// to the font size (`1.5.em()`) or a `Length`.
    fn with_height(mut self, height: impl Into<Length>) -> Self {
        self.as_mut()
            .set_property(Property::Height, Value::Length(height.into()));
        self
    }

    /// Places the widget in a range of rows of the grid of its parent
    /// (`grid-row-start` and `grid-row-end`). Rows are numbered from 1:
    /// `1..3` and `1..=2` are the first two rows.
    ///
    /// Ranges without a start or an end (like `2..`) are not accepted.
    /// Returns an error if any bound is zero or negative or if the range is empty
    /// or inverted (like `2..2` or `3..=1`).
    fn with_grid_rows(mut self, rows: impl GridRange) -> anyhow::Result<Self> {
        let (start, end) = rows.grid_lines()?;
        let style = self.as_mut();
        style.set_property(Property::GridRowStart, Value::Integer(start));
        style.set_property(Property::GridRowEnd, Value::Integer(end));
        Ok(self)
    }

    /// Places the widget in the row of the grid of its parent with the specified number,
    /// starting from 1 (`grid-row-start`; `grid-row-end` is reset, so the widget
    /// occupies a single row).
    fn with_grid_row(mut self, row: i32) -> Self {
        let style = self.as_mut();
        style.set_property(Property::GridRowStart, Value::Integer(row));
        style.set_property(Property::GridRowEnd, Value::Unset);
        self
    }

    /// Sets the row line of the grid of the parent where the widget starts
    /// (`grid-row-start`). Lines are numbered from 1.
    fn with_grid_row_start(mut self, line: i32) -> Self {
        self.as_mut()
            .set_property(Property::GridRowStart, Value::Integer(line));
        self
    }

    /// Sets the row line of the grid of the parent where the widget ends
    /// (`grid-row-end`). Lines are numbered from 1.
    fn with_grid_row_end(mut self, line: i32) -> Self {
        self.as_mut()
            .set_property(Property::GridRowEnd, Value::Integer(line));
        self
    }

    /// Places the widget in a range of columns of the grid of its parent
    /// (`grid-column-start` and `grid-column-end`). Columns are numbered from 1:
    /// `1..3` and `1..=2` are the first two columns.
    ///
    /// Ranges without a start or an end (like `2..`) are not accepted.
    /// Returns an error if any bound is zero or negative or if the range is empty
    /// or inverted (like `2..2` or `3..=1`).
    fn with_grid_columns(mut self, columns: impl GridRange) -> anyhow::Result<Self> {
        let (start, end) = columns.grid_lines()?;
        let style = self.as_mut();
        style.set_property(Property::GridColumnStart, Value::Integer(start));
        style.set_property(Property::GridColumnEnd, Value::Integer(end));
        Ok(self)
    }

    /// Places the widget in the column of the grid of its parent with the specified number,
    /// starting from 1 (`grid-column-start`; `grid-column-end` is reset, so the widget
    /// occupies a single column).
    fn with_grid_column(mut self, column: i32) -> Self {
        let style = self.as_mut();
        style.set_property(Property::GridColumnStart, Value::Integer(column));
        style.set_property(Property::GridColumnEnd, Value::Unset);
        self
    }

    /// Sets the column line of the grid of the parent where the widget starts
    /// (`grid-column-start`). Lines are numbered from 1.
    fn with_grid_column_start(mut self, line: i32) -> Self {
        self.as_mut()
            .set_property(Property::GridColumnStart, Value::Integer(line));
        self
    }

    /// Sets the column line of the grid of the parent where the widget ends
    /// (`grid-column-end`). Lines are numbered from 1.
    fn with_grid_column_end(mut self, line: i32) -> Self {
        self.as_mut()
            .set_property(Property::GridColumnEnd, Value::Integer(line));
        self
    }

    /// Sets whether the widget takes extra horizontal space (`size-policy-x`).
    fn with_size_policy_x(mut self, policy: SizePolicy) -> Self {
        self.as_mut()
            .set_property(Property::SizePolicyX, Value::SizePolicy(policy));
        self
    }

    /// Sets whether the widget takes extra vertical space (`size-policy-y`).
    fn with_size_policy_y(mut self, policy: SizePolicy) -> Self {
        self.as_mut()
            .set_property(Property::SizePolicyY, Value::SizePolicy(policy));
        self
    }

    /// Sets the vertical position of the widget in its cell of the grid of the parent
    /// (`align-self`), if the widget doesn't take the whole height of the cell.
    /// Default is `Alignment::Start`.
    fn with_align_self(mut self, alignment: Alignment) -> Self {
        self.as_mut()
            .set_property(Property::AlignSelf, Value::Alignment(alignment));
        self
    }

    /// Sets how the widget is positioned (`position`).
    fn with_position(mut self, position: Position) -> Self {
        self.as_mut()
            .set_property(Property::Position, Value::Position(position));
        self
    }

    /// Sets the horizontal position of the widget in its parent (`left`). It is only used
    /// with `Position::Absolute`. The value is a length in logical pixels (`10.lpx()`), a length relative
    /// to the font size (`1.5.em()`) or a `Length`.
    fn with_left(mut self, left: impl Into<Length>) -> Self {
        self.as_mut()
            .set_property(Property::Left, Value::Length(left.into()));
        self
    }

    /// Sets the vertical position of the widget in its parent (`top`). It is only used
    /// with `Position::Absolute`. The value is a length in logical pixels (`10.lpx()`), a length relative
    /// to the font size (`1.5.em()`) or a `Length`.
    fn with_top(mut self, top: impl Into<Length>) -> Self {
        self.as_mut()
            .set_property(Property::Top, Value::Length(top.into()));
        self
    }
}

/// Widget extension trait for widgets that have a background.
/// It adds the builder method that sets it.
///
/// See `WidgetWithStyle` for the priority of the values set by these methods.
///
/// The trait has no required methods: it uses the state required for `WidgetWithStyle`.
/// Every widget has a background and a border (see `CommonStyle`).
pub trait WidgetWithBackground: WidgetWithStyle + Sized {
    /// Sets the background (`background`): a color or a `Background`.
    fn with_background(mut self, background: impl Into<Background>) -> Self {
        self.as_mut()
            .set_property(Property::Background, Value::Background(background.into()));
        self
    }
}

/// Widget extension trait for widgets that arrange other widgets inside a box
/// (see `CommonStyle`). It adds the builder methods that set
/// the CSS properties of the box: padding, border, gaps, alignment and direction.
///
/// See `WidgetWithStyle` for the priority of the values set by these methods.
///
/// The trait has no required methods: it uses the state required for `WidgetWithStyle`.
/// The gaps and the placement only matter for a widget that contains other widgets.
pub trait WidgetWithLayoutStyle: WidgetWithStyle + Sized {
    /// Sets the space between the border and the content on all sides (`padding`).
    /// The value is a length in logical pixels (`10.lpx()`), a length relative
    /// to the font size (`1.5.em()`) or a `Length`.
    fn with_padding(mut self, padding: impl Into<Length>) -> Self {
        let value = Value::Length(padding.into());
        let style = self.as_mut();
        style.set_property(Property::PaddingTop, value.clone());
        style.set_property(Property::PaddingRight, value.clone());
        style.set_property(Property::PaddingBottom, value.clone());
        style.set_property(Property::PaddingLeft, value);
        self
    }

    /// Gives the widget the padding that the theme chooses for the content
    /// of a window: adds the `default_padding` class. Containers have no padding
    /// by default.
    ///
    /// The paddings set with `with_padding` and similar methods take priority over it.
    fn with_default_padding(self) -> Self {
        self.with_class(DEFAULT_PADDING_CLASS)
    }

    /// Sets the space between the border and the content on the top side
    /// (`padding-top`). The value is a length in logical pixels (`10.lpx()`), a length relative
    /// to the font size (`1.5.em()`) or a `Length`.
    fn with_padding_top(mut self, padding: impl Into<Length>) -> Self {
        self.as_mut()
            .set_property(Property::PaddingTop, Value::Length(padding.into()));
        self
    }

    /// Sets the space between the border and the content on the right side
    /// (`padding-right`). The value is a length in logical pixels (`10.lpx()`), a length relative
    /// to the font size (`1.5.em()`) or a `Length`.
    fn with_padding_right(mut self, padding: impl Into<Length>) -> Self {
        self.as_mut()
            .set_property(Property::PaddingRight, Value::Length(padding.into()));
        self
    }

    /// Sets the space between the border and the content on the bottom side
    /// (`padding-bottom`). The value is a length in logical pixels (`10.lpx()`), a length relative
    /// to the font size (`1.5.em()`) or a `Length`.
    fn with_padding_bottom(mut self, padding: impl Into<Length>) -> Self {
        self.as_mut()
            .set_property(Property::PaddingBottom, Value::Length(padding.into()));
        self
    }

    /// Sets the space between the border and the content on the left side
    /// (`padding-left`). The value is a length in logical pixels (`10.lpx()`), a length relative
    /// to the font size (`1.5.em()`) or a `Length`.
    fn with_padding_left(mut self, padding: impl Into<Length>) -> Self {
        self.as_mut()
            .set_property(Property::PaddingLeft, Value::Length(padding.into()));
        self
    }

    /// Sets the width, the style and the color of all sides of the border (`border`).
    /// The width is a length in logical pixels (`1.lpx()`), a length relative
    /// to the font size (`0.1.em()`) or a `Length`.
    fn with_border(self, width: impl Into<Length>, style: BorderStyle, color: Color) -> Self {
        self.with_border_width(width)
            .with_border_style(style)
            .with_border_color(color)
    }

    /// Sets the width of all sides of the border (`border-width`). There is no border unless
    /// its style is `BorderStyle::Solid`. The value is a length in logical pixels (`10.lpx()`), a length relative
    /// to the font size (`1.5.em()`) or a `Length`.
    fn with_border_width(mut self, width: impl Into<Length>) -> Self {
        let value = Value::Length(width.into());
        for property in BORDER_WIDTHS {
            self.as_mut().set_property(property, value.clone());
        }
        self
    }

    /// Sets the style of all sides of the border (`border-style`).
    fn with_border_style(mut self, style: BorderStyle) -> Self {
        for property in BORDER_STYLES {
            self.as_mut()
                .set_property(property, Value::BorderStyle(style));
        }
        self
    }

    /// Sets the color of all sides of the border (`border-color`). The default is the text color.
    fn with_border_color(mut self, color: Color) -> Self {
        for property in BORDER_COLORS {
            self.as_mut().set_property(property, Value::Color(color));
        }
        self
    }

    /// Sets the radius of all corners of the border (`border-radius`).
    /// The value is a length in logical pixels (`10.lpx()`), a length relative
    /// to the font size (`1.5.em()`) or a `Length`.
    fn with_border_radius(mut self, radius: impl Into<Length>) -> Self {
        let value = Value::Length(radius.into());
        for property in BORDER_RADII {
            self.as_mut().set_property(property, value.clone());
        }
        self
    }

    /// Sets the space between rows and between columns of children (`gap`).
    /// The value is a length in logical pixels (`10.lpx()`), a length relative
    /// to the font size (`1.5.em()`) or a `Length`.
    fn with_gap(mut self, gap: impl Into<Length>) -> Self {
        let value = Value::Length(gap.into());
        let style = self.as_mut();
        style.set_property(Property::RowGap, value.clone());
        style.set_property(Property::ColumnGap, value);
        self
    }

    /// Sets the space between rows of children (`row-gap`). The value is a length in logical pixels (`10.lpx()`), a length relative
    /// to the font size (`1.5.em()`) or a `Length`.
    fn with_row_gap(mut self, gap: impl Into<Length>) -> Self {
        self.as_mut()
            .set_property(Property::RowGap, Value::Length(gap.into()));
        self
    }

    /// Sets the space between columns of children (`column-gap`). The value is a length in logical pixels (`10.lpx()`), a length relative
    /// to the font size (`1.5.em()`) or a `Length`.
    fn with_column_gap(mut self, gap: impl Into<Length>) -> Self {
        self.as_mut()
            .set_property(Property::ColumnGap, Value::Length(gap.into()));
        self
    }

    /// Sets the horizontal alignment of the content (`text-align`).
    fn with_text_align(mut self, alignment: Alignment) -> Self {
        self.as_mut()
            .set_property(Property::TextAlign, Value::Alignment(alignment));
        self
    }

    /// Sets the vertical alignment of the content (`vertical-align`).
    fn with_vertical_align(mut self, alignment: Alignment) -> Self {
        self.as_mut()
            .set_property(Property::VerticalAlign, Value::Alignment(alignment));
        self
    }

    /// Sets whether borders of adjacent children are merged (`border-collapse`).
    fn with_border_collapse(mut self, collapse: bool) -> Self {
        self.as_mut()
            .set_property(Property::BorderCollapse, Value::Bool(collapse));
        self
    }

    /// Sets whether the border doesn't take any space in the layout
    /// (`layout-ignores-border`).
    fn with_layout_ignores_border(mut self, ignore: bool) -> Self {
        self.as_mut()
            .set_property(Property::LayoutIgnoresBorder, Value::Bool(ignore));
        self
    }

    /// Sets how children without an explicit position are placed in the grid
    /// (`grid-auto-flow`): vertically (`GridAutoFlow::Row`, the default)
    /// or horizontally (`GridAutoFlow::Column`).
    fn with_grid_auto_flow(mut self, flow: GridAutoFlow) -> Self {
        self.as_mut()
            .set_property(Property::GridAutoFlow, Value::GridAutoFlow(flow));
        self
    }
}
