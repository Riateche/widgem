//! Typed values of CSS properties.

use {
    crate::types::LogicalPixels,
    tiny_skia::{Color, GradientStop},
};

#[cfg(test)]
mod tests;

/// A length relative to the font size of the widget (`em` in CSS):
/// `Em::new(1.0)` is equal to the font size.
///
/// `EmSuffix` allows to write it as `1.5.em()` or `2.em()`.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
pub struct Em(f32);

impl Em {
    pub const fn new(value: f32) -> Self {
        Self(value)
    }

    pub const fn to_f32(self) -> f32 {
        self.0
    }
}

/// Adds the `.em()` method to numbers: `1.5.em()` is `Em::new(1.5)`.
pub trait EmSuffix {
    fn em(self) -> Em;
}

impl EmSuffix for f32 {
    fn em(self) -> Em {
        Em::new(self)
    }
}

impl EmSuffix for i32 {
    fn em(self) -> Em {
        Em::new(self as f32)
    }
}

/// A length as specified in CSS.
///
/// `em` lengths stay relative until the font size of the element is known.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Length {
    /// Length in logical pixels.
    Px(LogicalPixels),
    /// Length relative to the font size.
    Em(Em),
}

impl Length {
    pub const ZERO: Self = Self::Px(LogicalPixels::from_f32(0.0));

    /// Converts the length to logical pixels, using `font_size` to resolve `em`.
    pub fn resolve(self, font_size: LogicalPixels) -> LogicalPixels {
        match self {
            Self::Px(value) => value,
            Self::Em(value) => font_size * value.to_f32(),
        }
    }
}

impl From<LogicalPixels> for Length {
    fn from(value: LogicalPixels) -> Self {
        Self::Px(value)
    }
}

impl From<Em> for Length {
    fn from(value: Em) -> Self {
        Self::Em(value)
    }
}

/// Value of `line-height`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LineHeight {
    /// Default line height for the font size.
    Normal,
    /// Multiple of the font size.
    Number(f32),
    Length(Length),
}

impl LineHeight {
    /// Font size multiplier used for `line-height: normal`.
    pub const NORMAL_FACTOR: f32 = 1.2;

    /// Converts the line height to logical pixels.
    pub fn resolve(self, font_size: LogicalPixels) -> LogicalPixels {
        match self {
            Self::Normal => font_size * Self::NORMAL_FACTOR,
            Self::Number(value) => font_size * value,
            Self::Length(value) => value.resolve(font_size),
        }
    }
}

/// A point inside a box. `(0, 0)` is the top left corner, `(1, 1)` is the bottom right corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RelativePoint {
    pub x: f32,
    pub y: f32,
}

impl RelativePoint {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LinearGradient {
    pub start: RelativePoint,
    pub end: RelativePoint,
    pub stops: Vec<GradientStop>,
}

/// Value of `background`.
#[derive(Debug, Clone, PartialEq)]
pub enum Background {
    Color(Color),
    LinearGradient(LinearGradient),
}

impl From<Color> for Background {
    fn from(color: Color) -> Self {
        Self::Color(color)
    }
}

/// Value of `border-style`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorderStyle {
    None,
    Solid,
}

/// Value of `text-align`, `vertical-align` and `align-self`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Alignment {
    #[default]
    Start,
    Middle,
    End,
}

/// Value of `size-policy-x` and `size-policy-y`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizePolicy {
    /// The widget keeps its preferred size.
    Fixed,
    /// The widget takes extra space when it's available.
    Expanding,
}

/// Value of `position`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Position {
    /// The widget is placed in the grid of its parent.
    #[default]
    Static,
    /// The widget is not placed in the grid of its parent. Its position
    /// in the parent is specified by `left` and `top`.
    Absolute,
}

/// Value of `grid-auto-flow`: how children without an explicit position
/// are placed in the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GridAutoFlow {
    /// Each child is placed in a new row, so children are arranged vertically.
    #[default]
    Row,
    /// Each child is placed in a new column, so children are arranged horizontally.
    Column,
}
